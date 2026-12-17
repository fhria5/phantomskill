//! Postur data kerentanan (OSV/SC4) yang jujur.
//!
//! Snapshot lokal yang diakui pemindai adalah arsip per ekosistem
//! `<osv_dir>/PyPI/all.zip` dan `<osv_dir>/npm/all.zip` (format upstream
//! SkillSpector, dibaca lewat `SKILLSPECTOR_OSV_DB_PATH`). File lain di
//! folder osv BUKAN snapshot. Umur dihitung dari `snapshot.json`
//! (metadata refresh PhantomSkill) bila ada, selain itu dari mtime arsip
//! tertua. Tanpa snapshot segar dan tanpa lookup online eksplisit,
//! `vuln_check` adalah `not_run` — tidak pernah disamarkan jadi lolos.
use crate::{now_rfc3339, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const OSV_ECOSYSTEMS: &[&str] = &["PyPI", "npm"];
pub const OSV_BULK_BASE: &str = "https://osv-vulnerabilities.storage.googleapis.com";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OsvSnapshotMeta {
    pub source: String,
    pub fetched_at: String,
    pub fetched_at_epoch: i64,
    pub ecosystems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VulnCheck {
    /// Lookup online eksplisit (osv_lookup=true, opt-in jaringan).
    Online,
    /// Snapshot lokal ada dan umurnya <= batas segar.
    Snapshot { age_days: i64 },
    /// Snapshot lokal ada tapi lebih tua dari batas segar.
    Stale { age_days: i64 },
    /// Tidak ada snapshot dan tidak ada lookup online: SC4 hanya
    /// fallback statis pemindai, bukan cek CVE.
    NotRun,
}

impl VulnCheck {
    /// Label laporan persis: tidak pernah menyiratkan lolos.
    pub fn label(&self) -> String {
        match self {
            VulnCheck::Online => "online".into(),
            VulnCheck::Snapshot { age_days } => format!("snapshot (age {age_days} days)"),
            VulnCheck::Stale { age_days } => format!("stale (age {age_days} days)"),
            VulnCheck::NotRun => "not_run".into(),
        }
    }
    /// Nilai `osv_mode` lama untuk kompatibilitas laporan/DB.
    pub fn osv_mode(&self) -> &'static str {
        match self {
            VulnCheck::Online => "online",
            VulnCheck::Snapshot { .. } | VulnCheck::Stale { .. } => "local-snapshot",
            VulnCheck::NotRun => "local-fallback",
        }
    }
    /// Hanya snapshot segar / online yang boleh disebut terverifikasi
    /// penuh dari sisi kerentanan. Stale dan not_run tidak.
    pub fn fully_verified(&self) -> bool {
        matches!(self, VulnCheck::Online | VulnCheck::Snapshot { .. })
    }
}

#[derive(Debug, Clone)]
pub struct OsvState {
    pub check: VulnCheck,
    /// Sumber data untuk doctor: URL refresh, "local files", atau "-".
    pub source: String,
    pub ecosystems: Vec<String>,
    pub age_days: Option<i64>,
}

fn archive_path(osv_dir: &Path, ecosystem: &str) -> PathBuf {
    osv_dir.join(ecosystem).join("all.zip")
}

fn mtime_epoch(path: &Path) -> Option<i64> {
    let md = fs::metadata(path).ok()?;
    let t = md.modified().ok()?;
    t.duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .ok()
}

pub fn now_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Keadaan snapshot saat ini. `online` = config osv_lookup eksplisit.
pub fn osv_state(osv_dir: &Path, online: bool, max_age_days: i64) -> OsvState {
    osv_state_at(osv_dir, online, max_age_days, now_epoch())
}

pub fn osv_state_at(osv_dir: &Path, online: bool, max_age_days: i64, now: i64) -> OsvState {
    if online {
        return OsvState {
            check: VulnCheck::Online,
            source: "OSV.dev (online lookup, opt-in)".into(),
            ecosystems: OSV_ECOSYSTEMS.iter().map(|s| s.to_string()).collect(),
            age_days: Some(0),
        };
    }
    let present: Vec<&str> = OSV_ECOSYSTEMS
        .iter()
        .copied()
        .filter(|e| archive_path(osv_dir, e).is_file())
        .collect();
    if present.is_empty() {
        return OsvState {
            check: VulnCheck::NotRun,
            source: "-".into(),
            ecosystems: Vec::new(),
            age_days: None,
        };
    }
    let meta: Option<OsvSnapshotMeta> = fs::read_to_string(osv_dir.join("snapshot.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    let (fetched_epoch, source) = match &meta {
        Some(m) => (m.fetched_at_epoch, m.source.clone()),
        None => {
            // Tanpa metadata: umur dari arsip tertua, sumber tidak dikarang.
            let oldest = present
                .iter()
                .filter_map(|e| mtime_epoch(&archive_path(osv_dir, e)))
                .min()
                .unwrap_or(now);
            (oldest, "local files (no snapshot.json metadata)".into())
        }
    };
    let age_days = ((now - fetched_epoch).max(0)) / 86400;
    let check = if age_days <= max_age_days {
        VulnCheck::Snapshot { age_days }
    } else {
        VulnCheck::Stale { age_days }
    };
    OsvState {
        check,
        source,
        ecosystems: present.iter().map(|s| s.to_string()).collect(),
        age_days: Some(age_days),
    }
}

/// Segarkan snapshot dari bulk export OSV. Hanya dipanggil bila config
/// `osv_snapshot_refresh=true` (jaringan opt-in). Unduh ke file temp,
/// verifikasi magic zip + ukuran wajar, baru rename; kegagalan tidak
/// menyentuh snapshot lama dan tidak menaikkan postur laporan.
pub fn refresh_snapshot(osv_dir: &Path) -> Result<OsvSnapshotMeta> {
    refresh_snapshot_from(osv_dir, OSV_BULK_BASE)
}

pub fn refresh_snapshot_from(osv_dir: &Path, base: &str) -> Result<OsvSnapshotMeta> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("phantomskill")
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| format!("OSV refresh client failed: {e}"))?;
    let mut staged: Vec<(PathBuf, PathBuf)> = Vec::new();
    for eco in OSV_ECOSYSTEMS {
        let url = format!("{base}/{eco}/all.zip");
        let resp = client
            .get(&url)
            .send()
            .map_err(|e| format!("OSV refresh {eco} failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("OSV refresh {eco} failed: HTTP {}", resp.status()).into());
        }
        let bytes = resp
            .bytes()
            .map_err(|e| format!("OSV refresh {eco} read failed: {e}"))?;
        // Arsip bulk asli berukuran MB; tolak halaman galat/zip kosong.
        if bytes.len() < 1024 || !bytes.starts_with(b"PK\x03\x04") {
            return Err(format!(
                "OSV refresh {eco} failed: downloaded file is not a plausible zip ({} bytes)",
                bytes.len()
            )
            .into());
        }
        let dir = osv_dir.join(eco);
        fs::create_dir_all(&dir)?;
        let tmp = dir.join("all.zip.tmp");
        fs::write(&tmp, &bytes)?;
        staged.push((tmp, dir.join("all.zip")));
    }
    for (tmp, dest) in &staged {
        fs::rename(tmp, dest)?;
    }
    let meta = OsvSnapshotMeta {
        source: format!("{base}/{{PyPI,npm}}/all.zip"),
        fetched_at: now_rfc3339(),
        fetched_at_epoch: now_epoch(),
        ecosystems: OSV_ECOSYSTEMS.iter().map(|s| s.to_string()).collect(),
    };
    fs::create_dir_all(osv_dir)?;
    fs::write(
        osv_dir.join("snapshot.json"),
        serde_json::to_string_pretty(&meta)?,
    )?;
    Ok(meta)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_osv(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phantom-osv-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn write_archive(dir: &Path, eco: &str) {
        let d = dir.join(eco);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("all.zip"), b"PK\x03\x04fake").unwrap();
    }

    #[test]
    fn no_snapshot_is_not_run_and_not_verified() {
        let dir = temp_osv("empty");
        // File acak di folder osv bukan snapshot.
        fs::write(dir.join("random.txt"), b"x").unwrap();
        let s = osv_state_at(&dir, false, 30, 1_800_000_000);
        assert_eq!(s.check, VulnCheck::NotRun);
        assert_eq!(s.check.label(), "not_run");
        assert_eq!(s.check.osv_mode(), "local-fallback");
        assert!(!s.check.fully_verified());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fresh_and_stale_snapshot_age_from_metadata() {
        let dir = temp_osv("meta");
        write_archive(&dir, "PyPI");
        write_archive(&dir, "npm");
        let fetched = 1_800_000_000i64;
        let meta = OsvSnapshotMeta {
            source: "test".into(),
            fetched_at: "x".into(),
            fetched_at_epoch: fetched,
            ecosystems: vec!["PyPI".into(), "npm".into()],
        };
        fs::write(
            dir.join("snapshot.json"),
            serde_json::to_string(&meta).unwrap(),
        )
        .unwrap();
        let fresh = osv_state_at(&dir, false, 30, fetched + 5 * 86400);
        assert_eq!(fresh.check, VulnCheck::Snapshot { age_days: 5 });
        assert_eq!(fresh.check.label(), "snapshot (age 5 days)");
        assert!(fresh.check.fully_verified());
        let stale = osv_state_at(&dir, false, 30, fetched + 45 * 86400);
        assert_eq!(stale.check, VulnCheck::Stale { age_days: 45 });
        assert_eq!(stale.check.label(), "stale (age 45 days)");
        assert!(!stale.check.fully_verified());
        // Online eksplisit menang, tapi hanya bila config menyalakannya.
        let online = osv_state_at(&dir, true, 30, fetched + 45 * 86400);
        assert_eq!(online.check, VulnCheck::Online);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn snapshot_without_metadata_uses_mtime_and_honest_source() {
        let dir = temp_osv("mtime");
        write_archive(&dir, "PyPI");
        let s = osv_state_at(&dir, false, 30, now_epoch());
        assert!(matches!(s.check, VulnCheck::Snapshot { age_days: 0 }));
        assert!(s.source.contains("no snapshot.json"));
        assert_eq!(s.ecosystems, vec!["PyPI".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }
}
