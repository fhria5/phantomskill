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
    /// Byte per arsip ekosistem saat refresh (aditif; metadata lama
    /// tanpa field ini tetap terbaca).
    #[serde(default)]
    pub archive_bytes: std::collections::BTreeMap<String, u64>,
    #[serde(default)]
    pub total_bytes: u64,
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

/// Arsip bulk asli berukuran MB dan zip utuh: header lokal di awal
/// dan End Of Central Directory (EOCD) di ekor. Zip terpotong,
/// halaman galat, dan file kosong ditolak fail-closed.
pub fn plausible_osv_zip(bytes: &[u8]) -> bool {
    if bytes.len() < 1024 || !bytes.starts_with(b"PK\x03\x04") {
        return false;
    }
    // EOCD 22 byte + komentar maks 65535; cari dari ekor.
    let tail_start = bytes.len().saturating_sub(22 + 65535);
    bytes[tail_start..].windows(4).any(|w| w == b"PK\x05\x06")
}

fn archive_plausible(path: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let Ok(len) = f.metadata().map(|m| m.len()) else {
        return false;
    };
    if len < 1024 {
        return false;
    }
    let mut head = [0u8; 4];
    if f.read_exact(&mut head).is_err() || &head != b"PK\x03\x04" {
        return false;
    }
    let tail_len = len.min(22 + 65535);
    if f.seek(SeekFrom::Start(len - tail_len)).is_err() {
        return false;
    }
    let mut tail = vec![0u8; tail_len as usize];
    if f.read_exact(&mut tail).is_err() {
        return false;
    }
    tail.windows(4).any(|w| w == b"PK\x05\x06")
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
        .filter(|e| archive_plausible(&archive_path(osv_dir, e)))
        .collect();
    // Snapshot hanya diakui bila KEDUA arsip ekosistem ada dan utuh;
    // satu arsip saja / arsip terpotong bukan cek CVE lengkap.
    if present.len() != OSV_ECOSYSTEMS.len() {
        return OsvState {
            check: VulnCheck::NotRun,
            source: "-".into(),
            ecosystems: Vec::new(),
            age_days: None,
        };
    }
    // Metadata rusak/tidak masuk akal tidak boleh menaikkan postur:
    // snapshot.json yang ada tapi tidak valid = not_run, bukan
    // fallback diam-diam ke mtime arsip.
    let meta_path = osv_dir.join("snapshot.json");
    let meta: Option<OsvSnapshotMeta> = if meta_path.is_file() {
        match fs::read_to_string(&meta_path)
            .ok()
            .and_then(|t| serde_json::from_str::<OsvSnapshotMeta>(&t).ok())
        {
            Some(m)
                if !m.source.trim().is_empty()
                    && m.fetched_at_epoch > 0
                    && m.fetched_at_epoch <= now + 86400
                    && OSV_ECOSYSTEMS
                        .iter()
                        .all(|e| m.ecosystems.iter().any(|x| x == e)) =>
            {
                Some(m)
            }
            _ => {
                return OsvState {
                    check: VulnCheck::NotRun,
                    source: "invalid snapshot.json metadata".into(),
                    ecosystems: present.iter().map(|s| s.to_string()).collect(),
                    age_days: None,
                };
            }
        }
    } else {
        None
    };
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
    refresh_snapshot_from_with_min(osv_dir, base, 1024)
}

/// `min_bytes` dipisah supaya tes mock bisa memakai zip kecil yang
/// tetap utuh; jalur produksi memakai batas 1024 di atas dan
/// validasi EOCD yang sama.
fn refresh_snapshot_from_with_min(
    osv_dir: &Path,
    base: &str,
    min_bytes: usize,
) -> Result<OsvSnapshotMeta> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("phantomskill")
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| format!("OSV refresh client failed: {e}"))?;
    let mut staged: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut archive_bytes = std::collections::BTreeMap::new();
    let attempt = (|| -> Result<()> {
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
            if bytes.len() < min_bytes || !plausible_osv_zip(&bytes) {
                return Err(format!(
                    "OSV refresh {eco} failed: downloaded file is not a complete zip ({} bytes)",
                    bytes.len()
                )
                .into());
            }
            archive_bytes.insert(eco.to_string(), bytes.len() as u64);
            let dir = osv_dir.join(eco);
            fs::create_dir_all(&dir)?;
            let tmp = dir.join("all.zip.tmp");
            fs::write(&tmp, &bytes)?;
            staged.push((tmp, dir.join("all.zip")));
        }
        Ok(())
    })();
    if let Err(e) = attempt {
        // Gagal di ekosistem mana pun: snapshot lama utuh, temp bersih.
        for (tmp, _) in &staged {
            let _ = fs::remove_file(tmp);
        }
        return Err(e);
    }
    // Kedua arsip terunduh+tervalidasi dulu, baru diganti.
    for (tmp, dest) in &staged {
        fs::rename(tmp, dest)?;
    }
    let total_bytes: u64 = archive_bytes.values().sum();
    let meta = OsvSnapshotMeta {
        source: format!("{base}/{{PyPI,npm}}/all.zip"),
        fetched_at: now_rfc3339(),
        fetched_at_epoch: now_epoch(),
        ecosystems: OSV_ECOSYSTEMS.iter().map(|s| s.to_string()).collect(),
        archive_bytes,
        total_bytes,
    };
    fs::create_dir_all(osv_dir)?;
    let tmp = osv_dir.join("snapshot.json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(&meta)?)?;
    fs::rename(&tmp, osv_dir.join("snapshot.json"))?;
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
    fn fake_zip() -> Vec<u8> {
        let mut v = b"PK\x03\x04".to_vec();
        v.resize(2048, 0);
        v.extend_from_slice(b"PK\x05\x06");
        v.resize(2048 + 22, 0);
        v
    }
    fn write_archive(dir: &Path, eco: &str) {
        let d = dir.join(eco);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("all.zip"), fake_zip()).unwrap();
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
            archive_bytes: Default::default(),
            total_bytes: 0,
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
        // Satu ekosistem saja bukan snapshot lengkap.
        let s = osv_state_at(&dir, false, 30, now_epoch());
        assert_eq!(s.check, VulnCheck::NotRun);
        write_archive(&dir, "npm");
        let s = osv_state_at(&dir, false, 30, now_epoch());
        assert!(matches!(s.check, VulnCheck::Snapshot { age_days: 0 }));
        assert!(s.source.contains("no snapshot.json"));
        assert_eq!(s.ecosystems, vec!["PyPI".to_string(), "npm".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Server HTTP loopback sekali pakai untuk tes refresh mock:
    /// memetakan path -> (status, body), melayani tepat N request.
    fn mock_osv_server(routes: Vec<(&'static str, u16, Vec<u8>)>, requests: usize) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for _ in 0..requests {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("").to_string();
                let (status, body) = routes
                    .iter()
                    .find(|(p, _, _)| *p == path)
                    .map(|(_, st, b)| (*st, b.clone()))
                    .unwrap_or((404, b"not found".to_vec()));
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn refresh_mock_success_writes_snapshot_and_age() {
        let dir = temp_osv("refresh-ok");
        let zip = fake_zip();
        let base = mock_osv_server(
            vec![
                ("/PyPI/all.zip", 200, zip.clone()),
                ("/npm/all.zip", 200, zip.clone()),
            ],
            2,
        );
        let meta = refresh_snapshot_from(&dir, &base).unwrap();
        assert_eq!(meta.total_bytes, (zip.len() * 2) as u64);
        assert_eq!(meta.archive_bytes["PyPI"], zip.len() as u64);
        let s = osv_state_at(&dir, false, 30, meta.fetched_at_epoch + 2 * 86400);
        assert_eq!(s.check, VulnCheck::Snapshot { age_days: 2 });
        assert!(s.source.contains(&base));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refresh_failure_keeps_old_snapshot_and_posture() {
        let dir = temp_osv("refresh-fail");
        write_archive(&dir, "PyPI");
        write_archive(&dir, "npm");
        let before = osv_state_at(&dir, false, 30, now_epoch());
        assert!(matches!(before.check, VulnCheck::Snapshot { .. }));
        // PyPI ok, npm 500: tidak ada arsip yang diganti, temp bersih.
        let base = mock_osv_server(
            vec![
                ("/PyPI/all.zip", 200, fake_zip()),
                ("/npm/all.zip", 500, b"boom".to_vec()),
            ],
            2,
        );
        assert!(refresh_snapshot_from(&dir, &base).is_err());
        let after = osv_state_at(&dir, false, 30, now_epoch());
        assert_eq!(after.check.label(), before.check.label());
        assert!(!dir.join("PyPI/all.zip.tmp").exists());
        assert!(!dir.join("snapshot.json").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refresh_truncated_archive_is_rejected() {
        let dir = temp_osv("refresh-trunc");
        let mut truncated = fake_zip();
        truncated.truncate(1500); // header ada, EOCD hilang
        let base = mock_osv_server(
            vec![
                ("/PyPI/all.zip", 200, truncated),
                ("/npm/all.zip", 200, fake_zip()),
            ],
            1,
        );
        assert!(refresh_snapshot_from(&dir, &base).is_err());
        assert_eq!(
            osv_state_at(&dir, false, 30, now_epoch()).check,
            VulnCheck::NotRun
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bad_snapshot_metadata_never_upgrades_posture() {
        let dir = temp_osv("bad-meta");
        write_archive(&dir, "PyPI");
        write_archive(&dir, "npm");
        fs::write(dir.join("snapshot.json"), "{not json").unwrap();
        let s = osv_state_at(&dir, false, 30, now_epoch());
        assert_eq!(s.check, VulnCheck::NotRun);
        assert!(!s.check.fully_verified());
        // Metadata masa depan jauh juga ditolak.
        let meta = OsvSnapshotMeta {
            source: "test".into(),
            fetched_at: "x".into(),
            fetched_at_epoch: now_epoch() + 365 * 86400,
            ecosystems: vec!["PyPI".into(), "npm".into()],
            archive_bytes: Default::default(),
            total_bytes: 0,
        };
        fs::write(
            dir.join("snapshot.json"),
            serde_json::to_string(&meta).unwrap(),
        )
        .unwrap();
        assert_eq!(
            osv_state_at(&dir, false, 30, now_epoch()).check,
            VulnCheck::NotRun
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
