//! Tipe domain, konfigurasi, path data, dan utilitas hash PhantomSkill.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub mod dist;
pub mod download;
pub mod osv;
pub mod target;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, BoxError>;

/// Naik bila semantik verdict berubah supaya cache scan lama tidak
/// dipakai ulang. gate-1.2.0: heuristik PH-CONCEAL/PH-CRED-EXFIL
/// di-scope ke SKILL.md + executable/code (P1-B); hard rule/kategori
/// SkillSpector tetap tanpa scope.
pub const GATE_VERSION: &str = "gate-1.2.0";
pub const SCHEMA_VERSION: i64 = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct Config {
    pub routing: RoutingConfig,
    pub embedding: EmbeddingConfig,
    pub security: SecurityConfig,
    pub sync: SyncConfig,
    pub learning: LearningConfig,
    pub update: UpdateConfig,
    pub logging: LoggingConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutingConfig {
    pub max_skills: usize,
    pub token_budget: usize,
    pub budget_safety_margin: f64,
    pub confidence_threshold: f64,
    pub suggestion_threshold: f64,
    pub allow_truncate: bool,
    /// Override lokal negative triggers per skill_id (spec v0.2.0 §4.1):
    /// `[routing.negative] "repo/skill" = ["spreadsheet", "excel"]`.
    pub negative: BTreeMap<String, Vec<String>>,
}
impl Default for RoutingConfig {
    fn default() -> Self {
        Self {
            max_skills: 3,
            token_budget: 6000,
            budget_safety_margin: 0.10,
            confidence_threshold: 0.55,
            suggestion_threshold: 0.35,
            allow_truncate: false,
            negative: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EmbeddingConfig {
    pub enabled: bool,
    pub model: String,
}
impl Default for EmbeddingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            model: "all-MiniLM-L6-v2-quantized".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SecurityConfig {
    pub scanner: String,
    pub phantom_rules: bool,
    pub scan_mode: String,
    pub osv_lookup: bool,
    pub osv_snapshot_refresh: bool,
    /// Umur maksimum snapshot OSV lokal agar disebut segar (hari).
    pub osv_max_age_days: i64,
    pub pass_max_risk: i64,
    pub hard_block_rules: Vec<String>,
    pub hard_block_categories: Vec<String>,
    pub scan_workers: usize,
    pub scan_timeout_secs: u64,
    pub scan_budget_secs: u64,
    /// P2-B: setelah N error pindai beruntun untuk content hash yang
    /// sama, sync melewati pindai ulang dan mengarantina dengan alasan
    /// terlihat. 0 = tidak pernah lewati (default konservatif: retry
    /// tiap sync). Skill tidak pernah dihapus/diloloskan oleh ini.
    pub scan_error_skip_after: u64,
    /// Path executable bundle SkillSpector terdaftar (diisi init --scanner-path).
    pub scanner_path: Option<String>,
    /// P1-E: bila true, routing/load hanya untuk skill fully_verified
    /// (verdict pass + vuln_check online/snapshot segar saat pindai).
    /// Default false = perilaku lama: verdict pass saja cukup routable,
    /// termasuk vuln_check=not_run. Override manusia tetap berlaku
    /// (keputusan eksplisit beralasan + audit, lihat README).
    pub require_fully_verified: bool,
}
pub const DEFAULT_HARD_RULES: &[&str] = &["P1", "P2", "P3", "P4", "E2", "E3", "E4", "SC2", "SC6"];
impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            scanner: "skillspector".into(),
            phantom_rules: true,
            scan_mode: "no-llm".into(),
            osv_lookup: false,
            osv_snapshot_refresh: false,
            osv_max_age_days: 30,
            pass_max_risk: 20,
            hard_block_rules: DEFAULT_HARD_RULES.iter().map(|s| s.to_string()).collect(),
            hard_block_categories: vec!["Prompt Injection".into()],
            // 0 = otomatis: min(4, available_parallelism).
            // Nilai eksplisit lama (mis. 4) tetap dihormati.
            scan_workers: 0,
            scan_timeout_secs: 300,
            scan_budget_secs: 0,
            scan_error_skip_after: 0,
            scanner_path: None,
            require_fully_verified: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncConfig {
    pub on_startup: bool,
    pub scheduled: bool,
    pub strict: bool,
    pub max_repo_mb: u64,
    pub max_skill_mb: u64,
}
impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            on_startup: false,
            scheduled: false,
            strict: false,
            max_repo_mb: 200,
            max_skill_mb: 20,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LearningConfig {
    pub enabled: bool,
    pub half_life_days: u64,
    /// Jendela atribusi route->load (menit); 0 = atribusi dimatikan.
    pub attribution_window_mins: u64,
}
impl Default for LearningConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            half_life_days: 90,
            attribution_window_mins: 30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateConfig {
    pub check_on_startup: bool,
    pub auto_update: bool,
    /// Kanal rilis untuk unduhan init: hanya "stable" (releases/latest).
    pub release_channel: String,
    /// Batas absolut ukuran satu paket unduhan init (MiB).
    pub max_package_mb: u64,
}
impl Default for UpdateConfig {
    fn default() -> Self {
        Self {
            check_on_startup: false,
            auto_update: false,
            release_channel: "stable".into(),
            max_package_mb: 256,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LoggingConfig {
    pub level: String,
    pub local_analytics: bool,
}
impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            level: "info".into(),
            local_analytics: false,
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Result<Config> {
        if !path.exists() {
            return Ok(Config::default());
        }
        let text = fs::read_to_string(path)?;
        let cfg: Config = toml::from_str(&text)
            .map_err(|e| format!("config {} is invalid: {e}", path.display()))?;
        cfg.validate()?;
        Ok(cfg)
    }
    pub fn validate(&self) -> Result<()> {
        if self.security.scanner != "skillspector" {
            return Err("security.scanner must be \"skillspector\"; the scanner cannot be disabled/replaced in the MVP".into());
        }
        if !self.security.phantom_rules {
            return Err("security.phantom_rules cannot be disabled".into());
        }
        if self.security.scan_mode != "no-llm" {
            return Err("security.scan_mode must be \"no-llm\" in the MVP".into());
        }
        if self.routing.max_skills == 0 || self.routing.max_skills > 3 {
            return Err("routing.max_skills must be 1..=3 in the MVP".into());
        }
        if !(1..=365).contains(&self.security.osv_max_age_days) {
            return Err("security.osv_max_age_days must be 1..=365".into());
        }
        if !(1..=3600).contains(&self.security.scan_timeout_secs) {
            return Err("security.scan_timeout_secs must be 1..=3600".into());
        }
        if self.security.scan_budget_secs > 86400 {
            return Err("security.scan_budget_secs must be 0 (unlimited) or 1..=86400".into());
        }
        if self.security.scan_error_skip_after > 100 {
            return Err("security.scan_error_skip_after must be 0 (never skip) or 1..=100".into());
        }
        if self.security.scan_workers > 32 {
            return Err("security.scan_workers must be 0 (automatic) or 1..=32".into());
        }
        if !(16..=1024).contains(&self.update.max_package_mb) {
            return Err("update.max_package_mb must be 16..=1024".into());
        }
        if self.update.release_channel != "stable" {
            return Err("only update.release_channel \"stable\" is supported".into());
        }
        if self.learning.attribution_window_mins > 1440 {
            return Err("learning.attribution_window_mins must be 0..=1440".into());
        }
        for (skill_id, entries) in &self.routing.negative {
            if skill_id.trim().is_empty() {
                return Err("routing.negative: skill_id must not be empty".into());
            }
            if entries.len() > 16 {
                return Err(format!(
                    "routing.negative[{skill_id:?}] allows at most 16 entries, not {}",
                    entries.len()
                )
                .into());
            }
            for e in entries {
                if e.trim().is_empty() || e.chars().count() > 40 {
                    return Err(format!(
                        "routing.negative[{skill_id:?}] entries must be 1..=40 chars: {e:?}"
                    )
                    .into());
                }
            }
        }
        Ok(())
    }
    /// Peringatan config yang melemahkan gerbang (untuk doctor + audit).
    pub fn security_warnings(&self) -> Vec<String> {
        let mut w = Vec::new();
        if self.security.pass_max_risk > 20 {
            w.push(format!(
                "pass_max_risk={} is above the LOW band (20)",
                self.security.pass_max_risk
            ));
        }
        for r in DEFAULT_HARD_RULES {
            if !self.security.hard_block_rules.iter().any(|x| x == r) {
                w.push(format!(
                    "hard_block_rules is missing built-in hard rule {r}"
                ));
            }
        }
        if !self
            .security
            .hard_block_categories
            .iter()
            .any(|x| x == "Prompt Injection")
        {
            w.push("hard_block_categories is missing \"Prompt Injection\"".into());
        }
        if self.security.osv_lookup {
            w.push("osv_lookup=true: dependency names are sent to OSV.dev during scans".into());
        }
        w
    }
    pub fn to_toml(&self) -> Result<String> {
        Ok(toml::to_string_pretty(self)?)
    }
}

/// Worker pindai otomatis: min(4, core logis). Tiap worker = satu proses
/// bundle pemindai; RAM adalah batas nyata, bukan CPU saja. Nilai config
/// eksplisit / flag tetap dihormati (lihat effective_scan_workers_with).
pub fn auto_scan_workers(parallelism: usize) -> usize {
    parallelism.clamp(1, 4)
}

/// Worker pindai efektif. Presedensi: flag `--concurrency` > config
/// `security.scan_workers` eksplisit (≠0) > otomatis dari CPU.
/// Nilai di luar 1..=32 adalah galat (flag 0 juga galat: 0 hanya
/// berarti otomatis di config, bukan di flag).
pub fn effective_scan_workers(flag: Option<usize>, cfg_workers: usize) -> Result<usize> {
    let parallelism = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    effective_scan_workers_with(flag, cfg_workers, parallelism)
}

/// Sama seperti `effective_scan_workers`, parallelism diinjeksi untuk uji.
pub fn effective_scan_workers_with(
    flag: Option<usize>,
    cfg_workers: usize,
    parallelism: usize,
) -> Result<usize> {
    if let Some(n) = flag {
        if !(1..=32).contains(&n) {
            return Err(format!("--concurrency must be 1..=32, not {n}").into());
        }
        return Ok(n);
    }
    if cfg_workers != 0 {
        if cfg_workers > 32 {
            return Err(format!(
                "security.scan_workers must be 0 (automatic) or 1..=32, not {cfg_workers}"
            )
            .into());
        }
        return Ok(cfg_workers);
    }
    Ok(auto_scan_workers(parallelism))
}

/// Direktori data: flag > PHANTOMSKILL_HOME > standar OS.
pub fn resolve_data_dir(flag: Option<&Path>) -> PathBuf {
    if let Some(p) = flag {
        return p.to_path_buf();
    }
    if let Ok(v) = std::env::var("PHANTOMSKILL_HOME") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join("Library/Application Support/PhantomSkill");
        }
    }
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("PhantomSkill");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("phantomskill");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".local/share/phantomskill")
}

/// Kanonikalisasi path yang mungkin belum ada: komponen symlink pada
/// leluhur yang sudah ada diselesaikan, sisa path ditempel apa adanya.
/// Pemindai eksternal menolak input yang parent-nya symlink, jadi path
/// data/skill yang sah lewat symlink harus dikirim dalam bentuk nyata.
pub fn canonicalize_lenient(path: &Path) -> PathBuf {
    if let Ok(p) = path.canonicalize() {
        return p;
    }
    let mut ancestor = path;
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    while let Some(parent) = ancestor.parent() {
        if let Some(name) = ancestor.file_name() {
            rest.push(name.to_os_string());
        }
        ancestor = parent;
        let probe = if ancestor.as_os_str().is_empty() {
            Path::new(".")
        } else {
            ancestor
        };
        if let Ok(mut base) = probe.canonicalize() {
            for part in rest.iter().rev() {
                base.push(part);
            }
            return base;
        }
        if ancestor.as_os_str().is_empty() {
            break;
        }
    }
    path.to_path_buf()
}

#[derive(Debug, Clone)]
pub struct Layout {
    pub root: PathBuf,
}
impl Layout {
    pub fn new(root: PathBuf) -> Self {
        // Selesaikan symlink data-dir sejak awal: semua path turunan
        // (staging skill, baseline, laporan, osv) lalu bebas symlink
        // parent, yang ditolak pemindai eksternal.
        Self {
            root: canonicalize_lenient(&root),
        }
    }
    pub fn db(&self) -> PathBuf {
        self.root.join("phantomskill.db")
    }
    pub fn config(&self) -> PathBuf {
        self.root.join("config.toml")
    }
    pub fn repos(&self) -> PathBuf {
        self.root.join("repos")
    }
    pub fn staging(&self) -> PathBuf {
        self.root.join("staging")
    }
    pub fn reports(&self) -> PathBuf {
        self.root.join("reports")
    }
    pub fn scanner(&self) -> PathBuf {
        self.root.join("scanner")
    }
    pub fn models(&self) -> PathBuf {
        self.root.join("models")
    }
    pub fn osv(&self) -> PathBuf {
        self.root.join("osv")
    }
    pub fn baselines(&self) -> PathBuf {
        self.root.join("baselines")
    }
    /// Paket rilis terunduh terverifikasi (staging/downloads).
    pub fn downloads(&self) -> PathBuf {
        self.staging().join("downloads")
    }
    /// Baseline kurasi dari paket rilis (dipasang penuh oleh baseline sync, PR3).
    pub fn curated_baselines(&self) -> PathBuf {
        self.baselines().join("curated")
    }
    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }
    pub fn ensure(&self) -> Result<()> {
        for d in [
            self.root.clone(),
            self.repos(),
            self.staging(),
            self.reports(),
            self.scanner(),
            self.models(),
            self.osv(),
            self.baselines(),
            self.downloads(),
            self.logs(),
        ] {
            fs::create_dir_all(&d)?;
        }
        Ok(())
    }
}

/// Petunjuk ruang disk untuk galat ENOSPC (errno 28 / "No space left"),
/// supaya kegagalan init/unduh tidak tampil sebagai galat generik.
pub fn disk_space_hint(message: &str) -> Option<&'static str> {
    let lower = message.to_lowercase();
    if lower.contains("no space left")
        || lower.contains("os error 28")
        || lower.contains("error 28")
        || lower.contains("disk full")
        || lower.contains("not enough space")
    {
        Some(
            "this looks like a full disk (ENOSPC): PhantomSkill needs about \
             350 MB installed (binary + ~320 MB scanner/model/baselines data); \
             free up disk space and re-run",
        )
    } else {
        None
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
pub fn sha256_file(path: &Path) -> Result<String> {
    Ok(sha256_hex(&fs::read(path)?))
}

/// Daftar file rekursif terurut (relatif, path absolut). Symlink tidak diikuti.
pub fn walk_files(root: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut out = Vec::new();
    fn rec(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, PathBuf)>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut items: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        items.sort();
        for p in items {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if name == ".git" || name == "node_modules" {
                continue;
            }
            let md = match fs::symlink_metadata(&p) {
                Ok(m) => m,
                Err(_) => continue,
            };
            if md.file_type().is_symlink() {
                if let Ok(rel) = p.strip_prefix(root) {
                    out.push((rel.to_path_buf(), p.clone()));
                }
            } else if md.is_dir() {
                rec(root, &p, out);
            } else if md.is_file() {
                if let Ok(rel) = p.strip_prefix(root) {
                    out.push((rel.to_path_buf(), p.clone()));
                }
            }
        }
    }
    rec(root, root, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Hash isi folder skill: path relatif + isi file (symlink: targetnya).
pub fn hash_dir(root: &Path) -> Result<String> {
    let mut h = Sha256::new();
    for (rel, abs) in walk_files(root) {
        h.update(rel.to_string_lossy().as_bytes());
        h.update([0u8]);
        let md = fs::symlink_metadata(&abs)?;
        if md.file_type().is_symlink() {
            let target = fs::read_link(&abs)
                .map(|t| t.to_string_lossy().to_string())
                .unwrap_or_default();
            h.update(b"symlink:");
            h.update(target.as_bytes());
        } else {
            h.update(fs::read(&abs)?);
        }
        h.update([0u8]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

pub fn dir_size(root: &Path) -> u64 {
    walk_files(root)
        .iter()
        .filter_map(|(_, p)| fs::symlink_metadata(p).ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

/// Estimasi token terkalibrasi kasar (karakter/4); selalu dilabeli est_tokens.
pub fn estimate_tokens(text: &str) -> usize {
    let chars = text.chars().count();
    chars.div_ceil(4)
}

pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// Slug repo dari URL GitHub / path lokal: owner-repo.
pub fn repo_slug(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/').trim_end_matches(".git");
    let parts: Vec<&str> = trimmed
        .rsplit(['/', ':'])
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() >= 2 && trimmed.contains("github.com") {
        slugify(&format!("{}-{}", parts[1], parts[0]))
    } else if let Some(last) = parts.first() {
        slugify(last)
    } else {
        "repo".into()
    }
}

pub fn now_rfc3339() -> String {
    // Tanpa dependensi chrono: detik epoch + format kasar UTC dari SystemTime.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    rfc3339_from_epoch(secs)
}

/// Format epoch detik UTC sebagai RFC3339 `YYYY-MM-DDTHH:MM:SSZ`
/// (pola yang sama dengan `now_rfc3339`, leksikografis = kronologis).
pub fn rfc3339_from_epoch(secs: i64) -> String {
    let (y, mo, d, h, mi, s) = epoch_to_utc(secs);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}
fn epoch_to_utc(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (h, mi, s) = (
        (rem / 3600) as u32,
        ((rem % 3600) / 60) as u32,
        (rem % 60) as u32,
    );
    // Algoritma civil-from-days (Howard Hinnant).
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d, h, mi, s)
}

pub type JsonMap = BTreeMap<String, serde_json::Value>;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_default_valid_and_no_disable() {
        assert!(Config::default().validate().is_ok());
        let mut c = Config::default();
        c.security.phantom_rules = false;
        assert!(c.validate().is_err());
        let mut c = Config::default();
        c.security.scanner = "none".into();
        assert!(c.validate().is_err());
        let mut c = Config::default();
        c.update.max_package_mb = 8;
        assert!(c.validate().is_err());
        assert_eq!(Config::default().update.max_package_mb, 256);
    }
    #[test]
    fn require_fully_verified_defaults_off_and_parses() {
        assert!(!Config::default().security.require_fully_verified);
        let cfg: Config = toml::from_str("[security]\nrequire_fully_verified = true\n").unwrap();
        assert!(cfg.security.require_fully_verified);
        assert!(cfg.validate().is_ok());
        // Config lama tanpa field ini tetap terparse (default false).
        let cfg: Config = toml::from_str("[security]\nosv_lookup = false\n").unwrap();
        assert!(!cfg.security.require_fully_verified);
    }
    #[test]
    fn scan_workers_precedence_and_clamp() {
        // Otomatis: min(4, core).
        assert_eq!(auto_scan_workers(1), 1);
        assert_eq!(auto_scan_workers(2), 2);
        assert_eq!(auto_scan_workers(4), 4);
        assert_eq!(auto_scan_workers(8), 4);
        assert_eq!(auto_scan_workers(16), 4);
        assert_eq!(auto_scan_workers(128), 4);
        // Flag menang atas config dan CPU.
        assert_eq!(effective_scan_workers_with(Some(3), 4, 8).unwrap(), 3);
        assert_eq!(effective_scan_workers_with(Some(32), 0, 2).unwrap(), 32);
        // Config eksplisit lama dihormati.
        assert_eq!(effective_scan_workers_with(None, 4, 16).unwrap(), 4);
        // Config 0 = otomatis.
        assert_eq!(effective_scan_workers_with(None, 0, 8).unwrap(), 4);
        assert_eq!(effective_scan_workers_with(None, 0, 2).unwrap(), 2);
        // Di luar 1..=32 galat, termasuk flag 0.
        assert!(effective_scan_workers_with(Some(0), 0, 8).is_err());
        assert!(effective_scan_workers_with(Some(33), 0, 8).is_err());
        assert!(effective_scan_workers_with(None, 33, 8).is_err());
        // Default config baru otomatis; validasi menolak >32.
        assert_eq!(Config::default().security.scan_workers, 0);
        let mut c = Config::default();
        c.security.scan_workers = 33;
        assert!(c.validate().is_err());
        let mut c = Config::default();
        c.security.scan_workers = 4;
        assert!(c.validate().is_ok());
    }
    #[cfg(unix)]
    #[test]
    fn layout_resolves_symlinked_data_dir() {
        let base = std::env::temp_dir().join(format!("phantom-core-link-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let real = base.join("real");
        fs::create_dir_all(&real).unwrap();
        let link = base.join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        // Data-dir yang sudah ada lewat symlink -> path nyata.
        let layout = Layout::new(link.clone());
        assert_eq!(layout.root, real.canonicalize().unwrap());
        // Belum ada di bawah parent symlink -> leluhur diselesaikan.
        let layout = Layout::new(link.join("data"));
        assert_eq!(layout.root, real.canonicalize().unwrap().join("data"));
        assert_eq!(
            canonicalize_lenient(&link.join("staging/skill")),
            real.canonicalize().unwrap().join("staging/skill")
        );
        let _ = fs::remove_dir_all(&base);
    }
    #[test]
    fn disk_space_hint_enospc() {
        assert!(disk_space_hint("No space left on device (os error 28)").is_some());
        assert!(disk_space_hint("write failed: error 28").is_some());
        assert!(disk_space_hint("permission denied").is_none());
    }
    #[test]
    fn slug_and_repo_slug() {
        assert_eq!(
            repo_slug("https://github.com/anthropics/skills"),
            "anthropics-skills"
        );
        assert_eq!(
            repo_slug("https://github.com/obra/superpowers.git"),
            "obra-superpowers"
        );
        assert_eq!(slugify("Frontend Design!"), "frontend-design");
    }
    #[test]
    fn epoch_known() {
        assert_eq!(epoch_to_utc(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(epoch_to_utc(1797018628).0, 2026);
    }

    #[test]
    fn config_v020_learning_and_routing_negative() {
        let c = Config::default();
        assert_eq!(c.learning.attribution_window_mins, 30);
        assert!(c.routing.negative.is_empty());
        assert_eq!(SCHEMA_VERSION, 2);
        let mut c = Config::default();
        c.learning.attribution_window_mins = 1441;
        assert!(c.validate().is_err());
        c.learning.attribution_window_mins = 0; // atribusi mati: sah
        assert!(c.validate().is_ok());
        // TOML [routing.negative] + [learning] terparse.
        let cfg: Config = toml::from_str(
            "[learning]\nattribution_window_mins = 45\n[routing.negative]\n\"acme/pdf\" = [\"spreadsheet\", \"excel\"]\n",
        )
        .unwrap();
        assert_eq!(cfg.learning.attribution_window_mins, 45);
        assert_eq!(
            cfg.routing.negative["acme/pdf"],
            vec!["spreadsheet", "excel"]
        );
        assert!(cfg.validate().is_ok());
        // Batas 16 entri / 40 char.
        let mut c = Config::default();
        c.routing
            .negative
            .insert("a/b".into(), (0..17).map(|i| format!("x{i}")).collect());
        assert!(c.validate().is_err());
        let mut c = Config::default();
        c.routing
            .negative
            .insert("a/b".into(), vec!["x".repeat(41)]);
        assert!(c.validate().is_err());
        // Roundtrip to_toml tidak rusak oleh tabel bersarang.
        let text = cfg.to_toml().unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.routing.negative["acme/pdf"].len(), 2);
    }
}
