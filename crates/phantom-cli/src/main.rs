//! PhantomSkill CLI (Fase 2: fondasi + routing 3 lapis + MCP STDIO).
use clap::{Parser, Subcommand};
use phantomskill_core::osv::{osv_state, refresh_snapshot, OsvState};
use phantomskill_core::{
    effective_scan_workers, hash_dir, now_rfc3339, repo_slug, resolve_data_dir, sha256_file,
    Config, Layout, Result, GATE_VERSION,
};
use phantomskill_index::{discover_skills, parse_skill};
use phantomskill_mcp::service::{route_json, skill_json, PhantomService};
use phantomskill_security::{
    baseline_hash, completion_inspection, evaluate_gate, evaluate_gate_with_completion,
    phantom_rules_scan, validate_baseline, GateVerdict, SkillSpectorScanner, VerdictKind,
};
use phantomskill_store::{ScanRecord, Store};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

mod baseline_sync;
mod init_download;
mod inspect;
mod progress;
mod quarantine_report;
mod update_check;

use progress::{resolve_mode, Progress, ProgressChoice};

#[derive(Parser)]
#[command(
    name = "phantomskill",
    version,
    about = "Universal AI Skill Router — token-saving, safe by default"
)]
struct Cli {
    /// Data directory (default: OS standard; env PHANTOMSKILL_HOME)
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    /// JSON output for agents/scripts
    #[arg(long, global = true)]
    #[allow(dead_code)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Set up the data dir; without archive flags: download scanner+model+baselines
    /// from the official release after confirmation (or --yes), verifying SHA-256
    Init {
        /// Starter profession pack (curated repo list, not bundled skills)
        #[arg(long)]
        profile: Option<String>,
        /// Path to an already-downloaded SkillSpector bundle executable
        #[arg(long)]
        scanner_path: Option<PathBuf>,
        /// Already-downloaded local embedding model folder (AllMiniLML6V2Q)
        #[arg(long)]
        model_path: Option<PathBuf>,
        /// Scanner bundle package (.tar.gz/.zip; legacy .tar.xz accepted), offline path
        #[arg(long)]
        scanner_archive: Option<PathBuf>,
        /// Pinned SHA-256 of the scanner package (required with --scanner-archive)
        #[arg(long)]
        scanner_sha256: Option<String>,
        /// Model+ONNX Runtime package (.tar.gz/.zip; legacy .tar.xz accepted), offline path
        #[arg(long)]
        model_archive: Option<PathBuf>,
        /// Pinned SHA-256 of the model package (required with --model-archive)
        #[arg(long)]
        model_sha256: Option<String>,
        /// Pin the release tag for init downloads (e.g. v0.2.1)
        #[arg(long)]
        release_tag: Option<String>,
        /// Alternative manifest URL (HTTPS host allowlist; file:// for local testing)
        #[arg(long)]
        manifest_url: Option<String>,
        /// No network: requires complete scanner+model archives/paths
        #[arg(long)]
        offline: bool,
        /// Force re-download / allow downgrading
        #[arg(long)]
        force: bool,
        /// Confirm downloads non-interactively
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Manage skill source repos (GitHub or local folder)
    Repo {
        #[command(subcommand)]
        action: RepoAction,
    },
    /// Sync repos: fetch, discover skills, scan, quarantine/approve
    Sync {
        /// Only this repo slug (default: all registered repos)
        repo_slug: Option<String>,
        /// Fail on any quarantined skill
        #[arg(long)]
        strict: bool,
        /// Parallel scan workers 1..=32 (default: config scan_workers,
        /// 0/empty = automatic, min(4, cores)
        #[arg(long)]
        concurrency: Option<usize>,
        /// Mode progress di stderr: auto|tty|log|json|off
        #[arg(long, value_enum, default_value_t = ProgressChoice::Auto)]
        progress: ProgressChoice,
        /// No progress (summary still shown)
        #[arg(long)]
        quiet: bool,
    },
    /// List indexed skills
    List {
        /// Filter by status: approved | quarantined
        #[arg(long)]
        status: Option<String>,
        /// Filter by repo slug
        #[arg(long)]
        repo: Option<String>,
    },
    /// Show one skill's details
    Show {
        /// Skill id, e.g. anthropics-skills/pdf
        skill_id: String,
    },
    /// Decision view: hard/non-hard findings + snippets + guidance
    /// (exit 0 approved, 2 quarantined, 1 not found)
    Inspect {
        /// Skill id, e.g. anthropics-skills/pdf
        skill_id: String,
    },
    /// Scan one skill folder (or re-scan an indexed skill)
    Scan {
        /// Skill folder path or indexed skill id
        target: String,
    },
    /// Evaluate a SkillSpector JSON report against the gate policy (without scanning)
    GateCheckReport {
        /// Path to a SkillSpector JSON report
        report: PathBuf,
    },
    /// Quarantined skills
    Quarantine {
        #[command(subcommand)]
        action: QuarantineAction,
    },
    /// Override quarantine (humans only, reason required, audit-logged)
    Override {
        /// Quarantined skill id to override (humans only)
        skill_id: Option<String>,
        /// Written reason, stored in the audit log (required)
        #[arg(long)]
        reason: Option<String>,
        /// Skip the type-the-skill-id confirmation
        #[arg(long)]
        yes: bool,
        #[command(subcommand)]
        action: Option<OverrideAction>,
    },
    /// Pinned curated baselines for non-hard findings
    Baseline {
        #[command(subcommand)]
        action: BaselineAction,
    },
    /// Effective configuration
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Starter list per profession (repo addresses only)
    Starter {
        /// Starter profile name (available: developer)
        #[arg(long, default_value = "developer")]
        profile: String,
    },
    /// Health: scanner, DB, risky config, skill counts
    Doctor,
    /// Local gate calibration report (opt-in: logging.local_analytics;
    /// never transmitted, never changes a verdict)
    Report,
    /// Change report from the last sync (added/removed/modified, transitions)
    Changes {
        /// Only this repo slug (default: all registered repos)
        repo_slug: Option<String>,
    },
    /// Route a task to gate-approved skills (test routing from the terminal)
    Route {
        /// Task description to route
        task: String,
        /// Project directory for profile detection
        #[arg(long)]
        project: Option<PathBuf>,
        /// Context hint, e.g. "frontend, React"
        #[arg(long)]
        hint: Option<String>,
        /// Max skills to return (capped by config)
        #[arg(long)]
        max_skills: Option<usize>,
        /// Token budget for loaded skills (capped by config)
        #[arg(long)]
        token_budget: Option<usize>,
    },
    /// Search gate-approved skills by keyword/name
    Search {
        /// Keyword or skill name
        query: String,
        /// Max results
        #[arg(long, default_value_t = 5)]
        limit: usize,
    },
    /// Build the routing index (triggers/tags + embeddings of approved skills)
    Index {
        /// Force re-embedding all approved skills
        #[arg(long)]
        embed: bool,
    },
    /// Detected project profile
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },
    /// Local learning history
    Learning {
        #[command(subcommand)]
        action: LearningAction,
    },
    /// Freshness of binary/scanner/model/baselines/corpus.
    /// Without --check: local only, no network. With --check: query
    /// the official release manifest once. Never auto-updates.
    Update {
        /// Explicitly check the official release manifest (network)
        #[arg(long)]
        check: bool,
        /// Alternative manifest URL (HTTPS host allowlist; file:// for local testing)
        #[arg(long)]
        manifest_url: Option<String>,
    },
    /// MCP server (STDIO; called by MCP clients, not humans)
    Mcp {
        #[command(subcommand)]
        action: McpAction,
    },
}

#[derive(Subcommand)]
enum ProfileAction {
    /// Show the detected profile for a project directory
    Show {
        /// Project directory (default: current directory)
        #[arg(long)]
        project: Option<PathBuf>,
    },
    /// Delete the saved profile for a project directory
    Clear {
        /// Project directory (default: current directory)
        #[arg(long)]
        project: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum LearningAction {
    /// Show local learning history and counts
    Show,
    /// Delete all local learning history
    Clear,
    /// Turn local learning off and delete its history
    Off,
    /// Turn local learning on
    On,
}

#[derive(Subcommand)]
enum McpAction {
    /// Serve MCP over STDIO (phantom_route/load/search/status)
    Serve,
}

#[derive(Subcommand)]
enum RepoAction {
    /// Add a skill source repo (GitHub URL or local folder)
    Add {
        /// GitHub URL or local folder path
        url: String,
        /// Branch or ref to track
        #[arg(long, default_value = "main")]
        r#ref: String,
        /// Pin to this commit instead of following the ref
        #[arg(long)]
        pin: Option<String>,
    },
    /// List registered repos and their sync status
    List,
    /// Remove a repo from the index (cached files stay on disk)
    Remove {
        /// Repo slug, e.g. anthropics-skills
        slug: String,
    },
}

#[derive(Subcommand)]
enum QuarantineAction {
    /// List quarantined skills with reasons/findings summary
    List {
        /// Also write the list as JSON to this file
        #[arg(long)]
        export: Option<PathBuf>,
    },
    /// Batch review report grouped by rule, with evidence locations
    /// (read-only; never auto-overrides)
    Report {
        /// Also write the report as JSON to this file
        #[arg(long)]
        export: Option<PathBuf>,
    },
    /// Show why one skill is quarantined
    Show {
        /// Skill id, e.g. anthropics-skills/pdf
        skill_id: String,
    },
}

#[derive(Subcommand)]
enum OverrideAction {
    /// Revoke an active override
    Revoke {
        /// Skill id whose override is revoked
        skill_id: String,
    },
}

#[derive(Subcommand)]
enum BaselineAction {
    /// Install a curated baseline for a skill at its current content_hash
    Add {
        /// Skill id the baseline applies to
        skill_id: String,
        /// Baseline YAML file
        file: PathBuf,
        /// Why these findings are accepted (stored with the baseline)
        #[arg(long)]
        reason: String,
    },
    /// List installed baselines
    List,
    /// Install official curated baselines from the release baselines package
    /// (never overwrites user baselines / local overrides)
    Sync {
        /// Pin the release tag (default: binary version)
        #[arg(long)]
        release_tag: Option<String>,
        /// Local baselines package folder (offline/testing)
        #[arg(long)]
        from_dir: Option<PathBuf>,
        /// Overwrite already-installed curated-origin baselines
        /// (user baselines are never overwritten)
        #[arg(long)]
        force_curated: bool,
        /// Sync the affected repos right after installing
        #[arg(long)]
        rescan: bool,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Print the effective configuration
    Show,
    /// Print the config file path
    Path,
}

struct Ctx {
    layout: Layout,
    config: Config,
    store: Store,
    #[allow(dead_code)]
    json: bool,
}

impl Ctx {
    fn open(data_dir: Option<&Path>, json: bool) -> Result<Ctx> {
        let layout = Layout::new(resolve_data_dir(data_dir));
        layout.ensure()?;
        let config = Config::load(&layout.config())?;
        let store = Store::open(&layout.db())?;
        Ok(Ctx {
            layout,
            config,
            store,
            json,
        })
    }
    fn scanner_executable(&self) -> Option<PathBuf> {
        if let Ok(v) = std::env::var("PHANTOMSKILL_SCANNER") {
            if !v.is_empty() {
                return Some(PathBuf::from(v));
            }
        }
        if let Some(p) = &self.config.security.scanner_path {
            return Some(PathBuf::from(p));
        }
        if let Ok(Some(p)) = self.store.get_meta("scanner_path") {
            return Some(PathBuf::from(p));
        }
        for name in ["skillspector", "skillspector.exe"] {
            let candidate = self.layout.scanner().join("skillspector").join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
            let flat = self.layout.scanner().join(name);
            if flat.is_file() {
                return Some(flat);
            }
        }
        None
    }
    fn osv_state(&self) -> OsvState {
        osv_state(
            &self.layout.osv(),
            self.config.security.osv_lookup,
            self.config.security.osv_max_age_days,
        )
    }
    fn scanner_version(&self) -> String {
        self.store
            .get_meta("scanner_version")
            .ok()
            .flatten()
            .unwrap_or_else(|| "unknown".into())
    }
}

fn print_json<T: Serialize>(v: &T) {
    println!(
        "{}",
        serde_json::to_string_pretty(v).unwrap_or_else(|_| "{}".into())
    );
}

/// Starter terpin ke commit yang baseline kurasinya ditinjau terhadapnya,
/// supaya hasil sync/karantina stabil (bukan mengikuti main bergerak).
const STARTER_DEVELOPER: &[(&str, &str, &str)] = &[
    (
        "anthropics-skills",
        "https://github.com/anthropics/skills",
        "c82f95bc9d46711013adb11f692bcd915f559ce0",
    ),
    (
        "obra-superpowers",
        "https://github.com/obra/superpowers",
        "22f0b463e7a5e579904dd6211a520321035526f7",
    ),
];

struct ScanJob {
    skill_id: String,
    skill_dir: PathBuf,
    content_hash: String,
    baseline: Option<(String, String, PathBuf)>, // id, hash, path
}

/// Sebab job tidak menghasilkan verdict pindai normal. Semua sebab
/// berakhir karantina (fail-closed); dibedakan hanya untuk laporan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScanFailure {
    Budget,
    Timeout,
    ScannerError,
    Panic,
    ChronicErrorSkip,
}

struct ScanJobResult {
    job: ScanJob,
    verdict: GateVerdict,
    record: ScanRecord,
    failure: Option<ScanFailure>,
    vuln_check: String,
    fully_verified: bool,
}

/// Hasil karantina-error untuk job yang tidak terpindai (anggaran
/// habis / worker panik). Tidak pernah lolos.
fn quarantine_error_result(
    job: ScanJob,
    scanner_version: &str,
    reason: &str,
    failure: ScanFailure,
) -> ScanJobResult {
    let verdict = GateVerdict {
        kind: VerdictKind::Quarantine,
        reasons: vec![reason.to_string()],
        notes: Vec::new(),
        gate_version: GATE_VERSION.into(),
    };
    let record = ScanRecord {
        skill_id: job.skill_id.clone(),
        content_hash: job.content_hash.clone(),
        scanner_version: scanner_version.to_string(),
        gate_version: GATE_VERSION.into(),
        risk_score: None,
        severity: None,
        recommendation: None,
        max_issue_severity: None,
        analysis_completeness: None,
        osv_mode: "local-fallback".into(),
        baseline_id: None,
        baseline_hash: None,
        phantom_findings_json: "[]".into(),
        findings_json: "[]".into(),
        report_path: None,
        duration_ms: Some(0),
        scanned_at: now_rfc3339(),
        verdict: "error".into(),
        verdict_reasons_json: serde_json::to_string(&verdict.reasons).unwrap(),
    };
    ScanJobResult {
        job,
        verdict,
        record,
        failure: Some(failure),
        vuln_check: "not_run".into(),
        fully_verified: false,
    }
}

/// Pool worker terbatas atas daftar job terurut. Indeks atomik (bukan
/// antrean LIFO): job diambil sesuai urutan daftar, hasil dikembalikan
/// terurut indeks job apa pun concurrency-nya, supaya output dan
/// urutan `scan_reports` deterministik antar-run. Worker yang panik
/// tidak menggantung pool: indeks job-nya dikembalikan di daftar
/// kedua untuk dikarantina pemanggil (fail-closed), worker lain lanjut.
fn run_pool<J, R, F, D>(jobs: Vec<J>, workers: usize, work: F, on_done: D) -> (Vec<R>, Vec<usize>)
where
    J: Send,
    R: Send,
    F: Fn(J) -> R + Sync,
    D: Fn(Option<&R>) + Sync,
{
    let total = jobs.len();
    let slots: Vec<Mutex<Option<J>>> = jobs.into_iter().map(|j| Mutex::new(Some(j))).collect();
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, R)>> = Mutex::new(Vec::new());
    let panicked: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    let n_workers = workers.max(1).min(total.max(1));
    std::thread::scope(|scope| {
        for _ in 0..n_workers {
            scope.spawn(|| loop {
                let idx = next.fetch_add(1, Ordering::SeqCst);
                if idx >= total {
                    break;
                }
                let job = slots[idx]
                    .lock()
                    .unwrap()
                    .take()
                    .expect("slot job diambil dua kali");
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(job))) {
                    Ok(result) => {
                        on_done(Some(&result));
                        results.lock().unwrap().push((idx, result));
                    }
                    Err(_) => {
                        on_done(None);
                        panicked.lock().unwrap().push(idx);
                    }
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(idx, _)| *idx);
    let mut panicked = panicked.into_inner().unwrap();
    panicked.sort_unstable();
    (results.into_iter().map(|(_, r)| r).collect(), panicked)
}

struct SyncOptions {
    concurrency: Option<usize>,
    progress: ProgressChoice,
    quiet: bool,
    json: bool,
}

fn run_scan_job(
    ctx_cfg: &Config,
    scanner_exe: Option<PathBuf>,
    osv_dir: PathBuf,
    reports_dir: PathBuf,
    scanner_version: &str,
    job: ScanJob,
) -> ScanJobResult {
    let phantom_findings = phantom_rules_scan(&job.skill_dir);
    let report_path = reports_dir
        .join(job.skill_id.replace('/', "__"))
        .join(format!(
            "{}.json",
            &job.content_hash[..12.min(job.content_hash.len())]
        ));
    let state = osv_state(
        &osv_dir,
        ctx_cfg.security.osv_lookup,
        ctx_cfg.security.osv_max_age_days,
    );
    let (report, osv_mode, vuln_check, duration_ms, scan_error) = match &scanner_exe {
        Some(exe) => {
            let scanner = SkillSpectorScanner {
                executable: exe.clone(),
                osv_dir,
                timeout: Duration::from_secs(ctx_cfg.security.scan_timeout_secs),
                osv_lookup_online: ctx_cfg.security.osv_lookup,
                osv_mode: state.check.osv_mode().to_string(),
                vuln_check: state.check.label(),
            };
            let outcome = scanner.scan(
                &job.skill_dir,
                &report_path,
                job.baseline.as_ref().map(|b| b.2.as_path()),
            );
            (
                outcome.report,
                outcome.osv_mode,
                outcome.vuln_check,
                outcome.duration_ms,
                outcome.error,
            )
        }
        None => (
            None,
            "local-fallback".to_string(),
            "not_run".to_string(),
            0,
            Some("scanner bundle not registered yet (run init --scanner-path)".into()),
        ),
    };
    let failure = scan_error.as_ref().map(|e| {
        if e.starts_with("scan timeout") {
            ScanFailure::Timeout
        } else {
            ScanFailure::ScannerError
        }
    });
    let completion = report
        .as_ref()
        .map(|r| completion_inspection(&job.skill_dir, r));
    let mut verdict = evaluate_gate_with_completion(
        report.as_ref(),
        &phantom_findings,
        &ctx_cfg.security,
        job.baseline.is_some(),
        completion.as_ref(),
    );
    if let Some(err) = &scan_error {
        if verdict.kind == VerdictKind::Pass {
            verdict.kind = VerdictKind::Quarantine;
        }
        verdict.reasons.push(err.clone());
    }
    let ra = report.as_ref().and_then(|r| r.get("risk_assessment"));
    let get_s = |k: &str| {
        ra.and_then(|r| r.get(k))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    };
    let findings_json = report
        .as_ref()
        .and_then(|r| r.get("issues"))
        .map(|i| i.to_string())
        .unwrap_or_else(|| "[]".into());
    let record = ScanRecord {
        skill_id: job.skill_id.clone(),
        content_hash: job.content_hash.clone(),
        scanner_version: scanner_version.to_string(),
        gate_version: GATE_VERSION.into(),
        risk_score: ra.and_then(|r| r.get("score")).and_then(|v| v.as_i64()),
        severity: get_s("severity"),
        recommendation: get_s("recommendation"),
        max_issue_severity: get_s("max_issue_severity"),
        analysis_completeness: report
            .as_ref()
            .and_then(|r| r.pointer("/analysis_completeness/status"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        osv_mode,
        baseline_id: job.baseline.as_ref().map(|b| b.0.clone()),
        baseline_hash: job.baseline.as_ref().map(|b| b.1.clone()),
        phantom_findings_json: serde_json::to_string(&phantom_findings)
            .unwrap_or_else(|_| "[]".into()),
        findings_json,
        report_path: if report.is_some() {
            Some(report_path.to_string_lossy().to_string())
        } else {
            None
        },
        duration_ms: Some(duration_ms as i64),
        scanned_at: now_rfc3339(),
        // Error pemindai (timeout/gagal) dicatat verdict "error",
        // bukan "quarantine": status skill tetap quarantined
        // (fail-closed), tapi verdict error tidak pernah jadi cache
        // hit sehingga sync berikutnya benar-benar mencoba lagi.
        verdict: if scan_error.is_some() {
            "error"
        } else {
            match verdict.kind {
                VerdictKind::Pass => "pass",
                VerdictKind::Quarantine => "quarantine",
                VerdictKind::Error => "error",
            }
        }
        .into(),
        verdict_reasons_json: serde_json::to_string(
            &verdict
                .reasons
                .iter()
                .chain(verdict.notes.iter())
                .collect::<Vec<_>>(),
        )
        .unwrap_or_else(|_| "[]".into()),
    };
    let fully_verified =
        verdict.kind == VerdictKind::Pass && scan_error.is_none() && state.check.fully_verified();
    ScanJobResult {
        job,
        verdict,
        record,
        failure,
        vuln_check,
        fully_verified,
    }
}

/// Instalasi lama menyimpan deskripsi block scalar mentah (">", "|-")
/// sebelum parser menguraikannya; perbaiki tampilan dari cache lokal
/// tanpa memindai ulang (DB terperbaiki permanen pada sync berikutnya).
fn repair_description(ctx: &Ctx, skill: &mut phantomskill_store::Skill) {
    let d = skill.description.trim();
    if !matches!(d, ">" | "|" | ">-" | "|-" | ">+" | "|+") {
        return;
    }
    let Some(repo) = ctx
        .store
        .list_repos()
        .ok()
        .and_then(|repos| repos.into_iter().find(|r| r.id == skill.repo_id))
    else {
        return;
    };
    let root = ctx.layout.repos().join(&repo.slug).join(&skill.commit);
    if let Ok(meta) = parse_skill(&root, &root.join(&skill.rel_path)) {
        if !meta.description.is_empty() {
            skill.description = meta.description;
        }
    }
}

fn baseline_for(
    ctx: &Ctx,
    skill_id: &str,
    content_hash: &str,
) -> Option<(String, String, PathBuf)> {
    let dir = ctx.layout.baselines().join(skill_id.replace('/', "__"));
    let meta_path = dir.join("meta.json");
    let meta: serde_json::Value = std::fs::read_to_string(&meta_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())?;
    if meta.get("content_hash").and_then(|v| v.as_str()) != Some(content_hash) {
        return None; // baseline kedaluwarsa saat isi berubah
    }
    let file = dir.join("baseline.yaml");
    let content = std::fs::read_to_string(&file).ok()?;
    if validate_baseline(&content, &ctx.config.security).is_err() {
        return None;
    }
    Some((skill_id.to_string(), baseline_hash(&content), file))
}

fn sync_repo(
    ctx: &Ctx,
    repo_in: &phantomskill_store::Repo,
    opts: &SyncOptions,
) -> Result<serde_json::Value> {
    let started = Instant::now();
    // Instalasi lama: baris starter belum terpin dipaksa ke pin rilis ini
    // supaya upgrade tanpa re-init tetap stabil. Repo user tidak disentuh.
    let mut repo_owned = repo_in.clone();
    if repo_owned.source == "starter" {
        if let Some((_, url, pin)) = STARTER_DEVELOPER
            .iter()
            .find(|(slug, _, _)| *slug == repo_owned.slug)
        {
            if repo_owned.pin.as_deref() != Some(pin) {
                ctx.store
                    .upsert_repo(&repo_owned.slug, url, "main", Some(pin), "starter")?;
                ctx.store.audit(
                    "starter_pin_reconcile",
                    &serde_json::json!({"slug": repo_owned.slug, "pin": pin}),
                )?;
                repo_owned.pin = Some(pin.to_string());
            }
        }
    }
    let repo = &repo_owned;
    // Snapshot OSV: segarkan hanya bila opt-in eksplisit dan snapshot
    // absen/basi. Kegagalan refresh tidak menaikkan postur laporan.
    let mut osv_refresh_error: Option<String> = None;
    let mut osv_refresh: Option<serde_json::Value> = None;
    if ctx.config.security.osv_snapshot_refresh && !ctx.config.security.osv_lookup {
        let before = ctx.osv_state();
        if !before.check.fully_verified() {
            match refresh_snapshot(&ctx.layout.osv()) {
                Ok(meta) => {
                    ctx.store.audit(
                        "osv_snapshot_refresh",
                        &serde_json::json!({
                            "source": meta.source, "ecosystems": meta.ecosystems,
                            "archive_bytes": meta.archive_bytes,
                            "total_bytes": meta.total_bytes,
                        }),
                    )?;
                    osv_refresh = Some(serde_json::json!({
                        "source": meta.source,
                        "fetched_at": meta.fetched_at,
                        "archive_bytes": meta.archive_bytes,
                        "total_bytes": meta.total_bytes,
                    }));
                }
                Err(e) => osv_refresh_error = Some(e.to_string()),
            }
        }
    }
    let osv = ctx.osv_state();
    // Keadaan skill sebelum sync untuk change report.
    let previous: BTreeMap<String, (String, String)> = ctx
        .store
        .list_skills(None, Some(&repo.slug))?
        .into_iter()
        .filter(|sk| sk.status != "removed_upstream")
        .map(|sk| (sk.id, (sk.content_hash, sk.status)))
        .collect();
    let previous_commit = repo.last_commit.clone();
    // Repo terpin yang commit-nya tidak berubah dan checkout-nya sudah
    // ada: pakai checkout itu, jangan unduh tarball yang sama lagi.
    let pinned_checkout = match (&repo.pin, &repo.last_commit) {
        (Some(pin), Some(last)) if pin == last => {
            let dest = ctx.layout.repos().join(&repo.slug).join(pin);
            if dest.is_dir() {
                Some(dest)
            } else {
                None
            }
        }
        _ => None,
    };
    let (fetch_dir, commit) = match &pinned_checkout {
        Some(dest) => (dest.clone(), repo.pin.clone().unwrap()),
        None => {
            let fetch_dir = ctx.layout.staging().join(format!("fetch-{}", repo.slug));
            let commit =
                phantomskill_sync::fetch_source_pinned(&repo.url, &fetch_dir, repo.pin.as_deref())
                    .map_err(|e| format!("sync {} failed: {e}", repo.slug))?;
            (fetch_dir, commit)
        }
    };
    let skill_dirs = discover_skills(&fetch_dir);
    let mut jobs: Vec<ScanJob> = Vec::new();
    let mut metas: BTreeMap<String, (phantomskill_index::SkillMeta, PathBuf)> = BTreeMap::new();
    let mut seen_ids: Vec<String> = Vec::new();
    let mut cached = 0usize;
    let mut cached_verdict: BTreeMap<String, String> = BTreeMap::new();
    for dir in &skill_dirs {
        let meta = parse_skill(&fetch_dir, dir)?;
        let skill_id = format!("{}/{}", repo.slug, meta.name);
        seen_ids.push(skill_id.clone());
        let baseline = baseline_for(ctx, &skill_id, &meta.content_hash);
        let baseline_hash = baseline.as_ref().map(|b| b.1.as_str());
        let cache_verdict = ctx.store.cached_scan(
            &skill_id,
            &meta.content_hash,
            &ctx.scanner_version(),
            GATE_VERSION,
            baseline_hash,
        )?;
        if let Some(v) = cache_verdict {
            cached += 1;
            cached_verdict.insert(skill_id.clone(), v);
        } else {
            jobs.push(ScanJob {
                skill_id: skill_id.clone(),
                skill_dir: dir.clone(),
                content_hash: meta.content_hash.clone(),
                baseline,
            });
        }
        metas.insert(skill_id, (meta, dir.clone()));
    }

    // Pindai paralel terbatas + anggaran waktu total. Job terurut
    // skill_id dan hasil terurut sama, apa pun concurrency-nya.
    let workers = effective_scan_workers(opts.concurrency, ctx.config.security.scan_workers)?;
    let budget = ctx.config.security.scan_budget_secs;
    let scan_started = Instant::now();
    jobs.sort_by(|a, b| a.skill_id.cmp(&b.skill_id));
    // P2-B: skill dengan error beruntun >= ambang opt-in dilewati
    // pindainya, tetap dikarantina dengan alasan terlihat (tidak
    // dihapus, tidak diloloskan, tercatat sebagai verdict error baru).
    let skip_after = ctx.config.security.scan_error_skip_after;
    let mut chronic_skips: Vec<ScanJobResult> = Vec::new();
    if skip_after > 0 {
        let mut kept = Vec::new();
        for job in jobs {
            let errors = ctx
                .store
                .consecutive_scan_errors(&job.skill_id, &job.content_hash)?;
            if errors >= skip_after {
                chronic_skips.push(quarantine_error_result(
                    job,
                    &ctx.scanner_version(),
                    &format!(
                        "scan skipped: {errors} consecutive scan errors for this content                          (security.scan_error_skip_after={skip_after}); quarantined,                          set it to 0 or change the skill to retry"
                    ),
                    ScanFailure::ChronicErrorSkip,
                ));
            } else {
                kept.push(job);
            }
        }
        jobs = kept;
    }
    let chronic_error_skips = chronic_skips.len();
    let chronic_error_skill_ids: Vec<String> = chronic_skips
        .iter()
        .map(|r| r.job.skill_id.clone())
        .collect();
    let total_jobs = jobs.len();
    let job_meta: Vec<(String, String)> = jobs
        .iter()
        .map(|j| (j.skill_id.clone(), j.content_hash.clone()))
        .collect();
    let mode = resolve_mode(
        opts.progress,
        opts.json,
        opts.quiet,
        std::io::stderr().is_terminal(),
        std::env::var_os("NO_COLOR").is_some(),
        std::env::var("TERM").map(|t| t == "dumb").unwrap_or(false),
    );
    let progress = Progress::new(mode, &repo.slug, total_jobs, cached, workers);
    let cfg = &ctx.config;
    let exe = ctx.scanner_executable();
    let osv_dir = ctx.layout.osv();
    let reports_dir = ctx.layout.reports();
    let version = ctx.scanner_version();
    let (mut results, panicked) = run_pool(
        jobs,
        workers,
        |job| {
            let job_started = Instant::now();
            let over_budget = budget > 0 && scan_started.elapsed().as_secs() >= budget;
            let result = if over_budget {
                quarantine_error_result(
                    job,
                    &version,
                    "scan time budget exhausted; not scanned yet",
                    ScanFailure::Budget,
                )
            } else {
                run_scan_job(
                    cfg,
                    exe.clone(),
                    osv_dir.clone(),
                    reports_dir.clone(),
                    &version,
                    job,
                )
            };
            (result, job_started.elapsed())
        },
        |done| match done {
            Some((result, duration)) => {
                progress.job_done(result.verdict.kind == VerdictKind::Pass, *duration)
            }
            // Worker panik: job dikarantina di bawah, hitungan berjalan
            // tetap maju sebagai karantina.
            None => progress.job_done(false, Duration::ZERO),
        },
    );
    let mut results: Vec<ScanJobResult> = results.drain(..).map(|(r, _)| r).collect();
    for idx in &panicked {
        let (skill_id, content_hash) = &job_meta[*idx];
        results.push(quarantine_error_result(
            ScanJob {
                skill_id: skill_id.clone(),
                skill_dir: PathBuf::new(),
                content_hash: content_hash.clone(),
                baseline: None,
            },
            &version,
            "scan worker panicked; not scanned yet",
            ScanFailure::Panic,
        ));
    }
    results.extend(chronic_skips);
    results.sort_by(|a, b| a.job.skill_id.cmp(&b.job.skill_id));
    let count_failure =
        |kind: ScanFailure| results.iter().filter(|r| r.failure == Some(kind)).count();
    let budget_exceeded = count_failure(ScanFailure::Budget);
    let timeouts = count_failure(ScanFailure::Timeout);
    let scanner_errors = count_failure(ScanFailure::ScannerError);
    let worker_panics = count_failure(ScanFailure::Panic);
    let mut verdict_by_id: BTreeMap<String, VerdictKind> = BTreeMap::new();
    for r in &results {
        ctx.store.insert_scan(&r.record)?;
        verdict_by_id.insert(r.job.skill_id.clone(), r.verdict.kind.clone());
    }

    // Pindahkan checkout ke repos/<slug>/<commit> (versi lama tetap ada).
    // Jalur checkout terpin yang sudah ada tidak dipindah/dihapus.
    if pinned_checkout.is_none() {
        let dest = ctx.layout.repos().join(&repo.slug).join(&commit);
        if !dest.exists() {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::rename(&fetch_dir, &dest)
                .or_else(|_| phantomskill_sync::copy_dir(&fetch_dir, &dest))?;
        }
        let _ = std::fs::remove_dir_all(&fetch_dir);
    }

    let (mut approved, mut quarantined) = (0usize, 0usize);
    for (skill_id, (meta, _dir)) in &metas {
        let status = if meta.oversized || meta.symlink_escape {
            quarantined += 1;
            "quarantined"
        } else {
            match verdict_by_id.get(skill_id) {
                Some(VerdictKind::Pass) => {
                    approved += 1;
                    "approved"
                }
                Some(_) => {
                    quarantined += 1;
                    "quarantined"
                }
                None => {
                    // Cache hit: status dari verdict cache itu sendiri,
                    // bukan baris skill lama.
                    match cached_verdict.get(skill_id).map(|v| v.as_str()) {
                        Some("pass") => {
                            approved += 1;
                            "approved"
                        }
                        _ => {
                            quarantined += 1;
                            "quarantined"
                        }
                    }
                }
            }
        };
        ctx.store.upsert_skill(
            skill_id,
            repo.id,
            &meta.name,
            &meta.description,
            &meta.rel_path,
            &meta.content_hash,
            &commit,
            meta.est_tokens as i64,
            meta.has_scripts,
            meta.metadata_incomplete,
            &serde_json::to_string(&meta.frontmatter).unwrap_or_else(|_| "{}".into()),
            status,
            &meta.tags,
            &meta.triggers,
        )?;
        ctx.store
            .set_skill_capabilities(skill_id, &meta.capabilities)?;
        ctx.store
            .set_skill_negative_triggers(skill_id, &meta.negative_triggers, "frontmatter")?;
    }
    let removed = ctx.store.mark_removed_upstream(repo.id, &seen_ids)?;
    ctx.store.mark_repo_synced(&repo.slug, &commit, "ok")?;
    // Change report: diff manifest sebelum vs sesudah sync ini.
    let current: BTreeMap<String, (String, String)> = ctx
        .store
        .list_skills(None, Some(&repo.slug))?
        .into_iter()
        .filter(|sk| sk.status != "removed_upstream")
        .map(|sk| (sk.id, (sk.content_hash, sk.status)))
        .collect();
    let mut added = Vec::new();
    let mut modified = Vec::new();
    let mut transitions = Vec::new();
    for (id, (hash, status)) in &current {
        match previous.get(id) {
            None => added.push(serde_json::json!({"skill_id": id, "status": status})),
            Some((old_hash, old_status)) => {
                if old_hash != hash {
                    modified.push(serde_json::json!({
                        "skill_id": id, "status": status,
                        "previous_status": old_status,
                    }));
                }
                if old_status != status {
                    transitions.push(serde_json::json!({
                        "skill_id": id, "from": old_status, "to": status,
                    }));
                }
            }
        }
    }
    let removed_list: Vec<serde_json::Value> = previous
        .keys()
        .filter(|id| !current.contains_key(*id))
        .map(|id| serde_json::json!({"skill_id": id, "previous_status": previous[id].1}))
        .collect();
    let changes = serde_json::json!({
        "repo": repo.slug,
        "previous_commit": previous_commit,
        "commit": commit,
        "synced_at": now_rfc3339(),
        "added": added,
        "removed": removed_list,
        "modified": modified,
        "transitions": transitions,
    });
    ctx.store
        .set_meta(&format!("changes:{}", repo.slug), &changes.to_string())?;
    let duration_secs = started.elapsed().as_secs();
    ctx.store.audit(
        "sync",
        &serde_json::json!({
            "repo": repo.slug, "commit": commit, "skills": seen_ids.len(),
            "approved": approved, "quarantined": quarantined, "cached": cached, "removed": removed,
            "workers": workers, "budget_exceeded": budget_exceeded, "timeouts": timeouts,
            "scanner_errors": scanner_errors, "worker_panics": worker_panics,
        }),
    )?;
    progress.repo_done(
        &commit,
        seen_ids.len(),
        approved,
        quarantined,
        results.len(),
        cached,
        duration_secs,
    );
    Ok(serde_json::json!({
        "repo": repo.slug, "commit": commit, "skills": seen_ids.len(),
        "approved": approved, "quarantined": quarantined,
        "scanned": results.len(), "skipped": cached, "cached": cached,
        "removed_upstream": removed,
        "workers": workers, "budget_exceeded": budget_exceeded, "timeouts": timeouts,
        "scanner_errors": scanner_errors, "worker_panics": worker_panics,
        "chronic_error_skips": chronic_error_skips,
        "chronic_error_skill_ids": chronic_error_skill_ids,
        "scan_timeout_secs": ctx.config.security.scan_timeout_secs,
        "duration_secs": duration_secs,
        "vuln_check": osv.check.label(),
        "osv_mode": osv.check.osv_mode(),
        "osv_source": osv.source,
        "osv_age_days": osv.age_days,
        "osv_refresh_error": osv_refresh_error,
        "osv_refresh": osv_refresh,
        "changes": changes,
    }))
}

fn main() {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("Error: {e}");
            if let Some(hint) = phantomskill_core::disk_space_hint(&e.to_string()) {
                eprintln!("Hint: {hint}.");
            }
            eprintln!("Next step: check the message above, then run `phantomskill doctor`.");
            std::process::exit(1);
        }
    }
}

fn run(cli: Cli) -> Result<i32> {
    let json = cli.json;
    match cli.command {
        Command::Init {
            profile,
            scanner_path,
            model_path,
            scanner_archive,
            scanner_sha256,
            model_archive,
            model_sha256,
            release_tag,
            manifest_url,
            offline,
            force,
            yes,
        } => {
            // Validasi kombinasi flag sebelum menyentuh apa pun.
            if scanner_sha256.is_some() && scanner_archive.is_none() {
                return Err("--scanner-sha256 only together with --scanner-archive".into());
            }
            if model_sha256.is_some() && model_archive.is_none() {
                return Err("--model-sha256 only together with --model-archive".into());
            }
            let scanner_manual = scanner_archive.is_some() || scanner_path.is_some();
            let model_manual = model_archive.is_some() || model_path.is_some();
            if offline && !(scanner_manual && model_manual) {
                return Err(
                    "--offline requires complete scanner AND model sources, example:                      phantomskill init --offline --scanner-archive <file>                      --scanner-sha256 <hex> --model-archive <file> --model-sha256 <hex>                      (or --scanner-path/--model-path). Without --offline, init downloads                      from the official release after confirmation."
                        .into(),
                );
            }
            if offline && (release_tag.is_some() || manifest_url.is_some()) {
                return Err(
                    "--offline cannot be combined with --release-tag/--manifest-url".into(),
                );
            }
            let needs_download = !offline && !(scanner_manual && model_manual);
            if !needs_download && (release_tag.is_some() || manifest_url.is_some()) {
                return Err(
                    "--release-tag/--manifest-url are only for download init; manual                      scanner+model sources are already complete"
                        .into(),
                );
            }
            if let Some(profile) = &profile {
                if profile != "developer" {
                    return Err(format!(
                        "starter profile \"{profile}\" does not exist yet; available: developer"
                    )
                    .into());
                }
            }
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            if !ctx.layout.config().exists() {
                std::fs::write(ctx.layout.config(), ctx.config.to_toml()?)?;
            }
            let mut scanner_registered = false;
            if let Some(archive) = &scanner_archive {
                let expected = scanner_sha256
                    .as_deref()
                    .ok_or("--scanner-archive requires a pinned --scanner-sha256")?;
                let dest = ctx.layout.scanner().join("skillspector");
                let files = phantomskill_core::dist::install_package(archive, expected, &dest)?;
                let exe = ["skillspector", "skillspector.exe"]
                    .iter()
                    .map(|n| dest.join(n))
                    .find(|p| p.is_file())
                    .unwrap_or_else(|| dest.join("skillspector"));
                if !exe.is_file() {
                    return Err(format!(
                        "scanner package contains no skillspector executable in {}",
                        dest.display()
                    )
                    .into());
                }
                ctx.store
                    .set_meta("scanner_path", &exe.canonicalize()?.to_string_lossy())?;
                ctx.store
                    .set_meta("scanner_sha256", &phantomskill_core::sha256_file(&exe)?)?;
                ctx.store
                    .set_meta("scanner_version", "skillspector-archive")?;
                ctx.store.audit(
                    "init_scanner_archive",
                    &serde_json::json!({
                    "archive": archive.to_string_lossy(), "sha256": expected, "files": files }),
                )?;
                scanner_registered = true;
            }
            if let Some(path) = scanner_path {
                if !path.is_file() {
                    return Err(format!("scanner bundle not found: {}", path.display()).into());
                }
                let hash = sha256_file(&path)?;
                ctx.store
                    .set_meta("scanner_path", &path.canonicalize()?.to_string_lossy())?;
                ctx.store.set_meta("scanner_sha256", &hash)?;
                // Versi dari nama file/metadata bila ada; jangan karang.
                ctx.store
                    .set_meta("scanner_version", "skillspector-registered")?;
                scanner_registered = true;
                ctx.store
                    .audit("init_scanner", &serde_json::json!({"sha256": hash}))?;
            }
            let mut model_registered = false;
            if let Some(archive) = &model_archive {
                let expected = model_sha256
                    .as_deref()
                    .ok_or("--model-archive requires a pinned --scanner-sha256")?;
                let staging = ctx.layout.staging().join("model-archive");
                let files = phantomskill_core::dist::install_package(archive, expected, &staging)?;
                let (bytes, hash) =
                    phantomskill_embed::register_model(&staging, &ctx.layout.models())?;
                ctx.store.set_meta("model_sha256", &hash)?;
                ctx.store
                    .set_meta("model_name", phantomskill_embed::MODEL_NAME)?;
                ctx.store.audit(
                    "init_model_archive",
                    &serde_json::json!({
                    "archive": archive.to_string_lossy(), "sha256": expected,
                    "files": files, "bytes": bytes, "model_sha256": hash }),
                )?;
                model_registered = true;
            }
            if let Some(path) = &model_path {
                if !path.is_dir() {
                    return Err(format!("model folder not found: {}", path.display()).into());
                }
                let (bytes, hash) = phantomskill_embed::register_model(path, &ctx.layout.models())?;
                ctx.store.set_meta("model_sha256", &hash)?;
                ctx.store
                    .set_meta("model_name", phantomskill_embed::MODEL_NAME)?;
                ctx.store.audit(
                    "init_model",
                    &serde_json::json!({
                    "model": phantomskill_embed::MODEL_NAME, "bytes": bytes, "sha256": hash }),
                )?;
                model_registered = true;
            }
            let mut download_report = None;
            if needs_download {
                let report = init_download::run_init_download(
                    &ctx,
                    &init_download::InitDownloadOpts {
                        release_tag,
                        manifest_url,
                        yes,
                        force,
                        scanner_manual,
                        model_manual,
                    },
                )?;
                if report.cancelled {
                    // Tolak konfirmasi: tidak ada unduhan/pemasangan, exit jelas.
                    if json {
                        print_json(&serde_json::json!({
                            "cancelled": true,
                            "download": report,
                        }));
                    }
                    return Ok(1);
                }
                scanner_registered = scanner_registered || report.scanner_installed;
                model_registered = model_registered || report.model_installed;
                download_report = Some(report);
            }
            let mut starter_added = Vec::new();
            if profile.is_some() {
                for (slug, url, pin) in STARTER_DEVELOPER {
                    ctx.store
                        .upsert_repo(slug, url, "main", Some(pin), "starter")?;
                    starter_added.push(*slug);
                }
            }
            ctx.store
                .audit("init", &serde_json::json!({"profile": profile}))?;
            let out = serde_json::json!({
                "data_dir": ctx.layout.root.to_string_lossy(),
                "config": ctx.layout.config().to_string_lossy(),
                "scanner_registered": scanner_registered,
                "scanner_present": ctx.scanner_executable().is_some(),
                "model_registered": model_registered,
                "model_present": phantomskill_embed::model_present(&ctx.layout.models()),
                "starter_repos": starter_added,
                "download": download_report,
                "baselines_curated": ctx.layout.curated_baselines().to_string_lossy(),
                "note": "Plain init downloads scanner+model+baselines from the official release after confirmation (or --yes) and verifies SHA-256 before extraction; --offline with --scanner-archive/--model-archive + SHA-256 remains available. Curated baselines are stored in baselines/curated; full per-skill installation follows via baseline sync. Without a scanner all skills are quarantined (fail-closed); without a model, routing is trigger+keyword only.",
            });
            if json {
                print_json(&out);
            } else {
                println!("PhantomSkill ready in {}", ctx.layout.root.display());
                println!(
                    "Scanner: {}",
                    if out["scanner_present"].as_bool().unwrap_or(false) {
                        "registered"
                    } else {
                        "NOT registered yet — all skills will be quarantined until the bundle is installed"
                    }
                );
                if !starter_added.is_empty() {
                    println!(
                        "Starter repos added: {} (run `phantomskill sync`)",
                        starter_added.join(", ")
                    );
                }
            }
            Ok(0)
        }
        Command::Repo { action } => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            match action {
                RepoAction::Add { url, r#ref, pin } => {
                    let slug = repo_slug(&url);
                    let repo =
                        ctx.store
                            .upsert_repo(&slug, &url, &r#ref, pin.as_deref(), "user")?;
                    ctx.store
                        .audit("repo_add", &serde_json::json!({"slug": slug, "url": url}))?;
                    if json {
                        print_json(&repo);
                    } else {
                        println!("Repo {} added: {}", repo.slug, repo.url);
                    }
                    Ok(0)
                }
                RepoAction::List => {
                    let repos = ctx.store.list_repos()?;
                    if json {
                        print_json(&repos);
                    } else {
                        for r in &repos {
                            println!(
                                "{}  {}  [{}] commit={}",
                                r.slug,
                                r.url,
                                r.sync_status,
                                r.last_commit.as_deref().unwrap_or("-")
                            );
                        }
                        if repos.is_empty() {
                            println!("No repos yet. Add one: phantomskill repo add <github-url>");
                        }
                    }
                    Ok(0)
                }
                RepoAction::Remove { slug } => {
                    let removed = ctx.store.remove_repo(&slug)?;
                    ctx.store
                        .audit("repo_remove", &serde_json::json!({"slug": slug}))?;
                    println!(
                        "{}",
                        if removed {
                            format!("Repo {slug} removed from the index.")
                        } else {
                            format!("Repo {slug} not found.")
                        }
                    );
                    Ok(if removed { 0 } else { 1 })
                }
            }
        }
        Command::Sync {
            repo_slug,
            strict: _,
            concurrency,
            progress,
            quiet,
        } => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            // Validasi concurrency sebelum fetch/pindai apa pun.
            effective_scan_workers(concurrency, ctx.config.security.scan_workers)?;
            let opts = SyncOptions {
                concurrency,
                progress,
                quiet,
                json,
            };
            let repos = match &repo_slug {
                Some(slug) => vec![ctx
                    .store
                    .get_repo(slug)?
                    .ok_or_else(|| format!("repo {slug} is not registered"))?],
                None => ctx.store.list_repos()?,
            };
            if repos.is_empty() {
                return Err("no repos yet; run init --profile developer or repo add".into());
            }
            let mut summaries = Vec::new();
            for repo in &repos {
                summaries.push(sync_repo(&ctx, repo, &opts)?);
            }
            let scanner_errors: u64 = summaries
                .iter()
                .map(|s| s["scanner_errors"].as_u64().unwrap_or(0))
                .sum();
            if scanner_errors > 0 {
                eprintln!(
                    "WARNING: {scanner_errors} skill(s) could not be scanned (scanner/path \
                     failure, e.g. a data directory behind a symlink the scanner cannot \
                     read). They are quarantined fail-closed; fix the path/scanner and \
                     re-run sync — do not override them."
                );
            }
            if json {
                print_json(&summaries);
            } else {
                for s in &summaries {
                    println!(
                        "{} @ {}: {} skills, {} approved, {} quarantined, {} scanned, {} skipped (cached), {}s, {} workers",
                        s["repo"].as_str().unwrap_or(""),
                        &s["commit"].as_str().unwrap_or("")
                            [..12.min(s["commit"].as_str().unwrap_or("").len())],
                        s["skills"],
                        s["approved"],
                        s["quarantined"],
                        s["scanned"],
                        s["skipped"],
                        s["duration_secs"],
                        s["workers"]
                    );
                    println!(
                        "  vuln_check: {}",
                        s["vuln_check"].as_str().unwrap_or("not_run")
                    );
                    if let Some(e) = s["osv_refresh_error"].as_str() {
                        println!("  OSV snapshot refresh failed: {e}");
                    }
                    for kind in ["added", "removed", "modified"] {
                        if let Some(items) = s["changes"][kind].as_array() {
                            for it in items {
                                println!(
                                    "  {kind}: {} ({})",
                                    it["skill_id"].as_str().unwrap_or(""),
                                    it["status"].as_str().unwrap_or("removed_upstream")
                                );
                            }
                        }
                    }
                    if let Some(items) = s["changes"]["transitions"].as_array() {
                        for it in items {
                            println!(
                                "  transition: {} {} -> {}",
                                it["skill_id"].as_str().unwrap_or(""),
                                it["from"].as_str().unwrap_or(""),
                                it["to"].as_str().unwrap_or("")
                            );
                        }
                    }
                }
            }
            // Kegagalan pemindai bukan sukses: exit 2 agar agen/skrip tahu.
            Ok(if scanner_errors > 0 { 2 } else { 0 })
        }
        Command::List { status, repo } => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            let mut skills = ctx.store.list_skills(status.as_deref(), repo.as_deref())?;
            for s in &mut skills {
                repair_description(&ctx, s);
            }
            if json {
                print_json(&skills);
            } else {
                for s in &skills {
                    println!(
                        "{}  [{}]{}{}  ~{} token  {}",
                        s.id,
                        s.status,
                        if s.overridden { " override" } else { "" },
                        if s.baselined { " baseline" } else { "" },
                        s.est_tokens,
                        s.description.chars().take(80).collect::<String>()
                    );
                }
                if skills.is_empty() {
                    println!("No skills.");
                }
            }
            Ok(0)
        }
        Command::Show { skill_id } => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            let mut skill = ctx
                .store
                .get_skill(&skill_id)?
                .ok_or_else(|| format!("skill {skill_id} not found"))?;
            repair_description(&ctx, &mut skill);
            let reasons = ctx.store.latest_scan_reasons(&skill_id)?;
            if json {
                print_json(&serde_json::json!({"skill": skill, "latest_scan": reasons}));
            } else {
                println!("{} [{}]", skill.id, skill.status);
                println!("{}", skill.description);
                println!(
                    "commit={} hash={} ~{} token script={} override={} baseline={}",
                    skill.commit,
                    &skill.content_hash[..12],
                    skill.est_tokens,
                    skill.has_scripts,
                    skill.overridden,
                    skill.baselined
                );
                if let Some((verdict, reasons_json)) = reasons {
                    println!("Latest scan: {verdict}");
                    if let Ok(list) = serde_json::from_str::<Vec<String>>(&reasons_json) {
                        for r in list {
                            println!("  - {r}");
                        }
                    }
                }
            }
            Ok(0)
        }
        Command::Inspect { skill_id } => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            inspect::run_inspect(&ctx, &skill_id, json)
        }
        Command::Scan { target } => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            let path = PathBuf::from(&target);
            let (skill_id, skill_dir) = if path.is_dir() {
                (
                    format!(
                        "local/{}",
                        path.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "skill".into())
                    ),
                    path,
                )
            } else if let Some(skill) = ctx.store.get_skill(&target)? {
                let repo = ctx
                    .store
                    .list_repos()?
                    .into_iter()
                    .find(|r| r.id == skill.repo_id)
                    .ok_or("skill repo not found")?;
                let dir = ctx
                    .layout
                    .repos()
                    .join(&repo.slug)
                    .join(&skill.commit)
                    .join(&skill.rel_path);
                (skill.id.clone(), dir)
            } else {
                return Err(
                    format!("target {target} is neither a folder nor an indexed skill").into(),
                );
            };
            if !skill_dir.join("SKILL.md").is_file() {
                return Err(format!("SKILL.md not found in {}", skill_dir.display()).into());
            }
            let content_hash = hash_dir(&skill_dir)?;
            let baseline = baseline_for(&ctx, &skill_id, &content_hash);
            let job = ScanJob {
                skill_id: skill_id.clone(),
                skill_dir,
                content_hash,
                baseline,
            };
            let result = run_scan_job(
                &ctx.config,
                ctx.scanner_executable(),
                ctx.layout.osv(),
                ctx.layout.reports(),
                &ctx.scanner_version(),
                job,
            );
            ctx.store.insert_scan(&result.record)?;
            ctx.store.audit(
                "scan",
                &serde_json::json!({"skill_id": skill_id, "verdict": result.record.verdict}),
            )?;
            if json {
                print_json(&serde_json::json!({
                    "skill_id": skill_id, "verdict": result.record.verdict,
                    "reasons": result.verdict.reasons, "risk_score": result.record.risk_score,
                    "osv_mode": result.record.osv_mode, "duration_ms": result.record.duration_ms,
                    "vuln_check": result.vuln_check,
                    "fully_verified": result.fully_verified,
                }));
            } else {
                println!("{}: {}", skill_id, result.record.verdict.to_uppercase());
                for r in &result.verdict.reasons {
                    println!("  - {r}");
                }
                println!("  vuln_check: {}", result.vuln_check);
                if !result.fully_verified {
                    println!(
                        "  (not fully verified: vulnerability check did not run on fresh data)"
                    );
                }
            }
            Ok(if result.verdict.kind == VerdictKind::Pass {
                0
            } else {
                2
            })
        }
        Command::GateCheckReport { report } => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            let text = std::fs::read_to_string(&report)?;
            // Terima laporan mentah SkillSpector atau pembungkus hasil spike {"report": {...}}.
            let value: serde_json::Value = serde_json::from_str(&text)?;
            let inner = value.get("report").cloned().unwrap_or(value);
            let verdict = evaluate_gate(Some(&inner), &[], &ctx.config.security, false);
            if json {
                print_json(
                    &serde_json::json!({"verdict": format!("{:?}", verdict.kind).to_lowercase(),
                                               "reasons": verdict.reasons, "gate_version": verdict.gate_version}),
                );
            } else {
                println!("{:?}", verdict.kind);
                for r in &verdict.reasons {
                    println!("  - {r}");
                }
            }
            Ok(if verdict.kind == VerdictKind::Pass {
                0
            } else {
                2
            })
        }
        Command::Quarantine { action } => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            match action {
                QuarantineAction::List { export } => {
                    let summaries = quarantine_report::quarantine_summaries(&ctx)?;
                    if let Some(path) = &export {
                        quarantine_report::export_json(
                            path,
                            &serde_json::Value::Array(summaries.clone()),
                        )?;
                    }
                    if json {
                        print_json(&summaries);
                    } else {
                        quarantine_report::print_list_text(&summaries);
                        if let Some(path) = &export {
                            println!(
                                "Exported {} skill(s) to {}",
                                summaries.len(),
                                path.display()
                            );
                        }
                    }
                    Ok(0)
                }
                QuarantineAction::Report { export } => {
                    let summaries = quarantine_report::quarantine_summaries(&ctx)?;
                    let report = quarantine_report::grouped_report(&summaries);
                    if let Some(path) = &export {
                        quarantine_report::export_json(path, &report)?;
                    }
                    if json {
                        print_json(&report);
                    } else {
                        quarantine_report::print_report_text(&report);
                        if let Some(path) = &export {
                            println!("Exported report to {}", path.display());
                        }
                    }
                    Ok(0)
                }
                QuarantineAction::Show { skill_id } => {
                    let skill = ctx
                        .store
                        .get_skill(&skill_id)?
                        .ok_or_else(|| format!("skill {skill_id} not found"))?;
                    let reasons = ctx.store.latest_scan_reasons(&skill_id)?;
                    if json {
                        print_json(&serde_json::json!({"skill": skill, "latest_scan": reasons}));
                    } else {
                        println!("{} [{}]", skill.id, skill.status);
                        if let Some((verdict, reasons_json)) = reasons {
                            println!("Scan verdict: {verdict}");
                            if let Ok(list) = serde_json::from_str::<Vec<String>>(&reasons_json) {
                                for r in list {
                                    println!("  - {r}");
                                }
                            }
                        }
                        println!(
                            "Override (humans only): phantomskill override {} --reason \"...\"",
                            skill.id
                        );
                    }
                    Ok(0)
                }
            }
        }
        Command::Override {
            skill_id,
            reason,
            yes,
            action,
        } => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            if let Some(OverrideAction::Revoke { skill_id }) = action {
                let done = ctx.store.revoke_override(&skill_id)?;
                println!(
                    "{}",
                    if done {
                        format!("Override {skill_id} revoked.")
                    } else {
                        format!("No active override for {skill_id}.")
                    }
                );
                return Ok(if done { 0 } else { 1 });
            }
            let skill_id =
                skill_id.ok_or("skill_id is required (or use override revoke <skill-id>)")?;
            let reason = reason.ok_or("--reason is required for override")?;
            let skill = ctx
                .store
                .get_skill(&skill_id)?
                .ok_or_else(|| format!("skill {skill_id} not found"))?;
            if skill.status != "quarantined" {
                return Err(format!(
                    "skill {skill_id} has status {}, not quarantined",
                    skill.status
                )
                .into());
            }
            if let Some((_, reasons_json)) = ctx.store.latest_scan_reasons(&skill_id)? {
                if let Ok(list) = serde_json::from_str::<Vec<String>>(&reasons_json) {
                    println!("Quarantine findings for {skill_id}:");
                    for r in list {
                        println!("  - {r}");
                    }
                }
            }
            if !yes {
                print!("Type the exact skill id to confirm the override: ");
                std::io::stdout().flush()?;
                let mut input = String::new();
                std::io::stdin().read_line(&mut input)?;
                if input.trim() != skill_id {
                    return Err("confirmation did not match; override cancelled".into());
                }
            }
            ctx.store
                .add_override(&skill_id, &skill.content_hash, &reason)?;
            println!(
                "Override recorded for {skill_id} (bound to hash {}; any change voids it).",
                &skill.content_hash[..12]
            );
            Ok(0)
        }
        Command::Baseline { action } => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            match action {
                BaselineAction::Add {
                    skill_id,
                    file,
                    reason,
                } => {
                    let skill = ctx
                        .store
                        .get_skill(&skill_id)?
                        .ok_or_else(|| format!("skill {skill_id} not found"))?;
                    let content = std::fs::read_to_string(&file)?;
                    validate_baseline(&content, &ctx.config.security)?;
                    let dir = ctx.layout.baselines().join(skill_id.replace('/', "__"));
                    std::fs::create_dir_all(&dir)?;
                    std::fs::write(dir.join("baseline.yaml"), &content)?;
                    let meta = serde_json::json!({
                        "skill_id": skill_id, "content_hash": skill.content_hash,
                        "commit": skill.commit, "reason": reason,
                        "reviewed_at": now_rfc3339(), "baseline_hash": baseline_hash(&content),
                        "origin": "user",
                    });
                    std::fs::write(dir.join("meta.json"), meta.to_string())?;
                    ctx.store.audit("baseline_add", &meta)?;
                    println!(
                        "Curated baseline installed for {skill_id} (hash {}). Re-scan to apply it.",
                        &skill.content_hash[..12]
                    );
                    Ok(0)
                }
                BaselineAction::List => {
                    let mut items = Vec::new();
                    if let Ok(entries) = std::fs::read_dir(ctx.layout.baselines()) {
                        for e in entries.flatten() {
                            if let Ok(t) = std::fs::read_to_string(e.path().join("meta.json")) {
                                if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&t) {
                                    if v.get("origin").is_none() {
                                        v["origin"] = serde_json::json!("user");
                                    }
                                    items.push(v);
                                }
                            }
                        }
                    }
                    items.sort_by(|a, b| {
                        a["skill_id"]
                            .as_str()
                            .unwrap_or("")
                            .cmp(b["skill_id"].as_str().unwrap_or(""))
                    });
                    if json {
                        print_json(&items);
                    } else {
                        for i in &items {
                            println!(
                                "{} origin={} commit={} reviewed={} reason={}",
                                i["skill_id"].as_str().unwrap_or(""),
                                i["origin"].as_str().unwrap_or("user"),
                                i["commit"].as_str().unwrap_or(""),
                                i["reviewed_at"].as_str().unwrap_or(""),
                                i["reason"].as_str().unwrap_or("")
                            );
                        }
                        if items.is_empty() {
                            println!("No curated baselines yet.");
                        }
                    }
                    Ok(0)
                }
                BaselineAction::Sync {
                    release_tag,
                    from_dir,
                    force_curated,
                    rescan,
                } => baseline_sync::run_baseline_sync(
                    &ctx,
                    &baseline_sync::BaselineSyncOpts {
                        release_tag,
                        from_dir,
                        force_curated,
                        rescan,
                    },
                    json,
                ),
            }
        }
        Command::Config { action } => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            match action {
                ConfigAction::Show => {
                    if json {
                        print_json(&ctx.config);
                    } else {
                        print!("{}", ctx.config.to_toml()?);
                    }
                    Ok(0)
                }
                ConfigAction::Path => {
                    println!("{}", ctx.layout.config().display());
                    Ok(0)
                }
            }
        }
        Command::Starter { profile } => {
            if profile != "developer" {
                return Err(format!(
                    "starter profile \"{profile}\" does not exist yet; available: developer"
                )
                .into());
            }
            if json {
                print_json(
                    &STARTER_DEVELOPER
                        .iter()
                        .map(|(slug, url, pin)| serde_json::json!({"slug": slug, "url": url, "pin": pin}))
                        .collect::<Vec<_>>(),
                );
            } else {
                println!("Developer starter (curated repo addresses; skills are not bundled):");
                for (slug, url, pin) in STARTER_DEVELOPER {
                    println!("  {slug}  {url} @ {pin}");
                }
            }
            Ok(0)
        }
        Command::Doctor => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            let exe = ctx.scanner_executable();
            let exe_present = exe.as_ref().map(|p| p.is_file()).unwrap_or(false);
            let hash_ok = match (&exe, ctx.store.get_meta("scanner_sha256")?) {
                (Some(p), Some(expected)) if p.is_file() => {
                    sha256_file(p).map(|h| h == expected).unwrap_or(false)
                }
                _ => false,
            };
            let (approved, quarantined, pending) = ctx.store.counts()?;
            let scanner_error_skills = ctx.store.scanner_error_skill_count()?;
            let warnings = ctx.config.security_warnings();
            let osv = ctx.osv_state();
            let osv_mode = osv.check.osv_mode();
            let age_of = |path: &std::path::Path| -> Option<i64> {
                let md = std::fs::metadata(path).ok()?;
                let t = md.modified().ok()?;
                let epoch = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
                Some(((phantomskill_core::osv::now_epoch() - epoch).max(0)) / 86400)
            };
            let scanner_age = exe.as_ref().and_then(|p| age_of(p));
            let model_age = age_of(&ctx.layout.models());
            let out = serde_json::json!({
                "data_dir": ctx.layout.root.to_string_lossy(),
                "gate_version": GATE_VERSION,
                "scanner_present": exe_present,
                "scanner_path": exe.map(|p| p.to_string_lossy().to_string()),
                "scanner_hash_ok": hash_ok,
                "scanner_version": ctx.scanner_version(),
                "osv_mode": osv_mode,
                "vuln_check": osv.check.label(),
                "osv_source": osv.source,
                "osv_ecosystems": osv.ecosystems,
                "osv_age_days": osv.age_days,
                "osv_max_age_days": ctx.config.security.osv_max_age_days,
                "require_fully_verified": ctx.config.security.require_fully_verified,
                "scanner_age_days": scanner_age,
                "model_age_days": model_age,
                "skills_approved": approved, "skills_quarantined": quarantined,
                "skills_pending": pending,
                "scanner_error_skills": scanner_error_skills,
                "config_warnings": warnings,
                "embedding": if phantomskill_embed::model_present(&ctx.layout.models()) {
                    "available" } else { "unavailable (model not installed yet; init --model-path)" },
                "model": phantomskill_embed::MODEL_NAME,
                "model_sha256": phantomskill_embed::model_hash(&ctx.layout.models()),
                "embeddings_indexed": ctx.store.embedding_count()?,
                "mcp": "stdio (phantomskill mcp serve)",
            });
            if json {
                print_json(&out);
            } else {
                println!("Data: {}", out["data_dir"].as_str().unwrap_or(""));
                println!("Gate: {GATE_VERSION}");
                println!(
                    "Scanner: {} (hash {})",
                    if exe_present {
                        "present"
                    } else {
                        "MISSING — fail-closed"
                    },
                    if hash_ok { "matches" } else { "not verified" }
                );
                println!(
                    "Scanner source: {} (version {}, age {})",
                    out["scanner_path"].as_str().unwrap_or("-"),
                    ctx.scanner_version(),
                    scanner_age
                        .map(|d| format!("{d} days"))
                        .unwrap_or_else(|| "unknown".into())
                );
                println!(
                    "Model source: {} in {} (age {})",
                    phantomskill_embed::MODEL_NAME,
                    ctx.layout.models().display(),
                    model_age
                        .map(|d| format!("{d} days"))
                        .unwrap_or_else(|| "unknown".into())
                );
                println!(
                    "Vulnerability data: vuln_check={} (osv_mode={}, source={}, ecosystems={}, age={})",
                    osv.check.label(),
                    osv_mode,
                    osv.source,
                    if osv.ecosystems.is_empty() { "-".to_string() } else { osv.ecosystems.join(",") },
                    osv.age_days.map(|d| format!("{d} days")).unwrap_or_else(|| "n/a".into())
                );
                println!(
                    "Skills: {approved} approved, {quarantined} quarantined, {pending} pending"
                );
                for w in &warnings {
                    println!("Config warning: {w}");
                }
                if ctx.config.security.require_fully_verified && !osv.check.fully_verified() {
                    println!(
                        "WARNING: security.require_fully_verified=true but vuln_check={}; \
                         approved skills scanned without online/fresh-snapshot vuln data \
                         will not route or load until re-scanned with fresh OSV data.",
                        osv.check.label()
                    );
                }
                if scanner_error_skills > 0 {
                    println!(
                        "WARNING: {scanner_error_skills} skill(s) quarantined because the \
                         scanner produced no report (scanner/path failure, e.g. a data \
                         directory behind a symlink). Fix the path/scanner and re-run \
                         `phantomskill sync`; do not override them."
                    );
                }
            }
            Ok(if exe_present && scanner_error_skills == 0 {
                0
            } else {
                2
            })
        }
        Command::Report => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            if !ctx.config.logging.local_analytics {
                return Err(
                    "gate report is opt-in: set logging.local_analytics = true in config.toml                      (local only, never transmitted)"
                        .into(),
                );
            }
            let (approved, quarantined, pending) = ctx.store.counts()?;
            let (total_scans, error_scans, latest_error, base_approved, base_quarantined) =
                ctx.store.gate_report_aggregates()?;
            let summaries = quarantine_report::quarantine_summaries(&ctx)?;
            let grouped = quarantine_report::grouped_report(&summaries);
            let top_rules: Vec<serde_json::Value> = grouped["rules"]
                .as_array()
                .map(|rules| rules.iter().take(10).cloned().collect())
                .unwrap_or_default();
            let rate = |n: i64, d: i64| {
                if d > 0 {
                    serde_json::json!((n as f64) / (d as f64))
                } else {
                    serde_json::Value::Null
                }
            };
            let out = serde_json::json!({
                "schema": "gate-report/1",
                "generated_at": now_rfc3339(),
                "local_only": true,
                "transmitted": false,
                "skills": {"approved": approved, "quarantined": quarantined, "pending": pending},
                "top_reject_rules": top_rules,
                "baselines": {
                    "approved_with_baseline": base_approved,
                    "quarantined_with_baseline": base_quarantined,
                    // Mengukur verdict yang berubah karena baseline
                    // butuh sync pembanding tanpa baseline (P1-A: 10/15);
                    // laporan ini tidak mengarangnya dari satu DB.
                    "verdicts_changed_by_baseline": "not_measured",
                },
                "scan_errors": {
                    "total_scans": total_scans,
                    "error_scans": error_scans,
                    "error_rate": rate(error_scans, total_scans),
                    "skills_latest_scan_error": latest_error,
                },
                "vuln_check": ctx.osv_state().check.label(),
            });
            if json {
                print_json(&out);
            } else {
                println!(
                    "Gate report (local only): {approved} approved / {quarantined} quarantined / {pending} pending"
                );
                println!(
                    "Scan errors: {error_scans}/{total_scans} scans, {latest_error} skill(s) latest-scan error"
                );
                println!(
                    "Baselines: {base_approved} approved with baseline, {base_quarantined} quarantined with baseline; verdicts changed by baseline: not_measured"
                );
                for r in out["top_reject_rules"].as_array().unwrap() {
                    println!(
                        "  {} x{} ({} skill(s))",
                        r["rule"].as_str().unwrap_or_default(),
                        r["count"],
                        r["skills"].as_array().map(|a| a.len()).unwrap_or(0)
                    );
                }
            }
            Ok(0)
        }
        Command::Changes { repo_slug } => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            let repos = match &repo_slug {
                Some(slug) => vec![ctx
                    .store
                    .get_repo(slug)?
                    .ok_or_else(|| format!("repo {slug} is not registered"))?],
                None => ctx.store.list_repos()?,
            };
            let mut reports = Vec::new();
            for repo in &repos {
                match ctx.store.get_meta(&format!("changes:{}", repo.slug))? {
                    Some(text) => {
                        let v: serde_json::Value = serde_json::from_str(&text)
                            .unwrap_or_else(|_| serde_json::json!({"repo": repo.slug}));
                        reports.push(v);
                    }
                    None => reports.push(serde_json::json!({
                        "repo": repo.slug, "commit": repo.last_commit,
                        "added": [], "removed": [], "modified": [], "transitions": [],
                        "note": "no sync change report recorded yet; run phantomskill sync",
                    })),
                }
            }
            if json {
                print_json(&reports);
            } else {
                for r in &reports {
                    println!(
                        "{} @ {} (previous {})",
                        r["repo"].as_str().unwrap_or(""),
                        r["commit"].as_str().unwrap_or("-"),
                        r["previous_commit"].as_str().unwrap_or("-")
                    );
                    if let Some(note) = r["note"].as_str() {
                        println!("  {note}");
                    }
                    for kind in ["added", "removed", "modified"] {
                        if let Some(items) = r[kind].as_array() {
                            for it in items {
                                println!(
                                    "  {kind}: {} ({})",
                                    it["skill_id"].as_str().unwrap_or(""),
                                    it["status"].as_str().unwrap_or("removed_upstream")
                                );
                            }
                        }
                    }
                    if let Some(items) = r["transitions"].as_array() {
                        for it in items {
                            println!(
                                "  transition: {} {} -> {}",
                                it["skill_id"].as_str().unwrap_or(""),
                                it["from"].as_str().unwrap_or(""),
                                it["to"].as_str().unwrap_or("")
                            );
                        }
                    }
                }
            }
            Ok(0)
        }
        Command::Route {
            task,
            project,
            hint,
            max_skills,
            token_budget,
        } => {
            let svc = PhantomService::open(cli.data_dir.as_deref())?;
            let out = svc.route(
                &task,
                project.as_deref().map(|p| p.to_string_lossy()).as_deref(),
                hint.as_deref(),
                max_skills,
                token_budget,
            )?;
            if json {
                print_json(&route_json(&out));
            } else {
                println!(
                    "Status: {} (embedding: {}, budget {} tokens)",
                    out.status, out.embedding, out.token_budget
                );
                if let Some(rid) = &out.route_id {
                    println!("route_id: {rid}");
                }
                for s in &out.skills {
                    println!(
                        "  {}  score {:.2} [{}] ~{} tokens — {}",
                        s.id, s.score, s.confidence, s.est_tokens, s.reason
                    );
                }
                if out.skills.is_empty() && !out.top_candidates.is_empty() {
                    println!("  closest candidates (not selected):");
                    for s in &out.top_candidates {
                        println!(
                            "    {}  score {:.2} [{}] — {}",
                            s.id, s.score, s.confidence, s.reason
                        );
                    }
                }
                for w in &out.withheld {
                    println!(
                        "  withheld: {} ({})",
                        w["id"].as_str().unwrap_or(""),
                        w["withheld"].as_str().unwrap_or("")
                    );
                }
                println!("{}", out.reason);
            }
            Ok(0)
        }
        Command::Search { query, limit } => {
            let svc = PhantomService::open(cli.data_dir.as_deref())?;
            let skills = svc.search(&query, limit)?;
            if json {
                print_json(&serde_json::json!({"query": query,
                    "skills": skills.iter().map(skill_json).collect::<Vec<_>>()}));
            } else {
                for s in &skills {
                    println!(
                        "{}  score {:.2} ~{} tokens — {}",
                        s.id, s.score, s.est_tokens, s.reason
                    );
                }
                if skills.is_empty() {
                    println!("No matching approved skills.");
                }
            }
            Ok(0)
        }
        Command::Index { embed } => {
            let svc = PhantomService::open(cli.data_dir.as_deref())?;
            if embed {
                // Paksa embed ulang: hapus penanda hash agar semua dianggap basi.
                let store = svc.store.lock().unwrap();
                for s in store.list_skills(Some("approved"), None)? {
                    store.set_meta(&format!("embedding_hash:{}", s.id), "")?;
                }
            }
            let out = svc.build_index()?;
            if json {
                print_json(&out);
            } else {
                println!(
                    "Index: {} approved skills, {} indexed, {} new embeddings (embedding: {})",
                    out["approved_skills"],
                    out["indexed"],
                    out["embedded_new"],
                    out["embedding"].as_str().unwrap_or("unavailable")
                );
            }
            Ok(0)
        }
        Command::Profile { action } => {
            let svc = PhantomService::open(cli.data_dir.as_deref())?;
            match action {
                ProfileAction::Show { project } => {
                    let path = project.unwrap_or_else(|| PathBuf::from("."));
                    let profile = phantomskill_route::detect_profile(&path);
                    if json {
                        print_json(&profile);
                    } else {
                        println!(
                            "Profile {}: type={} language={} framework={} markers={}",
                            path.display(),
                            profile.kind,
                            profile.languages.join(","),
                            profile.frameworks.join(","),
                            profile.markers.join(",")
                        );
                    }
                    Ok(0)
                }
                ProfileAction::Clear { project } => {
                    let path = project.unwrap_or_else(|| PathBuf::from("."));
                    let hash = phantomskill_core::sha256_hex(path.to_string_lossy().as_bytes());
                    let done = svc.store.lock().unwrap().clear_profile(&hash)?;
                    println!(
                        "{}",
                        if done {
                            "Project profile deleted."
                        } else {
                            "No saved profile for that path."
                        }
                    );
                    Ok(0)
                }
            }
        }
        Command::Learning { action } => {
            let svc = PhantomService::open(cli.data_dir.as_deref())?;
            let store = svc.store.lock().unwrap();
            match action {
                LearningAction::Show => {
                    let events = store.learning_events()?;
                    let counts = store.learning_event_counts()?;
                    let route_events = store.route_event_count()?;
                    let on = store.get_meta("learning_enabled")?.as_deref() != Some("off");
                    if json {
                        print_json(&serde_json::json!({"enabled": on, "counts": counts,
                            "route_events": route_events,
                            "events": events.iter().map(|(e, s, ts)| serde_json::json!(
                                {"event": e, "skill_id": s, "epoch": ts})).collect::<Vec<_>>() }));
                    } else {
                        println!(
                            "Local learning: {} ({} events, {} route_events)",
                            if on { "on" } else { "off" },
                            events.len(),
                            route_events
                        );
                        for (kind, n) in &counts {
                            println!("  {kind}: {n}");
                        }
                        for (e, s, _) in &events {
                            println!("  {e} {s}");
                        }
                    }
                    Ok(0)
                }
                LearningAction::Clear => {
                    let n = store.clear_learning()?;
                    println!("{n} learning events and route_events deleted.");
                    Ok(0)
                }
                LearningAction::Off => {
                    store.set_meta("learning_enabled", "off")?;
                    store.clear_learning()?;
                    println!("Local learning turned off; history and route_events deleted.");
                    Ok(0)
                }
                LearningAction::On => {
                    store.set_meta("learning_enabled", "on")?;
                    println!("Local learning turned on.");
                    Ok(0)
                }
            }
        }
        Command::Update {
            check,
            manifest_url,
        } => {
            let ctx = Ctx::open(cli.data_dir.as_deref(), json)?;
            update_check::run_update_check(&ctx, check, manifest_url.as_deref(), json)
        }
        Command::Mcp { action } => match action {
            McpAction::Serve => {
                let svc = std::sync::Arc::new(PhantomService::open(cli.data_dir.as_deref())?);
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()?;
                runtime
                    .block_on(phantomskill_mcp::serve_stdio(svc))
                    .map_err(|e| -> phantomskill_core::BoxError { e.to_string().into() })?;
                Ok(0)
            }
        },
    }
}

#[cfg(test)]
mod pool_tests {
    use super::run_pool;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn pool_results_deterministic_across_concurrency() {
        // Job selesai tidak berurutan (job awal paling lambat), hasil
        // tetap terurut indeks pada concurrency berapa pun.
        for workers in [1usize, 2, 8] {
            let (results, panicked) = run_pool(
                (0..12).collect::<Vec<_>>(),
                workers,
                |i| {
                    std::thread::sleep(std::time::Duration::from_millis((12 - i) as u64 * 2));
                    i * 10
                },
                |_| {},
            );
            assert_eq!(results, (0..12).map(|i| i * 10).collect::<Vec<_>>());
            assert!(panicked.is_empty());
        }
    }

    #[test]
    fn pool_panic_job_reported_others_finish() {
        let done = AtomicUsize::new(0);
        let (results, panicked) = run_pool(
            (0..6).collect::<Vec<_>>(),
            2,
            |i| {
                if i == 3 {
                    panic!("fixture panik");
                }
                i
            },
            |_| {
                done.fetch_add(1, Ordering::SeqCst);
            },
        );
        assert_eq!(results, vec![0, 1, 2, 4, 5]);
        assert_eq!(panicked, vec![3]);
        // on_done dipanggil untuk semua job, termasuk yang panik.
        assert_eq!(done.load(Ordering::SeqCst), 6);
    }

    #[test]
    fn pool_actually_parallel_and_bounded() {
        for (workers, expect_max) in [(1usize, 1usize), (4, 4)] {
            let current = AtomicUsize::new(0);
            let max_seen = AtomicUsize::new(0);
            let (results, _) = run_pool(
                (0..8).collect::<Vec<_>>(),
                workers,
                |i| {
                    let now = current.fetch_add(1, Ordering::SeqCst) + 1;
                    max_seen.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(60));
                    current.fetch_sub(1, Ordering::SeqCst);
                    i
                },
                |_| {},
            );
            assert_eq!(results.len(), 8);
            assert_eq!(max_seen.load(Ordering::SeqCst), expect_max);
        }
    }

    #[test]
    fn pool_empty_jobs() {
        let (results, panicked) = run_pool(Vec::<usize>::new(), 4, |i| i, |_| {});
        assert!(results.is_empty() && panicked.is_empty());
    }
}
