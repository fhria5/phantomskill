//! `init` unduh otomatis terverifikasi (spec v0.2.0 §1.1 + keputusan
//! terkunci 13 Des 2026): deteksi target, ringkasan artefak dari manifest
//! rilis, konfirmasi interaktif [Y/n] (atau `--yes`), unduh scanner +
//! model + baselines, verifikasi SHA-256 SEBELUM ekstrak, pasang.
//! Non-TTY tanpa `--yes` berhenti dengan petunjuk, tidak mengunduh paket.
use crate::Ctx;
use phantomskill_core::dist::{DistManifest, PackageEntry};
use phantomskill_core::{download, sha256_file, target, Result};
use std::cmp::Ordering;
use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;

pub const DEFAULT_MANIFEST_URL: &str =
    "https://github.com/fhria5/phantomskill/releases/latest/download/manifest.json";
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

pub struct InitDownloadOpts {
    pub release_tag: Option<String>,
    pub manifest_url: Option<String>,
    pub yes: bool,
    pub force: bool,
    /// Sumber manual sudah diberikan untuk komponen ini: jangan unduh.
    pub scanner_manual: bool,
    pub model_manual: bool,
}

#[derive(Default, serde::Serialize)]
pub struct InitDownloadReport {
    pub target: String,
    pub release_tag: Option<String>,
    pub downloaded: Vec<String>,
    pub skipped: Vec<String>,
    pub cancelled: bool,
    pub scanner_installed: bool,
    pub model_installed: bool,
    pub baselines_installed: bool,
}

fn manifest_url(opts: &InitDownloadOpts) -> Result<String> {
    if let Some(url) = &opts.manifest_url {
        // Validasi skema/host sekarang agar galatnya jelas sebelum jaringan.
        download::validate_url(url)?;
        return Ok(url.clone());
    }
    if let Some(tag) = &opts.release_tag {
        if tag.is_empty()
            || !tag
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            return Err(format!("--release-tag is invalid: {tag:?} (example: v0.2.1)").into());
        }
        return Ok(format!(
            "https://github.com/fhria5/phantomskill/releases/download/{tag}/manifest.json"
        ));
    }
    Ok(DEFAULT_MANIFEST_URL.to_string())
}

/// Bandingkan versi numerik bertitik ("v0.2.0" vs "0.1.3"). None bila
/// salah satu tidak numerik (mis. versi model) — tidak ditebak.
pub fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    let parse = |v: &str| -> Option<Vec<u64>> {
        let v = v.trim().trim_start_matches('v');
        let core = v.split(['-', '+']).next()?;
        if core.is_empty() {
            return None;
        }
        core.split('.').map(|p| p.parse::<u64>().ok()).collect()
    };
    let (mut va, mut vb) = (parse(a)?, parse(b)?);
    let len = va.len().max(vb.len());
    va.resize(len, 0);
    vb.resize(len, 0);
    Some(va.cmp(&vb))
}

/// Keputusan konfirmasi murni (teruji tanpa TTY sungguhan).
pub fn confirm_download<R: BufRead, W: Write>(
    yes: bool,
    stdin_is_tty: bool,
    input: &mut R,
    out: &mut W,
) -> Result<bool> {
    if yes {
        return Ok(true);
    }
    if !stdin_is_tty {
        return Err(
            "init needs download confirmation but stdin is not a terminal; \
             re-run with --yes for non-interactive download, or \
             --offline --scanner-archive/--model-archive for the offline path"
                .into(),
        );
    }
    write!(out, "Download and install the packages above? [Y/n] ")?;
    out.flush()?;
    let mut line = String::new();
    input.read_line(&mut line)?;
    match line.trim().to_ascii_lowercase().as_str() {
        "" | "y" | "yes" | "ya" => Ok(true),
        "n" | "no" | "tidak" => Ok(false),
        other => Err(format!(
            "unrecognized confirmation answer: {other:?} (answer y or n); not downloading"
        )
        .into()),
    }
}

struct Planned<'a> {
    entry: &'a PackageEntry,
    /// Sudah terpasang dengan checksum paket yang sama: lewati.
    skip: bool,
}

fn meta(ctx: &Ctx, key: &str) -> Option<String> {
    ctx.store.get_meta(key).ok().flatten()
}

pub fn is_downgrade(installed: &str, manifest_version: &str) -> bool {
    compare_versions(installed, manifest_version) == Some(Ordering::Greater)
}

/// Tolak penurunan versi diam-diam: versi terpasang lebih baru dari
/// manifest dan checksum berbeda = berhenti kecuali --force.
fn check_no_downgrade(
    ctx: &Ctx,
    entry: &PackageEntry,
    version_key: &str,
    sha_key: &str,
    force: bool,
) -> Result<()> {
    if force {
        return Ok(());
    }
    if meta(ctx, sha_key).as_deref() == Some(entry.sha256.as_str()) {
        return Ok(());
    }
    if let Some(installed) = meta(ctx, version_key) {
        if is_downgrade(&installed, &entry.version) {
            return Err(format!(
                "{} installed version {installed} is newer than manifest {}; \
                 not downgrading silently — use --force if that is really intended",
                entry.name, entry.version
            )
            .into());
        }
    }
    Ok(())
}

pub fn run_init_download(ctx: &Ctx, opts: &InitDownloadOpts) -> Result<InitDownloadReport> {
    let target = target::detect_target()?;
    let url = manifest_url(opts)?;
    let manifest_bytes = download::fetch_bytes(&url, MAX_MANIFEST_BYTES).map_err(|e| {
        format!(
            "fetching the release manifest failed: {e}. Without network, use the offline path: \
             phantomskill init --offline --scanner-archive <file> --scanner-sha256 <hex> \
             --model-archive <file> --model-sha256 <hex>"
        )
    })?;
    let manifest_text =
        String::from_utf8(manifest_bytes).map_err(|_| "release manifest is not UTF-8; stopping")?;
    let manifest = DistManifest::parse(&manifest_text)?;

    // Rilis terpin harus cocok dengan manifest yang datang (bila keduanya ada).
    if let (Some(want), Some(got)) = (&opts.release_tag, &manifest.release_tag) {
        if want != got {
            return Err(format!(
                "manifest release_tag {got} does not match --release-tag {want}; stopping"
            )
            .into());
        }
    }
    if !opts.force {
        if let (Some(installed), Some(tag)) = (
            meta(ctx, "installed_release_tag"),
            manifest.release_tag.as_deref(),
        ) {
            if compare_versions(&installed, tag) == Some(Ordering::Greater) {
                return Err(format!(
                    "installed release {installed} is newer than manifest {tag}; \
                     not downgrading silently — use --force if that is really intended"
                )
                .into());
            }
        }
    }

    let max_bytes = ctx.config.update.max_package_mb * 1024 * 1024;
    let mut plan: Vec<Planned> = Vec::new();
    if !opts.scanner_manual {
        let entry = manifest.require("scanner", target)?;
        check_no_downgrade(
            ctx,
            entry,
            "scanner_version",
            "scanner_package_sha256",
            opts.force,
        )?;
        let present = ctx.scanner_executable().is_some()
            && meta(ctx, "scanner_package_sha256").as_deref() == Some(entry.sha256.as_str());
        plan.push(Planned {
            entry,
            skip: present && !opts.force,
        });
    }
    if !opts.model_manual {
        let entry = manifest.require("model", target)?;
        let present = phantomskill_embed::model_present(&ctx.layout.models())
            && meta(ctx, "model_package_sha256").as_deref() == Some(entry.sha256.as_str());
        plan.push(Planned {
            entry,
            skip: present && !opts.force,
        });
    }
    // Baselines wajib pada manifest schema /2; manifest lama (v0.1.3,
    // tanpa schema) belum punya paketnya — lewati dengan catatan jujur.
    let baselines_entry = match manifest.find("baselines", "any") {
        Some(e) => Some(e),
        None if manifest.schema.is_some() => {
            return Err("release manifest has no baselines package (target any); stopping".into())
        }
        None => {
            eprintln!(
                "Note: old release manifest without a baselines package; curated baselines \
                 were not downloaded with this release yet."
            );
            None
        }
    };
    if let Some(entry) = baselines_entry {
        check_no_downgrade(
            ctx,
            entry,
            "baselines_package_version",
            "baselines_package_sha256",
            opts.force,
        )?;
        let present = ctx
            .layout
            .curated_baselines()
            .join("manifest.toml")
            .is_file()
            && meta(ctx, "baselines_package_sha256").as_deref() == Some(entry.sha256.as_str());
        plan.push(Planned {
            entry,
            skip: present && !opts.force,
        });
    }

    let mut report = InitDownloadReport {
        target: target.to_string(),
        release_tag: manifest.release_tag.clone(),
        ..Default::default()
    };
    let to_download: Vec<&Planned> = plan.iter().filter(|p| !p.skip).collect();
    for p in plan.iter().filter(|p| p.skip) {
        report.skipped.push(p.entry.name.clone());
    }

    // Ringkasan artefak + ukuran sebelum konfirmasi (keputusan terkunci).
    let total: u64 = to_download.iter().map(|p| p.entry.size_bytes).sum();
    eprintln!(
        "Release {} for target {target}:",
        manifest
            .release_tag
            .as_deref()
            .unwrap_or("(manifest without release_tag)")
    );
    for p in &plan {
        eprintln!(
            "  {:<10} {:<28} {:>10} byte  {}",
            p.entry.name,
            p.entry.version,
            p.entry.size_bytes,
            if p.skip {
                "already installed, checksum matches — skipped"
            } else {
                "will download"
            }
        );
    }
    if to_download.is_empty() {
        eprintln!("All packages already installed and checksums match; nothing to download.");
        report.scanner_installed = !opts.scanner_manual;
        report.model_installed = !opts.model_manual;
        report.baselines_installed = baselines_entry.is_some();
        return Ok(report);
    }
    eprintln!(
        "Total download: {total} bytes ({:.1} MB). SHA-256 is verified before extraction.",
        total as f64 / 1_000_000.0
    );
    eprintln!(
        "Warning: no cosign/SLSA signature is published or verified yet; \
         integrity is SHA-256 against manifest.json from the same release only."
    );
    eprintln!(
        "Installed size: about 320 MB of data (scanner + model + baselines, \
         extracted) plus the phantomskill binary — make sure that much disk \
         space is free."
    );

    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut stderr = std::io::stderr();
    let confirmed = confirm_download(opts.yes, stdin.is_terminal(), &mut input, &mut stderr)?;
    if !confirmed {
        eprintln!("Cancelled: no packages were downloaded or installed.");
        report.cancelled = true;
        return Ok(report);
    }

    // Unduh + verifikasi SEMUA paket dulu; ekstrak hanya sesudah semuanya
    // terbukti utuh, supaya checksum salah tidak mengubah instalasi lama.
    let downloads_dir = ctx.layout.downloads();
    std::fs::create_dir_all(&downloads_dir)?;
    let mut archives: Vec<(&PackageEntry, PathBuf)> = Vec::new();
    for p in &to_download {
        let dest = downloads_dir.join(&p.entry.file);
        let cached_ok = !opts.force
            && dest.is_file()
            && sha256_file(&dest)
                .map(|h| h == p.entry.sha256)
                .unwrap_or(false);
        if cached_ok {
            eprintln!(
                "{}: verified archive already present, reusing it.",
                p.entry.file
            );
        } else {
            let pkg_url = download::sibling_url(&url, &p.entry.file)?;
            eprintln!(
                "Downloading {} ({} bytes)...",
                p.entry.file, p.entry.size_bytes
            );
            download::download_verified(
                &pkg_url,
                &dest,
                p.entry.size_bytes,
                &p.entry.sha256,
                max_bytes,
            )?;
        }
        archives.push((p.entry, dest));
        report.downloaded.push(p.entry.name.clone());
    }

    for (entry, archive) in &archives {
        match entry.name.as_str() {
            "scanner" => {
                let dest = ctx.layout.scanner().join("skillspector");
                phantomskill_core::dist::install_package(archive, &entry.sha256, &dest)?;
                let exe = ["skillspector", "skillspector.exe"]
                    .iter()
                    .map(|n| dest.join(n))
                    .find(|p| p.is_file())
                    .ok_or("scanner package contains no skillspector executable")?;
                ctx.store
                    .set_meta("scanner_path", &exe.canonicalize()?.to_string_lossy())?;
                ctx.store.set_meta("scanner_sha256", &sha256_file(&exe)?)?;
                ctx.store.set_meta("scanner_version", &entry.version)?;
                ctx.store
                    .set_meta("scanner_package_sha256", &entry.sha256)?;
                report.scanner_installed = true;
            }
            "model" => {
                let staging = ctx.layout.staging().join("model-archive");
                phantomskill_core::dist::install_package(archive, &entry.sha256, &staging)?;
                let (_bytes, hash) =
                    phantomskill_embed::register_model(&staging, &ctx.layout.models())?;
                ctx.store.set_meta("model_sha256", &hash)?;
                ctx.store
                    .set_meta("model_name", phantomskill_embed::MODEL_NAME)?;
                ctx.store.set_meta("model_version", &entry.version)?;
                ctx.store.set_meta("model_package_sha256", &entry.sha256)?;
                report.model_installed = true;
            }
            "baselines" => {
                // Simpan terverifikasi ke layout curated; pemasangan penuh
                // per skill adalah `baseline sync` (PR3), bukan di sini.
                let dest = ctx.layout.curated_baselines();
                phantomskill_core::dist::install_package(archive, &entry.sha256, &dest)?;
                ctx.store
                    .set_meta("baselines_package_version", &entry.version)?;
                ctx.store
                    .set_meta("baselines_package_sha256", &entry.sha256)?;
                report.baselines_installed = true;
            }
            other => return Err(format!("unknown package in download plan: {other}").into()),
        }
    }
    // Komponen yang dilewati karena sudah cocok tetap terpasang.
    for name in &report.skipped {
        match name.as_str() {
            "scanner" => report.scanner_installed = true,
            "model" => report.model_installed = true,
            "baselines" => report.baselines_installed = true,
            _ => {}
        }
    }
    if let Some(tag) = &manifest.release_tag {
        ctx.store.set_meta("installed_release_tag", tag)?;
    }
    ctx.store.audit(
        "init_download",
        &serde_json::json!({
            "release_tag": manifest.release_tag,
            "target": target,
            "packages": plan.iter().map(|p| serde_json::json!({
                "name": p.entry.name,
                "file": p.entry.file,
                "version": p.entry.version,
                "sha256": p.entry.sha256,
                "size_bytes": p.entry.size_bytes,
                "skipped": p.skip,
            })).collect::<Vec<_>>(),
        }),
    )?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn confirm(yes: bool, tty: bool, answer: &str) -> Result<bool> {
        let mut input = std::io::Cursor::new(answer.as_bytes().to_vec());
        let mut out: Vec<u8> = Vec::new();
        confirm_download(yes, tty, &mut input, &mut out)
    }

    #[test]
    fn konfirmasi_yes_n_dan_default() {
        assert!(confirm(false, true, "\n").unwrap());
        assert!(confirm(false, true, "y\n").unwrap());
        assert!(confirm(false, true, "YES\n").unwrap());
        assert!(confirm(false, true, "ya\n").unwrap());
        assert!(!confirm(false, true, "n\n").unwrap());
        assert!(!confirm(false, true, "tidak\n").unwrap());
        assert!(confirm(false, true, "mungkin\n").is_err());
    }

    #[test]
    fn konfirmasi_yes_flag_dan_non_tty() {
        assert!(confirm(true, false, "").unwrap());
        let err = confirm(false, false, "y\n").unwrap_err().to_string();
        assert!(err.contains("--yes"), "{err}");
    }

    #[test]
    fn banding_versi() {
        assert_eq!(compare_versions("v0.2.0", "0.1.3"), Some(Ordering::Greater));
        assert_eq!(compare_versions("2.13.9", "2.13.10"), Some(Ordering::Less));
        assert_eq!(compare_versions("0.2", "0.2.0"), Some(Ordering::Equal));
        assert_eq!(compare_versions("all-MiniLM-L6-v2", "0.2.0"), None);
        assert!(is_downgrade("v0.3.0", "0.2.0"));
        assert!(!is_downgrade("0.2.0", "0.2.0"));
        assert!(!is_downgrade("2.13.9", "2.13.10"));
    }

    #[test]
    fn url_manifest_pin_dan_validasi() {
        let opts = InitDownloadOpts {
            release_tag: Some("v0.2.0".into()),
            manifest_url: None,
            yes: true,
            force: false,
            scanner_manual: false,
            model_manual: false,
        };
        assert_eq!(
            manifest_url(&opts).unwrap(),
            "https://github.com/fhria5/phantomskill/releases/download/v0.2.0/manifest.json"
        );
        let bad = InitDownloadOpts {
            release_tag: Some("../jahat".into()),
            ..InitDownloadOpts {
                release_tag: None,
                manifest_url: None,
                yes: true,
                force: false,
                scanner_manual: false,
                model_manual: false,
            }
        };
        assert!(manifest_url(&bad).is_err());
        let evil = InitDownloadOpts {
            release_tag: None,
            manifest_url: Some("https://evil.example.com/manifest.json".into()),
            yes: true,
            force: false,
            scanner_manual: false,
            model_manual: false,
        };
        assert!(manifest_url(&evil).is_err());
    }
}
