//! `phantomskill update --check` (P1-F): kesegaran binary/scanner/
//! model/baselines/korpus. Tanpa `--check` murni lokal (tanpa jaringan):
//! status rilis `unknown`, tidak pernah diklaim up-to-date. Dengan
//! `--check` eksplisit, manifest rilis resmi diambil sekali (allowlist
//! host yang sama dengan init); kegagalan jaringan = `unknown` +
//! galat, bukan up-to-date. Tidak pernah auto-update/mengunduh paket.
use crate::init_download::{compare_versions, DEFAULT_MANIFEST_URL};
use crate::Ctx;
use phantomskill_core::dist::{DistManifest, PackageEntry};
use phantomskill_core::{download, target, Result};
use std::cmp::Ordering;
use std::path::Path;

pub const SIGNATURE_WARNING: &str = "no cosign/SLSA signature is published or verified yet; \
    integrity is SHA-256 against manifest.json from the same release only \
    (see docs/PROVENANCE-PROPOSAL.md)";

fn age_days(path: &Path) -> Option<i64> {
    let md = std::fs::metadata(path).ok()?;
    let t = md.modified().ok()?;
    let epoch = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    Some(((phantomskill_core::osv::now_epoch() - epoch).max(0)) / 86400)
}

/// Status satu komponen vs entri manifest. SHA paket sama = up_to_date
/// (bukti terkuat yang ada); selain itu banding versi numerik; versi
/// non-numerik tanpa SHA yang cocok = unknown, tidak ditebak.
pub fn component_status(
    installed_version: Option<&str>,
    installed_package_sha256: Option<&str>,
    entry: Option<&PackageEntry>,
) -> &'static str {
    let Some(entry) = entry else {
        return "unknown";
    };
    if installed_package_sha256 == Some(entry.sha256.as_str()) {
        return "up_to_date";
    }
    let Some(installed) = installed_version else {
        return "not_installed";
    };
    match compare_versions(installed, &entry.version) {
        Some(Ordering::Less) => "update_available",
        Some(Ordering::Equal) => {
            // Versi sama tapi SHA paket berbeda/tidak diketahui:
            // untuk binary (tanpa SHA terpasang) ini up-to-date;
            // komponen ber-SHA yang berbeda berarti paket berubah.
            if installed_package_sha256.is_some() {
                "update_available"
            } else {
                "up_to_date"
            }
        }
        Some(Ordering::Greater) => "newer_than_release",
        None => "unknown",
    }
}

fn component(
    name: &str,
    installed_version: Option<String>,
    installed_sha: Option<String>,
    age: Option<i64>,
    entry: Option<&PackageEntry>,
    checked: bool,
) -> serde_json::Value {
    serde_json::json!({
        "name": name,
        "installed_version": installed_version,
        "installed_package_sha256": installed_sha,
        "age_days": age,
        "latest_version": entry.map(|e| e.version.clone()),
        "latest_file": entry.map(|e| e.file.clone()),
        "status": if checked {
            component_status(
                installed_version.as_deref(),
                installed_sha.as_deref(),
                entry,
            )
        } else {
            "unknown"
        },
    })
}

pub fn run_update_check(
    ctx: &Ctx,
    check: bool,
    manifest_url: Option<&str>,
    json: bool,
) -> Result<i32> {
    let meta = |key: &str| ctx.store.get_meta(key).ok().flatten();
    let target_name = target::detect_target().unwrap_or("unknown");
    // Jaringan HANYA bila --check eksplisit dari user.
    let (manifest, release_error) = if check {
        let url = manifest_url.unwrap_or(DEFAULT_MANIFEST_URL);
        match download::fetch_bytes(url, 1024 * 1024)
            .and_then(|b| String::from_utf8(b).map_err(|_| "release manifest is not UTF-8".into()))
            .and_then(|text| DistManifest::parse(&text))
        {
            Ok(m) => (Some(m), None),
            Err(e) => (None, Some(e.to_string())),
        }
    } else {
        (None, None)
    };
    let checked = manifest.is_some();
    let entry = |name: &str, tgt: &str| manifest.as_ref().and_then(|m| m.find(name, tgt));

    let scanner_exe = ctx.scanner_executable();
    let components = vec![
        component(
            "binary",
            Some(env!("CARGO_PKG_VERSION").to_string()),
            None,
            std::env::current_exe().ok().and_then(|p| age_days(&p)),
            entry("phantomskill", target_name),
            checked,
        ),
        component(
            "scanner",
            meta("scanner_version"),
            meta("scanner_package_sha256"),
            scanner_exe.as_deref().and_then(age_days),
            entry("scanner", target_name),
            checked,
        ),
        component(
            "model",
            meta("model_version"),
            meta("model_package_sha256"),
            age_days(&ctx.layout.models()),
            entry("model", target_name),
            checked,
        ),
        component(
            "baselines",
            meta("baselines_package_version"),
            meta("baselines_package_sha256"),
            age_days(&ctx.layout.curated_baselines()),
            entry("baselines", "any"),
            checked,
        ),
    ];

    // Kesegaran korpus skill lokal: sinkronisasi repo terakhir.
    let now = phantomskill_core::osv::now_epoch();
    let repos: Vec<serde_json::Value> = ctx
        .store
        .list_repos()?
        .iter()
        .map(|r| {
            let age = r
                .last_sync_at
                .as_deref()
                .map(|ts| ((now - phantomskill_store::rfc3339_to_epoch(ts)).max(0)) / 86400);
            serde_json::json!({
                "slug": r.slug,
                "last_sync_at": r.last_sync_at,
                "last_commit": r.last_commit,
                "sync_status": r.sync_status,
                "age_days": age,
            })
        })
        .collect();
    let (approved, quarantined, pending) = ctx.store.counts()?;
    let osv = ctx.osv_state();
    let any_update = components.iter().any(|c| c["status"] == "update_available");
    // Status rilis keseluruhan: hanya up_to_date bila semua komponen
    // terbukti up_to_date/newer; selain itu unknown/update_available.
    let release_status = if !checked {
        "unknown"
    } else if any_update {
        "update_available"
    } else if components.iter().all(|c| {
        matches!(
            c["status"].as_str(),
            Some("up_to_date" | "newer_than_release")
        )
    }) {
        "up_to_date"
    } else {
        "unknown"
    };
    let out = serde_json::json!({
        "schema": "update-check/1",
        "checked_release": checked,
        "release_status": release_status,
        "release_tag": manifest.as_ref().and_then(|m| m.release_tag.clone()),
        "release_error": release_error,
        "target": target_name,
        "components": components,
        "corpus": {
            "repos": repos,
            "skills_approved": approved,
            "skills_quarantined": quarantined,
            "skills_pending": pending,
        },
        "vuln_check": osv.check.label(),
        "osv_age_days": osv.age_days,
        "signature": {"status": "absent", "warning": SIGNATURE_WARNING},
        "auto_update": false,
        "note": if check {
            "Check only: nothing was downloaded or installed. Update manually via the installer or `phantomskill init`."
        } else {
            "Local freshness only (no network). Pass --check to query the official release manifest."
        },
    });
    if json {
        crate::print_json(&out);
    } else {
        if check && !checked {
            println!(
                "Release check failed: {} — freshness unknown, not up-to-date.",
                out["release_error"].as_str().unwrap_or("unknown error")
            );
        } else if checked {
            println!(
                "Latest release: {}",
                out["release_tag"]
                    .as_str()
                    .unwrap_or("(manifest without release_tag)")
            );
        } else {
            println!("Local freshness (no network; pass --check for the release manifest):");
        }
        for c in out["components"].as_array().unwrap() {
            println!(
                "  {:<10} installed {} (age {}) latest {} -> {}",
                c["name"].as_str().unwrap_or_default(),
                c["installed_version"].as_str().unwrap_or("not installed"),
                c["age_days"]
                    .as_i64()
                    .map(|d| format!("{d} days"))
                    .unwrap_or_else(|| "unknown".into()),
                c["latest_version"].as_str().unwrap_or("unknown"),
                c["status"].as_str().unwrap_or_default(),
            );
        }
        println!(
            "Corpus: {} repo(s), {} approved / {} quarantined / {} pending; vuln_check={}",
            out["corpus"]["repos"]
                .as_array()
                .map(|r| r.len())
                .unwrap_or(0),
            approved,
            quarantined,
            pending,
            osv.check.label(),
        );
        for r in out["corpus"]["repos"].as_array().unwrap() {
            println!(
                "  {} last_sync {} (age {}) commit {}",
                r["slug"].as_str().unwrap_or_default(),
                r["last_sync_at"].as_str().unwrap_or("never"),
                r["age_days"]
                    .as_i64()
                    .map(|d| format!("{d} days"))
                    .unwrap_or_else(|| "unknown".into()),
                r["last_commit"].as_str().unwrap_or("-"),
            );
        }
        println!("Warning: {SIGNATURE_WARNING}.");
        println!("{}", out["note"].as_str().unwrap_or_default());
        if any_update {
            println!("An update is available; nothing was downloaded or installed.");
        }
    }
    // Galat jaringan saat --check eksplisit = exit 2 (unknown), supaya
    // skrip tidak membaca kegagalan sebagai up-to-date.
    Ok(if check && !checked { 2 } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(version: &str, sha: &str) -> PackageEntry {
        PackageEntry {
            name: "scanner".into(),
            version: version.into(),
            target: "linux-x64".into(),
            file: "scanner.tar.gz".into(),
            sha256: sha.into(),
            size_bytes: 1,
        }
    }

    #[test]
    fn component_status_never_guesses() {
        let e = entry("2.0.0", "aaa");
        assert_eq!(
            component_status(Some("1.0.0"), None, Some(&e)),
            "update_available"
        );
        assert_eq!(
            component_status(Some("2.0.0"), None, Some(&e)),
            "up_to_date"
        );
        assert_eq!(
            component_status(Some("3.0.0"), None, Some(&e)),
            "newer_than_release"
        );
        assert_eq!(component_status(None, None, Some(&e)), "not_installed");
        assert_eq!(component_status(Some("1.0.0"), None, None), "unknown");
        // SHA paket sama menang atas versi non-numerik.
        assert_eq!(
            component_status(Some("skillspector-registered"), Some("aaa"), Some(&e)),
            "up_to_date"
        );
        // Versi non-numerik tanpa SHA cocok: unknown.
        assert_eq!(
            component_status(Some("skillspector-registered"), Some("bbb"), Some(&e)),
            "unknown"
        );
        // Versi sama, SHA paket berbeda: paket berubah.
        assert_eq!(
            component_status(Some("2.0.0"), Some("bbb"), Some(&e)),
            "update_available"
        );
    }
}
