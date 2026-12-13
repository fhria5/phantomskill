//! `phantomskill baseline sync` (spec v0.2.0 §3.2): pasang baseline
//! kurasi resmi dari paket baselines rilis (atau `--from-dir` offline)
//! tanpa menimpa baseline pengguna dan tanpa menyentuh override lokal.
//! Keputusan per entri: hash tidak cocok/tidak terindeks =
//! skipped_hash_mismatch; baseline lokal ada = kept_local (kecuali
//! origin curated + --force-curated); entri invalid/rule keras =
//! rejected per entri, lanjut entri lain, tanpa pemasangan parsial.
use crate::{print_json, sync_repo, Ctx, ProgressChoice, SyncOptions};
use phantomskill_core::dist::DistManifest;
use phantomskill_core::{download, now_rfc3339, Result};
use phantomskill_security::{baseline_hash, validate_baseline};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

pub struct BaselineSyncOpts {
    pub release_tag: Option<String>,
    pub from_dir: Option<PathBuf>,
    pub force_curated: bool,
    pub rescan: bool,
}

/// Manifest paket baselines (`starter/baselines/manifest.toml`, format
/// nyata PR1): field file bernama `baseline` (alias `file` diterima).
#[derive(Debug, Deserialize)]
struct BaselinesManifest {
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    package_version: Option<String>,
    #[serde(default)]
    baselines: Vec<BaselineEntry>,
}

#[derive(Debug, Deserialize)]
struct BaselineEntry {
    #[serde(default)]
    repo: String,
    #[serde(default)]
    #[allow(dead_code)]
    url: Option<String>,
    #[serde(default)]
    commit: String,
    #[serde(default)]
    skill: String,
    #[serde(default)]
    content_hash: String,
    #[serde(default, alias = "file")]
    baseline: String,
    #[serde(default)]
    entries: Option<usize>,
    #[serde(default)]
    reviewed_at: String,
}

struct Package {
    dir: PathBuf,
    version: String,
    /// SHA-256 paket rilis; None untuk --from-dir (bukan paket terverifikasi).
    sha256: Option<String>,
    from_dir: bool,
}

/// Tag rilis default = versi binary (spec §3.2), bukan latest.
pub fn default_release_tag() -> String {
    format!("v{}", env!("CARGO_PKG_VERSION"))
}

pub fn manifest_url_for_tag(tag: &str) -> Result<String> {
    if tag.is_empty()
        || !tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return Err(format!("--release-tag is invalid: {tag:?} (example: v0.2.1)").into());
    }
    Ok(format!(
        "https://github.com/fhria5/phantomskill/releases/download/{tag}/manifest.json"
    ))
}

/// Ambil paket dari rilis: unduh manifest, unduh paket baselines dengan
/// verifikasi SHA-256 jalur PR1, ekstrak ke staging. Checksum salah =
/// berhenti sebelum apa pun dipasang (fail-closed).
fn fetch_release_package(ctx: &Ctx, tag: &str) -> Result<Package> {
    let url = manifest_url_for_tag(tag)?;
    let bytes = download::fetch_bytes(&url, 1024 * 1024).map_err(|e| {
        format!(
            "fetching release manifest {tag} failed: {e}. Without network, use \
             --from-dir <baselines package folder>"
        )
    })?;
    let text = String::from_utf8(bytes).map_err(|_| "release manifest is not UTF-8; stopping")?;
    let manifest = DistManifest::parse(&text)?;
    if let Some(got) = &manifest.release_tag {
        if got != tag {
            return Err(
                format!("manifest release_tag {got} does not match tag {tag}; stopping").into(),
            );
        }
    }
    let entry = manifest.require("baselines", "any")?.clone();
    let max_bytes = ctx.config.update.max_package_mb * 1024 * 1024;
    let downloads = ctx.layout.downloads();
    std::fs::create_dir_all(&downloads)?;
    let archive = downloads.join(&entry.file);
    let cached_ok = archive.is_file()
        && phantomskill_core::sha256_file(&archive)
            .map(|h| h == entry.sha256)
            .unwrap_or(false);
    if !cached_ok {
        let pkg_url = download::sibling_url(&url, &entry.file)?;
        download::download_verified(
            &pkg_url,
            &archive,
            entry.size_bytes,
            &entry.sha256,
            max_bytes,
        )?;
    }
    let staging = ctx.layout.staging().join("baseline-sync");
    phantomskill_core::dist::install_package(&archive, &entry.sha256, &staging)?;
    Ok(Package {
        dir: staging,
        version: entry.version.clone(),
        sha256: Some(entry.sha256.clone()),
        from_dir: false,
    })
}

fn safe_rel(file: &str) -> Option<PathBuf> {
    if file.is_empty() {
        return None;
    }
    let mut out = PathBuf::new();
    for c in Path::new(file).components() {
        match c {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn valid_slug(s: &str) -> bool {
    !s.is_empty() && !s.contains('/') && !s.contains('\\') && s != ".." && s != "."
}

/// Hitung entri rules YAML (`- id:`) untuk cocokkan field entries manifest.
fn count_yaml_entries(content: &str) -> usize {
    content
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            t.starts_with("- id:") || t.starts_with("-id:")
        })
        .count()
}

/// Origin baseline lokal terpasang; None = belum ada. Meta lama tanpa
/// origin diperlakukan "user" (tidak pernah ditimpa, fail-safe).
fn local_origin(ctx: &Ctx, skill_id: &str) -> Option<String> {
    let dir = ctx.layout.baselines().join(skill_id.replace('/', "__"));
    if !dir.join("baseline.yaml").is_file() && !dir.join("meta.json").is_file() {
        return None;
    }
    let meta: Option<serde_json::Value> = std::fs::read_to_string(dir.join("meta.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    Some(
        meta.as_ref()
            .and_then(|m| m.get("origin"))
            .and_then(|v| v.as_str())
            .unwrap_or("user")
            .to_string(),
    )
}

/// Pasang baseline+meta tanpa parsial: tulis ke folder sementara di
/// baselines/, lalu tukar dengan tujuan (tujuan lama diparkir dan
/// dikembalikan bila rename gagal).
fn install_baseline(
    ctx: &Ctx,
    skill_id: &str,
    content: &str,
    meta: &serde_json::Value,
) -> Result<()> {
    let base = ctx.layout.baselines();
    std::fs::create_dir_all(&base)?;
    let dest = base.join(skill_id.replace('/', "__"));
    let tmp = base.join(format!(".sync-tmp-{}", std::process::id()));
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    std::fs::create_dir_all(&tmp)?;
    let write = (|| -> Result<()> {
        std::fs::write(tmp.join("baseline.yaml"), content)?;
        std::fs::write(tmp.join("meta.json"), meta.to_string())?;
        Ok(())
    })();
    if let Err(e) = write {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    let old = base.join(format!(".sync-old-{}", std::process::id()));
    if old.exists() {
        std::fs::remove_dir_all(&old)?;
    }
    let had_dest = dest.exists();
    if had_dest {
        std::fs::rename(&dest, &old)?;
    }
    match std::fs::rename(&tmp, &dest) {
        Ok(()) => {
            if had_dest {
                let _ = std::fs::remove_dir_all(&old);
            }
            Ok(())
        }
        Err(e) => {
            if had_dest {
                let _ = std::fs::rename(&old, &dest);
            }
            let _ = std::fs::remove_dir_all(&tmp);
            Err(e.into())
        }
    }
}

#[derive(Default)]
struct Summary {
    installed: Vec<String>,
    kept_local: Vec<String>,
    skipped_hash_mismatch: Vec<String>,
    rejected: Vec<serde_json::Value>,
}

pub fn run_baseline_sync(ctx: &Ctx, opts: &BaselineSyncOpts, json: bool) -> Result<i32> {
    let package = match &opts.from_dir {
        Some(dir) => {
            if !dir.join("manifest.toml").is_file() {
                return Err(format!(
                    "--from-dir {} does not contain a baselines package manifest.toml",
                    dir.display()
                )
                .into());
            }
            Package {
                dir: dir.clone(),
                version: String::new(), // diisi dari manifest bila ada
                sha256: None,
                from_dir: true,
            }
        }
        None => {
            let tag = opts.release_tag.clone().unwrap_or_else(default_release_tag);
            fetch_release_package(ctx, &tag)?
        }
    };
    let manifest_text = std::fs::read_to_string(package.dir.join("manifest.toml"))
        .map_err(|e| format!("reading baselines package manifest.toml failed: {e}"))?;
    let manifest: BaselinesManifest = toml::from_str(&manifest_text)
        .map_err(|e| format!("baselines package manifest.toml is invalid: {e}"))?;
    if manifest.baselines.is_empty() {
        return Err(
            "baselines package manifest.toml has no [[baselines]] entries; stopping".into(),
        );
    }
    let package_version = if package.from_dir {
        manifest
            .package_version
            .clone()
            .or_else(|| manifest.version.clone())
            .unwrap_or_else(|| "from-dir".to_string())
    } else {
        package.version.clone()
    };
    let package_root = package
        .dir
        .canonicalize()
        .unwrap_or_else(|_| package.dir.clone());

    let mut summary = Summary::default();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut installed_repos: BTreeSet<String> = BTreeSet::new();
    for entry in &manifest.baselines {
        let skill_id = format!("{}/{}", entry.repo, entry.skill);
        let reject = |summary: &mut Summary, reason: String| {
            summary.rejected.push(serde_json::json!({
                "skill_id": skill_id, "reason": reason,
            }));
        };
        // Validasi field manifest per entri (invalid = tolak entri ini).
        if !valid_slug(&entry.repo) || !valid_slug(&entry.skill) {
            reject(&mut summary, "manifest repo/skill is invalid".into());
            continue;
        }
        if !seen.insert(skill_id.clone()) {
            reject(&mut summary, "entri duplikat di manifest".into());
            continue;
        }
        if entry.commit.trim().is_empty()
            || entry.reviewed_at.trim().is_empty()
            || entry.content_hash.len() != 64
            || !entry.content_hash.chars().all(|c| c.is_ascii_hexdigit())
            || entry.entries.is_none()
        {
            reject(
                &mut summary,
                "manifest fields incomplete (commit/content_hash/entries/reviewed_at)".into(),
            );
            continue;
        }
        // 1) Tidak terindeks / hash tidak cocok: lewati, jangan pasang membabi buta.
        let skill = ctx.store.get_skill(&skill_id)?;
        let Some(skill) = skill.filter(|s| s.content_hash == entry.content_hash) else {
            summary.skipped_hash_mismatch.push(skill_id);
            continue;
        };
        // 2) Baseline lokal ada: jangan timpa, kecuali curated + --force-curated.
        if let Some(origin) = local_origin(ctx, &skill_id) {
            if !(origin == "curated" && opts.force_curated) {
                summary.kept_local.push(skill_id);
                continue;
            }
        }
        // 3) Baca + validasi file baseline paket.
        let Some(rel) = safe_rel(&entry.baseline) else {
            reject(&mut summary, "baseline file path is unsafe".into());
            continue;
        };
        let file_path = package_root.join(&rel);
        let canonical = match file_path.canonicalize() {
            Ok(p) if p.starts_with(&package_root) => p,
            _ => {
                reject(
                    &mut summary,
                    "baseline file missing / escapes the package folder".into(),
                );
                continue;
            }
        };
        let content = match std::fs::read_to_string(&canonical) {
            Ok(c) => c,
            Err(e) => {
                reject(&mut summary, format!("reading baseline file failed: {e}"));
                continue;
            }
        };
        if let Some(want) = entry.entries {
            let got = count_yaml_entries(&content);
            if got != want {
                reject(
                    &mut summary,
                    format!("entries manifest {want} != isi file {got}"),
                );
                continue;
            }
        }
        if let Err(e) = validate_baseline(&content, &ctx.config.security) {
            reject(&mut summary, e.to_string());
            continue;
        }
        // 4) Pasang origin curated + versi paket + audit per skill.
        // Override lokal tidak disentuh sama sekali jalur ini.
        let meta = serde_json::json!({
            "skill_id": skill_id,
            "content_hash": skill.content_hash,
            "commit": skill.commit,
            "reason": format!(
                "official curated baseline from package {package_version} (repo {} @ {}, reviewed {})",
                entry.repo, entry.commit, entry.reviewed_at
            ),
            "reviewer": "official baselines package",
            "reviewed_at": entry.reviewed_at,
            "installed_at": now_rfc3339(),
            "baseline_hash": baseline_hash(&content),
            "origin": "curated",
            "package_version": package_version,
        });
        install_baseline(ctx, &skill_id, &content, &meta)?;
        ctx.store.audit(
            "baseline_sync",
            &serde_json::json!({
                "skill_id": skill_id,
                "origin": "curated",
                "package_version": package_version,
                "content_hash": skill.content_hash,
                "baseline_hash": baseline_hash(&content),
                "force_curated": opts.force_curated,
                "from_dir": package.from_dir,
            }),
        )?;
        installed_repos.insert(entry.repo.clone());
        summary.installed.push(skill_id);
    }

    // Meta paket (spec §6.2) hanya untuk paket rilis terverifikasi;
    // --from-dir bukan paket rilis, tidak mengklaim versi/sha rilis.
    if let Some(sha) = &package.sha256 {
        ctx.store
            .set_meta("baselines_package_version", &package_version)?;
        ctx.store.set_meta("baselines_package_sha256", sha)?;
    }

    // Daftar terpasang dicetak SEBELUM progress rescan, supaya urutan
    // output terbaca: apa yang dipasang, lalu pindai ulangnya.
    if !json {
        println!("Baselines package {package_version}:");
        for id in &summary.installed {
            println!("  installed: {id}");
        }
        for id in &summary.kept_local {
            println!("  kept local (not overwritten): {id}");
        }
        for id in &summary.skipped_hash_mismatch {
            println!("  skipped (not indexed / content_hash mismatch): {id}");
        }
        for r in &summary.rejected {
            println!(
                "  rejected: {} — {}",
                r["skill_id"].as_str().unwrap_or(""),
                r["reason"].as_str().unwrap_or("")
            );
        }
        println!("Local overrides untouched.");
        if !summary.installed.is_empty() && !opts.rescan {
            println!(
                "Re-scan needed to apply: {} — run \
                 `phantomskill sync <repo>` or repeat with --rescan.",
                summary.installed.join(", ")
            );
        }
    }

    // Rescan hanya bila diminta; default cetak yang perlu pindai ulang.
    let mut rescan_results: Vec<serde_json::Value> = Vec::new();
    let mut rescan_errors: Vec<String> = Vec::new();
    if opts.rescan && !installed_repos.is_empty() {
        let repos = ctx.store.list_repos()?;
        for slug in &installed_repos {
            match repos.iter().find(|r| &r.slug == slug) {
                Some(repo) => {
                    let sync_opts = SyncOptions {
                        concurrency: None,
                        progress: ProgressChoice::Auto,
                        quiet: json,
                        json,
                    };
                    match sync_repo(ctx, repo, &sync_opts) {
                        Ok(v) => {
                            if v["scanner_errors"].as_u64().unwrap_or(0) > 0 {
                                rescan_errors.push(format!(
                                    "sync {slug}: {} skill(s) could not be scanned \
                                     (scanner/path failure)",
                                    v["scanner_errors"]
                                ));
                            }
                            rescan_results.push(v)
                        }
                        Err(e) => rescan_errors.push(format!("sync {slug}: {e}")),
                    }
                }
                None => rescan_errors.push(format!("repo {slug} is not registered locally")),
            }
        }
    }

    if json {
        print_json(&serde_json::json!({
            "installed": summary.installed,
            "kept_local": summary.kept_local,
            "skipped_hash_mismatch": summary.skipped_hash_mismatch,
            "rejected": summary.rejected,
            "package_version": package_version,
            "needs_rescan": summary.installed,
            "rescan": rescan_results,
            "rescan_errors": rescan_errors,
            "overrides_touched": false,
        }));
    } else {
        // Ringkasan rescan sekali saja, sesudah progress-nya.
        for s in &rescan_results {
            println!(
                "{} @ {}: {} skills, {} approved, {} quarantined, {} scanned, {} cached, {}s, {} workers",
                s["repo"].as_str().unwrap_or(""),
                &s["commit"].as_str().unwrap_or("")
                    [..12.min(s["commit"].as_str().unwrap_or("").len())],
                s["skills"],
                s["approved"],
                s["quarantined"],
                s["scanned"],
                s["cached"],
                s["duration_secs"],
                s["workers"]
            );
        }
        for e in &rescan_errors {
            eprintln!("Rescan failed: {e}");
        }
    }
    Ok(if rescan_errors.is_empty() { 0 } else { 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_dan_url_manifest() {
        assert_eq!(
            manifest_url_for_tag("v0.2.0").unwrap(),
            "https://github.com/fhria5/phantomskill/releases/download/v0.2.0/manifest.json"
        );
        assert!(manifest_url_for_tag("../jahat").is_err());
        assert!(manifest_url_for_tag("").is_err());
        assert!(default_release_tag().starts_with('v'));
    }

    #[test]
    fn path_dan_slug_aman() {
        assert!(safe_rel("anthropics-skills/pdf.yaml").is_some());
        assert!(safe_rel("../pdf.yaml").is_none());
        assert!(safe_rel("/etc/passwd").is_none());
        assert!(safe_rel("").is_none());
        assert!(valid_slug("anthropics-skills"));
        assert!(!valid_slug("a/b"));
        assert!(!valid_slug(".."));
        assert!(!valid_slug(""));
    }

    #[test]
    fn hitung_entries_yaml() {
        assert_eq!(count_yaml_entries("rules: []\n"), 0);
        assert_eq!(
            count_yaml_entries("rules:\n  - id: \"LP3\"\n  - id: \"SC4\"\n"),
            2
        );
    }

    #[test]
    fn manifest_format_nyata_starter() {
        // Format nyata starter/baselines/manifest.toml (field `baseline`).
        let text = r#"
[[baselines]]
repo = "anthropics-skills"
url = "https://github.com/anthropics/skills"
commit = "c82f95bc9d46711013adb11f692bcd915f559ce0"
skill = "pdf"
content_hash = "e7395391ac2391042edeafe61d95a8c551c43cbba18cbad97441852089c81584"
baseline = "anthropics-skills/pdf.yaml"
entries = 1
reviewed_at = "2026-12-12"
"#;
        let m: BaselinesManifest = toml::from_str(text).unwrap();
        assert_eq!(m.baselines.len(), 1);
        assert_eq!(m.baselines[0].baseline, "anthropics-skills/pdf.yaml");
        assert_eq!(m.baselines[0].entries, Some(1));
        // Alias `file` juga diterima.
        let m: BaselinesManifest = toml::from_str(&text.replace("baseline =", "file =")).unwrap();
        assert_eq!(m.baselines[0].baseline, "anthropics-skills/pdf.yaml");
    }
}
