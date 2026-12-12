//! Distribusi terkompresi first-run (blueprint §1.2/§2): paket `.tar.xz`
//! (atau `.tar.gz` fallback) terpin, diverifikasi SHA-256 terhadap manifest
//! SEBELUM ekstrak. Checksum tidak cocok = berhenti, tidak ada yang diekstrak
//! (fail-closed). Dekompresor xz murni Rust (lzma-rust2) dibundel di binary,
//! jadi pengguna tidak perlu memasang xz/zstd sendiri di platform mana pun.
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

/// Manifest rilis: daftar artefak terpin + checksum-nya.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DistManifest {
    pub packages: Vec<PackageEntry>,
}

impl DistManifest {
    pub fn parse(json: &str) -> Result<Self> {
        Ok(serde_json::from_str(json)?)
    }
    pub fn find(&self, name: &str) -> Option<&PackageEntry> {
        self.packages.iter().find(|p| p.name == name)
    }
}

/// Verifikasi SHA-256 file terhadap nilai terpin. Salah = galat, tanpa ekstrak.
pub fn verify_package(archive: &Path, expected_sha256: &str) -> Result<String> {
    let actual = sha256_file(archive)?;
    if !actual.eq_ignore_ascii_case(expected_sha256.trim()) {
        return Err(format!(
            "checksum paket tidak cocok untuk {}: manifest {}, file {} — berhenti, tidak diekstrak",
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

fn unpack_tar<R: Read>(reader: R, dest: &Path) -> Result<u64> {
    let mut archive = tar::Archive::new(reader);
    let mut files = 0u64;
    for entry in archive.entries()? {
        let mut entry = entry?;
        let rel = entry.path()?.into_owned();
        let Some(rel) = safe_rel_path(&rel) else {
            // Entri akar "./" dari tar -C dir . : lewati; sisanya tolak.
            if rel.as_os_str() == "." || rel.as_os_str() == "./" {
                continue;
            }
            return Err(format!("path tidak aman di paket: {}", rel.display()).into());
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
            std::io::copy(&mut entry, &mut out)?;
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
                .ok_or("tautan tanpa target di paket")?;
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
                return Err(
                    format!("tautan keluar folder tujuan di paket: {}", rel.display()).into(),
                );
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink(&link, &target)?;
            #[cfg(not(unix))]
            return Err("paket berisi tautan; platform ini tidak mendukungnya".into());
            files += 1;
        } else {
            return Err(format!("jenis entri tidak didukung di paket: {}", rel.display()).into());
        }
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
    let parent = dest.parent().ok_or("folder tujuan tanpa induk")?;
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
        } else {
            Err(format!(
                "format paket tidak dikenal: {} (pakai .tar.xz atau .tar.gz)",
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
    if dest.exists() {
        fs::remove_dir_all(dest)?;
    }
    fs::rename(&tmp, dest)?;
    Ok(files)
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
        let m = DistManifest::parse(r#"{"packages":[{"name":"scanner","version":"2.13.9","target":"linux-x64","file":"s.tar.xz","sha256":"ab","size_bytes":3}]}"#).unwrap();
        assert_eq!(m.find("scanner").unwrap().version, "2.13.9");
        assert!(m.find("model").is_none());
    }
}
