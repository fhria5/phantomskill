//! Distribusi terkompresi first-run: paket `.tar.gz` (Unix) / `.zip`
//! (Windows) terpin, diverifikasi SHA-256 terhadap manifest SEBELUM
//! ekstrak (spec v0.2.0 §1.1, keputusan format 13 Des 2026). Paket lama
//! `.tar.xz` (v0.1.3, jalur offline/kompatibilitas) tetap diterima;
//! dekompresor xz murni Rust (lzma-rust2) dibundel di binary. Checksum
//! tidak cocok = berhenti, tidak ada yang diekstrak (fail-closed).
use crate::{sha256_file, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Satu artefak dalam manifest rilis.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageEntry {
    pub name: String,
    pub version: String,
    pub target: String,
    pub file: String,
    pub sha256: String,
    pub size_bytes: u64,
}

/// Manifest rilis (spec v0.2.0 §6.4): `schema`/`release_tag` aditif;
/// manifest lama tanpa keduanya tetap terbaca.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DistManifest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_tag: Option<String>,
    pub packages: Vec<PackageEntry>,
}

pub const MANIFEST_SCHEMA: &str = "phantomskill-manifest/2";
const KNOWN_NAMES: &[&str] = &["phantomskill", "scanner", "model", "baselines"];
const KNOWN_TARGETS: &[&str] = &[
    "linux-x64",
    "linux-arm64",
    "macos-arm64",
    "windows-x64",
    "any",
];

impl DistManifest {
    pub fn parse(json: &str) -> Result<Self> {
        let m: DistManifest =
            serde_json::from_str(json).map_err(|e| format!("release manifest is invalid: {e}"))?;
        m.validate()?;
        Ok(m)
    }

    /// Validasi fail-closed: schema dikenal, entri utuh, tanpa duplikat
    /// (name, target), nama file tanpa path separator.
    pub fn validate(&self) -> Result<()> {
        if let Some(schema) = &self.schema {
            let major = schema
                .strip_prefix("phantomskill-manifest/")
                .ok_or_else(|| format!("unknown manifest schema: {schema}"))?;
            if major != "1" && major != "2" {
                return Err(format!(
                    "manifest schema {schema} is not supported by this binary; update PhantomSkill"
                )
                .into());
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for e in &self.packages {
            if !KNOWN_NAMES.contains(&e.name.as_str()) {
                return Err(format!("unknown manifest entry name: {}", e.name).into());
            }
            if !KNOWN_TARGETS.contains(&e.target.as_str()) {
                return Err(
                    format!("manifest entry {} has unknown target: {}", e.name, e.target).into(),
                );
            }
            if e.version.trim().is_empty() {
                return Err(format!("manifest entry {} has no version", e.name).into());
            }
            if e.file.is_empty()
                || e.file.contains('/')
                || e.file.contains('\\')
                || e.file.contains("..")
            {
                return Err(format!("unsafe manifest file name: {:?}", e.file).into());
            }
            if e.sha256.len() != 64 || !e.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!(
                    "manifest sha256 {} ({}) is not 64 hex characters",
                    e.name, e.target
                )
                .into());
            }
            if e.size_bytes == 0 {
                return Err(format!("size_bytes manifest {} ({}) nol", e.name, e.target).into());
            }
            if !seen.insert((e.name.clone(), e.target.clone())) {
                return Err(
                    format!("entri manifest duplikat: {} target {}", e.name, e.target).into(),
                );
            }
        }
        Ok(())
    }

    pub fn find(&self, name: &str, target: &str) -> Option<&PackageEntry> {
        self.packages
            .iter()
            .find(|p| p.name == name && p.target == target)
    }

    /// Entri wajib: hilang = galat jelas (fail-closed), bukan lewati diam-diam.
    pub fn require(&self, name: &str, target: &str) -> Result<&PackageEntry> {
        self.find(name, target).ok_or_else(|| {
            format!("release manifest has no {name} package for target {target}; stopping").into()
        })
    }
}

/// Verifikasi SHA-256 file terhadap nilai terpin. Salah = galat, tanpa ekstrak.
pub fn verify_package(archive: &Path, expected_sha256: &str) -> Result<String> {
    let actual = sha256_file(archive)?;
    if !actual.eq_ignore_ascii_case(expected_sha256.trim()) {
        return Err(format!(
            "package checksum mismatch for {}: manifest {}, file {} — stopping, not extracted",
            archive.display(),
            expected_sha256,
            actual
        )
        .into());
    }
    Ok(actual)
}

fn safe_rel_path(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            // Absolut, `..`, prefix Windows: tolak seluruh paket.
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Batas total byte terekstrak per paket (bundle terbesar jauh di bawah ini).
const MAX_EXTRACT_BYTES: u64 = 4 * 1024 * 1024 * 1024;

fn unpack_tar<R: Read>(reader: R, dest: &Path) -> Result<u64> {
    let mut archive = tar::Archive::new(reader);
    let mut files = 0u64;
    let mut extracted: u64 = 0;
    for entry in archive.entries()? {
        let mut entry = entry?;
        let rel = entry.path()?.into_owned();
        let Some(rel) = safe_rel_path(&rel) else {
            // Entri akar "./" dari tar -C dir . : lewati; sisanya tolak.
            if rel.as_os_str() == "." || rel.as_os_str() == "./" {
                continue;
            }
            return Err(format!("unsafe path in package: {}", rel.display()).into());
        };
        let kind = entry.header().entry_type();
        let target = dest.join(&rel);
        if kind.is_dir() {
            fs::create_dir_all(&target)?;
        } else if kind.is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = fs::File::create(&target)?;
            let copied = std::io::copy(
                &mut entry
                    .by_ref()
                    .take(MAX_EXTRACT_BYTES + 1 - extracted.min(MAX_EXTRACT_BYTES + 1)),
                &mut out,
            )?;
            extracted += copied;
            if extracted > MAX_EXTRACT_BYTES {
                return Err("extracted package exceeds the 4 GiB limit; stopping".into());
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = entry.header().mode().unwrap_or(0o644);
                fs::set_permissions(&target, fs::Permissions::from_mode(mode & 0o777))?;
            }
            files += 1;
        } else if kind.is_symlink() || kind.is_hard_link() {
            // Tautan hanya boleh menunjuk ke dalam dest.
            let link = entry
                .link_name()?
                .map(|p| p.into_owned())
                .ok_or("link without a target in package")?;
            let resolved = if link.is_absolute() {
                None
            } else {
                // Normalisasi leksikal target relatif terhadap folder tautan.
                let base = rel.parent().map(|p| p.to_path_buf()).unwrap_or_default();
                let mut stack: Vec<std::ffi::OsString> = base
                    .components()
                    .filter_map(|c| match c {
                        Component::Normal(p) => Some(p.to_os_string()),
                        _ => None,
                    })
                    .collect();
                let mut ok = true;
                for c in link.components() {
                    match c {
                        Component::Normal(p) => stack.push(p.to_os_string()),
                        Component::CurDir => {}
                        Component::ParentDir => {
                            if stack.pop().is_none() {
                                ok = false;
                                break;
                            }
                        }
                        _ => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok {
                    Some(stack)
                } else {
                    None
                }
            };
            if resolved.is_none() {
                return Err(format!(
                    "link escapes the destination folder in package: {}",
                    rel.display()
                )
                .into());
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink(&link, &target)?;
            #[cfg(not(unix))]
            return Err("package contains links; this platform does not support them".into());
            files += 1;
        } else {
            return Err(format!("unsupported entry type in package: {}", rel.display()).into());
        }
    }
    Ok(files)
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn u16le(b: &[u8], off: usize) -> Result<u16> {
    b.get(off..off + 2)
        .map(|v| u16::from_le_bytes([v[0], v[1]]))
        .ok_or_else(|| "truncated zip package".into())
}
fn u32le(b: &[u8], off: usize) -> Result<u32> {
    b.get(off..off + 4)
        .map(|v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]))
        .ok_or_else(|| "truncated zip package".into())
}

/// Ekstrak `.zip` (paket Windows) dengan aturan path yang sama seperti tar:
/// tanpa path absolut/`..`, tautan hanya ke dalam dest, batas total byte,
/// CRC-32 per entri diverifikasi. Parser sengaja sempit (tanpa dependensi
/// baru): metode stored/deflate, tanpa enkripsi/multi-disk/ZIP64 — paket
/// rilis kami jauh di bawah batas ZIP64 dan dihasilkan package-dist.sh.
fn unpack_zip(archive: &Path, dest: &Path) -> Result<u64> {
    let data = fs::read(archive)?;
    if data.len() as u64 > MAX_EXTRACT_BYTES {
        return Err("zip package exceeds the size limit; stopping".into());
    }
    // End of central directory: cari tanda tangan dari belakang.
    let eocd = (0..=data.len().saturating_sub(22))
        .rev()
        .find(|&i| data[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
        .ok_or("invalid zip package: end of directory not found")?;
    let total = u16le(&data, eocd + 10)? as usize;
    let cd_offset = u32le(&data, eocd + 16)? as usize;
    let mut files = 0u64;
    let mut extracted: u64 = 0;
    let mut pos = cd_offset;
    for _ in 0..total {
        if data.get(pos..pos + 4) != Some(&[0x50, 0x4b, 0x01, 0x02]) {
            return Err("invalid zip package: central directory is corrupt".into());
        }
        let flags = u16le(&data, pos + 8)?;
        let method = u16le(&data, pos + 10)?;
        let crc = u32le(&data, pos + 16)?;
        let comp_size = u32le(&data, pos + 20)? as usize;
        let raw_size = u32le(&data, pos + 24)? as usize;
        let name_len = u16le(&data, pos + 28)? as usize;
        let extra_len = u16le(&data, pos + 30)? as usize;
        let comment_len = u16le(&data, pos + 32)? as usize;
        let ext_attr = u32le(&data, pos + 38)?;
        let local_off = u32le(&data, pos + 42)? as usize;
        if flags & 0x1 != 0 || comp_size == u32::MAX as usize || raw_size == u32::MAX as usize {
            return Err("encrypted/ZIP64 zip packages are not supported; stopping".into());
        }
        let name_bytes = data
            .get(pos + 46..pos + 46 + name_len)
            .ok_or("truncated zip package")?;
        let raw = String::from_utf8_lossy(name_bytes).replace('\\', "/");
        pos += 46 + name_len + extra_len + comment_len;

        // Header lokal: lewati nama+extra-nya untuk mencapai data.
        if data.get(local_off..local_off + 4) != Some(&[0x50, 0x4b, 0x03, 0x04]) {
            return Err("invalid zip package: local header is corrupt".into());
        }
        let l_name = u16le(&data, local_off + 26)? as usize;
        let l_extra = u16le(&data, local_off + 28)? as usize;
        let data_start = local_off + 30 + l_name + l_extra;
        let comp = data
            .get(data_start..data_start + comp_size)
            .ok_or("truncated zip package")?;
        let content: Vec<u8> = match method {
            0 => comp.to_vec(),
            8 => {
                let mut out = Vec::new();
                flate2::read::DeflateDecoder::new(comp)
                    .take(MAX_EXTRACT_BYTES + 1)
                    .read_to_end(&mut out)
                    .map_err(|e| format!("zip entry {raw} failed to decompress: {e}"))?;
                out
            }
            other => {
                return Err(format!(
                    "zip compression method {other} is not supported ({raw}); stopping"
                )
                .into())
            }
        };
        if content.len() != raw_size || crc32(&content) != crc {
            return Err(format!("zip entry {raw} is corrupt (size/CRC mismatch)").into());
        }
        extracted += content.len() as u64;
        if extracted > MAX_EXTRACT_BYTES {
            return Err("extracted package exceeds the 4 GiB limit; stopping".into());
        }
        if raw.ends_with('/') {
            if let Some(rel) = safe_rel_path(Path::new(raw.trim_end_matches('/'))) {
                fs::create_dir_all(dest.join(rel))?;
            }
            continue;
        }
        let Some(rel) = safe_rel_path(Path::new(&raw)) else {
            return Err(format!("unsafe path in package: {raw}").into());
        };
        let target = dest.join(&rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mode = ext_attr >> 16;
        if mode & 0o170000 == 0o120000 {
            let link = String::from_utf8_lossy(&content).trim().to_string();
            let link_path = Path::new(&link);
            let escapes = link_path.is_absolute()
                || link_path.components().any(|c| {
                    matches!(
                        c,
                        Component::ParentDir | Component::RootDir | Component::Prefix(_)
                    )
                });
            if escapes {
                return Err(
                    format!("link escapes the destination folder in package: {raw}").into(),
                );
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink(link_path, &target)?;
            #[cfg(not(unix))]
            return Err("package contains links; this platform does not support them".into());
            files += 1;
            continue;
        }
        fs::write(&target, &content)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = if mode == 0 { 0o644 } else { mode & 0o777 };
            fs::set_permissions(&target, fs::Permissions::from_mode(mode))?;
        }
        files += 1;
    }
    Ok(files)
}

/// Pasang paket terkompresi: verifikasi checksum dulu, ekstrak ke folder
/// sementara di samping tujuan, lalu pindahkan. Tujuan lama hanya diganti
/// sesudah ekstrak terbukti utuh. Mengembalikan jumlah file.
pub fn install_package(archive: &Path, expected_sha256: &str, dest: &Path) -> Result<u64> {
    verify_package(archive, expected_sha256)?;
    let name = archive
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let parent = dest.parent().ok_or("destination folder has no parent")?;
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".install-tmp-{}", std::process::id()));
    if tmp.exists() {
        fs::remove_dir_all(&tmp)?;
    }
    fs::create_dir_all(&tmp)?;
    let result = (|| -> Result<u64> {
        let file = fs::File::open(archive)?;
        if name.ends_with(".tar.xz") || name.ends_with(".txz") {
            unpack_tar(lzma_rust2::XzReader::new(file, false), &tmp)
        } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            unpack_tar(flate2::read::GzDecoder::new(file), &tmp)
        } else if name.ends_with(".zip") {
            unpack_zip(archive, &tmp)
        } else {
            Err(format!(
                "unknown package format: {} (use .tar.gz, .zip, or legacy .tar.xz)",
                archive.display()
            )
            .into())
        }
    })();
    let files = match result {
        Ok(n) => n,
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
    };
    // Tukar atomik-ish: tujuan lama diparkir dulu, dikembalikan bila rename
    // gagal, baru dihapus sesudah tujuan baru terbukti terpasang.
    let old = parent.join(format!(".install-old-{}", std::process::id()));
    if old.exists() {
        fs::remove_dir_all(&old)?;
    }
    let had_dest = dest.exists();
    if had_dest {
        fs::rename(dest, &old)?;
    }
    match fs::rename(&tmp, dest) {
        Ok(()) => {
            if had_dest {
                let _ = fs::remove_dir_all(&old);
            }
            Ok(files)
        }
        Err(e) => {
            if had_dest {
                let _ = fs::rename(&old, dest);
            }
            let _ = fs::remove_dir_all(&tmp);
            Err(e.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_tar_xz(dir: &Path, entries: &[(&str, &[u8], u32)]) -> PathBuf {
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            for (name, data, mode) in entries {
                let mut header = tar::Header::new_gnu();
                header.set_size(data.len() as u64);
                header.set_mode(*mode);
                header.set_cksum();
                builder.append_data(&mut header, name, *data).unwrap();
            }
            builder.finish().unwrap();
        }
        // Kompres xz lewat encoder lzma-rust2 bila tersedia di fitur tes;
        // jalur produksi hanya butuh decoder, jadi tes memakai gzip untuk
        // logika dan xz asli diuji E2E paket nyata.
        let path = dir.join("pkg.tar.gz");
        let mut gz = flate2::write::GzEncoder::new(
            fs::File::create(&path).unwrap(),
            flate2::Compression::best(),
        );
        gz.write_all(&tar_bytes).unwrap();
        gz.finish().unwrap();
        path
    }

    #[test]
    fn checksum_salah_tidak_mengekstrak() {
        let dir = std::env::temp_dir().join(format!("phantom-dist-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let pkg = make_tar_xz(&dir, &[("a/b.txt", b"halo", 0o644)]);
        let dest = dir.join("out");
        assert!(install_package(&pkg, &"0".repeat(64), &dest).is_err());
        assert!(
            !dest.exists(),
            "checksum salah tidak boleh mengekstrak apa pun"
        );
        let hash = sha256_file(&pkg).unwrap();
        assert_eq!(install_package(&pkg, &hash, &dest).unwrap(), 1);
        assert_eq!(fs::read_to_string(dest.join("a/b.txt")).unwrap(), "halo");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn path_keluar_ditolak() {
        assert!(safe_rel_path(Path::new("../jahat")).is_none());
        assert!(safe_rel_path(Path::new("/etc/passwd")).is_none());
        assert!(safe_rel_path(Path::new("a/b.txt")).is_some());
    }

    #[test]
    fn manifest_parse_dan_cari() {
        let sha = "a".repeat(64);
        let m = DistManifest::parse(&format!(
            r#"{{"schema":"phantomskill-manifest/2","release_tag":"v0.2.0","packages":[{{"name":"scanner","version":"2.13.9","target":"linux-x64","file":"s.tar.gz","sha256":"{sha}","size_bytes":3}},{{"name":"baselines","version":"0.2.0","target":"any","file":"b.tar.gz","sha256":"{sha}","size_bytes":3}}]}}"#
        ))
        .unwrap();
        assert_eq!(m.find("scanner", "linux-x64").unwrap().version, "2.13.9");
        assert!(m.find("scanner", "windows-x64").is_none());
        assert_eq!(m.require("baselines", "any").unwrap().file, "b.tar.gz");
        assert!(m.require("model", "linux-x64").is_err());
        assert_eq!(m.release_tag.as_deref(), Some("v0.2.0"));
    }

    #[test]
    fn manifest_lama_tanpa_schema_tetap_terbaca() {
        let sha = "b".repeat(64);
        let m = DistManifest::parse(&format!(
            r#"{{"packages":[{{"name":"model","version":"m","target":"windows-x64","file":"m.tar.xz","sha256":"{sha}","size_bytes":3}}]}}"#
        ))
        .unwrap();
        assert!(m.schema.is_none());
    }

    #[test]
    fn manifest_tidak_valid_ditolak() {
        let sha = "a".repeat(64);
        let entry = |file: &str, sha: &str, size: u64| {
            format!(
                r#"{{"packages":[{{"name":"scanner","version":"1","target":"linux-x64","file":"{file}","sha256":"{sha}","size_bytes":{size}}}]}}"#
            )
        };
        assert!(DistManifest::parse(&entry("../s.tar.gz", &sha, 3)).is_err());
        assert!(DistManifest::parse(&entry("a/s.tar.gz", &sha, 3)).is_err());
        assert!(DistManifest::parse(&entry("s.tar.gz", "pendek", 3)).is_err());
        assert!(DistManifest::parse(&entry("s.tar.gz", &sha, 0)).is_err());
        // Schema major tidak dikenal.
        assert!(
            DistManifest::parse(r#"{"schema":"phantomskill-manifest/9","packages":[]}"#).is_err()
        );
        // Duplikat (name, target).
        let dup = format!(
            r#"{{"packages":[{{"name":"scanner","version":"1","target":"linux-x64","file":"a.tar.gz","sha256":"{sha}","size_bytes":3}},{{"name":"scanner","version":"1","target":"linux-x64","file":"b.tar.gz","sha256":"{sha}","size_bytes":3}}]}}"#
        );
        assert!(DistManifest::parse(&dup).is_err());
    }

    #[test]
    fn paket_zip_terpasang_dan_path_jahat_ditolak() {
        let dir = std::env::temp_dir().join(format!("phantom-dist-zip-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let make_zip = |path: &Path, name: &str| {
            // Zip stored satu entri, dibangun manual.
            let data = b"isi";
            let crc = crc32(data);
            let mut out: Vec<u8> = Vec::new();
            let push16 = |v: u16, out: &mut Vec<u8>| out.extend_from_slice(&v.to_le_bytes());
            let push32 = |v: u32, out: &mut Vec<u8>| out.extend_from_slice(&v.to_le_bytes());
            push32(0x04034b50, &mut out);
            push16(20, &mut out);
            push16(0, &mut out);
            push16(0, &mut out);
            push16(0, &mut out);
            push16(0x21, &mut out);
            push32(crc, &mut out);
            push32(data.len() as u32, &mut out);
            push32(data.len() as u32, &mut out);
            push16(name.len() as u16, &mut out);
            push16(0, &mut out);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);
            let cd_start = out.len() as u32;
            push32(0x02014b50, &mut out);
            push16(0x0314, &mut out);
            push16(20, &mut out);
            push16(0, &mut out);
            push16(0, &mut out);
            push16(0, &mut out);
            push16(0x21, &mut out);
            push32(crc, &mut out);
            push32(data.len() as u32, &mut out);
            push32(data.len() as u32, &mut out);
            push16(name.len() as u16, &mut out);
            push16(0, &mut out);
            push16(0, &mut out);
            push16(0, &mut out);
            push16(0, &mut out);
            push32(0o100755 << 16, &mut out);
            push32(0, &mut out);
            out.extend_from_slice(name.as_bytes());
            let cd_size = out.len() as u32 - cd_start;
            push32(0x06054b50, &mut out);
            push16(0, &mut out);
            push16(0, &mut out);
            push16(1, &mut out);
            push16(1, &mut out);
            push32(cd_size, &mut out);
            push32(cd_start, &mut out);
            push16(0, &mut out);
            fs::write(path, out).unwrap();
        };
        let pkg = dir.join("pkg.zip");
        make_zip(&pkg, "skillspector.exe");
        let dest = dir.join("out");
        let hash = sha256_file(&pkg).unwrap();
        assert_eq!(install_package(&pkg, &hash, &dest).unwrap(), 1);
        assert_eq!(
            fs::read_to_string(dest.join("skillspector.exe")).unwrap(),
            "isi"
        );
        // Checksum salah: tujuan lama utuh.
        assert!(install_package(&pkg, &"0".repeat(64), &dest).is_err());
        assert_eq!(
            fs::read_to_string(dest.join("skillspector.exe")).unwrap(),
            "isi"
        );
        // Path traversal di zip ditolak.
        let evil = dir.join("evil.zip");
        make_zip(&evil, "../jahat.txt");
        let evil_hash = sha256_file(&evil).unwrap();
        assert!(install_package(&evil, &evil_hash, &dir.join("out2")).is_err());
        assert!(!dir.join("jahat.txt").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
