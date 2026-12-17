//! SQLite store: skema, migrasi, CRUD repos/skills/scan/override/audit.
use phantomskill_core::{now_rfc3339, rfc3339_from_epoch, Result, SCHEMA_VERSION};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Risiko pindai terakhir per skill: (risk_score, severity).
pub type ScanRiskMap = std::collections::BTreeMap<String, (Option<i64>, Option<String>)>;

pub struct Store {
    conn: Connection,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Repo {
    pub id: i64,
    pub slug: String,
    pub url: String,
    pub ref_name: String,
    pub pin: Option<String>,
    pub source: String,
    pub last_sync_at: Option<String>,
    pub last_commit: Option<String>,
    pub sync_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    pub id: String,
    pub repo_id: i64,
    pub name: String,
    pub description: String,
    pub rel_path: String,
    pub content_hash: String,
    pub commit: String,
    pub est_tokens: i64,
    pub has_scripts: bool,
    pub metadata_incomplete: bool,
    pub status: String,
    pub updated_at: String,
    pub overridden: bool,
    pub baselined: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanRecord {
    pub skill_id: String,
    pub content_hash: String,
    pub scanner_version: String,
    pub gate_version: String,
    pub risk_score: Option<i64>,
    pub severity: Option<String>,
    pub recommendation: Option<String>,
    pub max_issue_severity: Option<String>,
    pub analysis_completeness: Option<String>,
    pub osv_mode: String,
    pub baseline_id: Option<String>,
    pub baseline_hash: Option<String>,
    pub phantom_findings_json: String,
    pub findings_json: String,
    pub report_path: Option<String>,
    pub duration_ms: Option<i64>,
    /// Waktu pindai RFC3339; kosong = diisi saat insert_scan.
    #[serde(default)]
    pub scanned_at: String,
    pub verdict: String,
    pub verdict_reasons_json: String,
}

/// Override manusia belum dicabut (detail untuk inspect PR3).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverrideRecord {
    pub skill_id: String,
    pub content_hash: String,
    pub reason: String,
    pub created_at: String,
}

/// Satu peristiwa route untuk atribusi route->load (spec §4.2/§6.2).
/// Tanpa teks tugas mentah: hanya hash token tugas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteEvent {
    pub route_id: String,
    pub created_at: String,
    /// selected | suggestions | no_match
    pub status: String,
    /// (skill_id, score) yang dikembalikan route.
    pub skills: Vec<(String, f64)>,
    pub task_token_hashes: Vec<String>,
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS repos (
  id INTEGER PRIMARY KEY, slug TEXT UNIQUE NOT NULL, url TEXT NOT NULL,
  ref TEXT NOT NULL DEFAULT 'main', pin TEXT, source TEXT NOT NULL,
  license_note TEXT, last_sync_at TEXT, last_commit TEXT,
  sync_status TEXT NOT NULL DEFAULT 'never'
);
CREATE TABLE IF NOT EXISTS skills (
  id TEXT PRIMARY KEY, repo_id INTEGER NOT NULL REFERENCES repos(id),
  name TEXT NOT NULL, description TEXT, rel_path TEXT NOT NULL,
  content_hash TEXT NOT NULL, commit_hash TEXT NOT NULL, est_tokens INTEGER NOT NULL,
  has_scripts INTEGER NOT NULL DEFAULT 0, metadata_incomplete INTEGER NOT NULL DEFAULT 0,
  frontmatter_json TEXT, status TEXT NOT NULL, updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_skills_status ON skills(status);
CREATE INDEX IF NOT EXISTS idx_skills_repo ON skills(repo_id);
CREATE TABLE IF NOT EXISTS skill_tags (skill_id TEXT, tag TEXT, PRIMARY KEY (skill_id, tag));
CREATE TABLE IF NOT EXISTS skill_triggers (skill_id TEXT, trigger_text TEXT, weight REAL, PRIMARY KEY (skill_id, trigger_text));
CREATE TABLE IF NOT EXISTS skill_capabilities (skill_id TEXT, capability TEXT, PRIMARY KEY (skill_id, capability));
CREATE TABLE IF NOT EXISTS skill_embeddings (
  skill_id TEXT PRIMARY KEY REFERENCES skills(id),
  model TEXT NOT NULL, dim INTEGER NOT NULL, vector BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS scan_reports (
  id INTEGER PRIMARY KEY, skill_id TEXT NOT NULL, content_hash TEXT NOT NULL,
  scanner_version TEXT NOT NULL, gate_version TEXT NOT NULL,
  risk_score INTEGER, severity TEXT, recommendation TEXT, max_issue_severity TEXT,
  analysis_completeness TEXT, osv_mode TEXT NOT NULL,
  baseline_id TEXT, baseline_hash TEXT,
  phantom_findings_json TEXT NOT NULL DEFAULT '[]', findings_json TEXT NOT NULL,
  report_path TEXT, duration_ms INTEGER, scanned_at TEXT NOT NULL,
  verdict TEXT NOT NULL, verdict_reasons_json TEXT NOT NULL DEFAULT '[]'
);
CREATE INDEX IF NOT EXISTS idx_scan_skill ON scan_reports(skill_id, scanned_at);
CREATE TABLE IF NOT EXISTS overrides (
  id INTEGER PRIMARY KEY, skill_id TEXT NOT NULL, content_hash TEXT NOT NULL,
  reason TEXT NOT NULL, created_at TEXT NOT NULL, revoked_at TEXT
);
CREATE TABLE IF NOT EXISTS project_profiles (
  path_hash TEXT PRIMARY KEY, path TEXT NOT NULL, profile_json TEXT NOT NULL,
  detected_at TEXT NOT NULL, manual INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS learning_events (
  id INTEGER PRIMARY KEY, event TEXT NOT NULL, skill_id TEXT, project_kind TEXT,
  task_keywords TEXT, created_at TEXT NOT NULL, route_id TEXT
);
CREATE TABLE IF NOT EXISTS skill_negative_triggers (
  skill_id TEXT NOT NULL,
  trigger_text TEXT NOT NULL,
  source TEXT NOT NULL DEFAULT 'frontmatter',
  PRIMARY KEY (skill_id, trigger_text, source)
);
CREATE INDEX IF NOT EXISTS idx_neg_skill ON skill_negative_triggers(skill_id);
CREATE TABLE IF NOT EXISTS route_events (
  route_id TEXT PRIMARY KEY,
  created_at TEXT NOT NULL,
  status TEXT NOT NULL,
  skill_ids_json TEXT NOT NULL,
  task_token_hashes_json TEXT NOT NULL DEFAULT '[]'
);
CREATE INDEX IF NOT EXISTS idx_route_events_created ON route_events(created_at);
CREATE TABLE IF NOT EXISTS audit_log (
  id INTEGER PRIMARY KEY, action TEXT NOT NULL, detail_json TEXT NOT NULL, created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT);
"#;

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let existed = path.exists()
            && std::fs::metadata(path)
                .map(|m| m.len() > 0)
                .unwrap_or(false);
        let conn = Connection::open(path)?;
        let store = Store { conn };
        store.migrate(path, existed)?;
        store.conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;",
        )?;
        Ok(store)
    }
    fn migrate(&self, path: &Path, existed: bool) -> Result<()> {
        let has_tables: bool = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n > 0)
            .unwrap_or(false);
        let current: Option<i64> = if has_tables {
            self.conn
                .query_row(
                    "SELECT value FROM meta WHERE key='schema_version'",
                    [],
                    |r| r.get::<_, Option<String>>(0),
                )
                .optional()
                .ok()
                .flatten()
                .flatten()
                .and_then(|v| v.parse::<i64>().ok())
        } else {
            None
        };
        // Migrasi aditif v1->v2 (spec §6.2): DB lama berversi lebih rendah
        // (atau tanpa versi tercatat tapi berisi tabel) di-backup dulu ke
        // phantomskill.db.bak-<versi lama> sebelum DDL pertama. DB berversi
        // lebih baru tidak di-backup/diturunkan versinya di sini.
        let needs_migration = has_tables && current.map(|v| v < SCHEMA_VERSION).unwrap_or(true);
        if existed && needs_migration {
            let old = current.unwrap_or(0);
            // Checkpoint WAL agar salinan file konsisten.
            let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
            let mut bak = path.as_os_str().to_os_string();
            bak.push(format!(".bak-{old}"));
            std::fs::copy(path, std::path::PathBuf::from(bak))?;
        }
        self.conn.execute_batch(SCHEMA)?;
        // Kolom aditif learning_events.route_id untuk DB v1 (cek dulu).
        let has_route_id: bool = {
            let mut stmt = self.conn.prepare("PRAGMA table_info(learning_events)")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
            let mut found = false;
            for row in rows {
                if row? == "route_id" {
                    found = true;
                }
            }
            found
        };
        if !has_route_id {
            self.conn
                .execute_batch("ALTER TABLE learning_events ADD COLUMN route_id TEXT;")?;
        }
        if current.map(|v| v <= SCHEMA_VERSION).unwrap_or(true) {
            self.set_meta("schema_version", &SCHEMA_VERSION.to_string())?;
        }
        Ok(())
    }
    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2",
            params![key, value],
        )?;
        Ok(())
    }
    pub fn get_meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key=?1", params![key], |r| {
                r.get(0)
            })
            .optional()?)
    }
    pub fn audit(&self, action: &str, detail: &serde_json::Value) -> Result<()> {
        self.conn.execute(
            "INSERT INTO audit_log(action,detail_json,created_at) VALUES(?1,?2,?3)",
            params![action, detail.to_string(), now_rfc3339()],
        )?;
        Ok(())
    }

    pub fn upsert_repo(
        &self,
        slug: &str,
        url: &str,
        ref_name: &str,
        pin: Option<&str>,
        source: &str,
    ) -> Result<Repo> {
        self.conn.execute(
            "INSERT INTO repos(slug,url,ref,pin,source) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(slug) DO UPDATE SET url=?2, ref=?3, pin=?4, source=?5",
            params![slug, url, ref_name, pin, source],
        )?;
        self.get_repo(slug)?
            .ok_or_else(|| "repo not found after upsert".into())
    }
    fn row_repo(r: &rusqlite::Row) -> rusqlite::Result<Repo> {
        Ok(Repo {
            id: r.get(0)?,
            slug: r.get(1)?,
            url: r.get(2)?,
            ref_name: r.get(3)?,
            pin: r.get(4)?,
            source: r.get(5)?,
            last_sync_at: r.get(6)?,
            last_commit: r.get(7)?,
            sync_status: r.get(8)?,
        })
    }
    pub fn get_repo(&self, slug: &str) -> Result<Option<Repo>> {
        Ok(self.conn.query_row(
            "SELECT id,slug,url,ref,pin,source,last_sync_at,last_commit,sync_status FROM repos WHERE slug=?1",
            params![slug], Self::row_repo).optional()?)
    }
    pub fn list_repos(&self) -> Result<Vec<Repo>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,slug,url,ref,pin,source,last_sync_at,last_commit,sync_status FROM repos ORDER BY slug")?;
        let rows = stmt.query_map([], Self::row_repo)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }
    pub fn remove_repo(&self, slug: &str) -> Result<bool> {
        if let Some(repo) = self.get_repo(slug)? {
            self.conn.execute(
                "DELETE FROM skill_tags WHERE skill_id IN (SELECT id FROM skills WHERE repo_id=?1)",
                params![repo.id],
            )?;
            self.conn.execute("DELETE FROM skill_triggers WHERE skill_id IN (SELECT id FROM skills WHERE repo_id=?1)", params![repo.id])?;
            self.conn.execute("DELETE FROM skill_negative_triggers WHERE skill_id IN (SELECT id FROM skills WHERE repo_id=?1)", params![repo.id])?;
            self.conn
                .execute("DELETE FROM skills WHERE repo_id=?1", params![repo.id])?;
            self.conn
                .execute("DELETE FROM repos WHERE id=?1", params![repo.id])?;
            return Ok(true);
        }
        Ok(false)
    }
    pub fn mark_repo_synced(&self, slug: &str, commit: &str, status: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE repos SET last_sync_at=?2, last_commit=?3, sync_status=?4 WHERE slug=?1",
            params![slug, now_rfc3339(), commit, status],
        )?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_skill(
        &self,
        id: &str,
        repo_id: i64,
        name: &str,
        description: &str,
        rel_path: &str,
        content_hash: &str,
        commit: &str,
        est_tokens: i64,
        has_scripts: bool,
        metadata_incomplete: bool,
        frontmatter_json: &str,
        status: &str,
        tags: &[String],
        triggers: &[String],
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO skills(id,repo_id,name,description,rel_path,content_hash,commit_hash,est_tokens,
               has_scripts,metadata_incomplete,frontmatter_json,status,updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(id) DO UPDATE SET name=?3,description=?4,rel_path=?5,content_hash=?6,
               commit_hash=?7,est_tokens=?8,has_scripts=?9,metadata_incomplete=?10,
               frontmatter_json=?11,status=?12,updated_at=?13",
            params![id, repo_id, name, description, rel_path, content_hash, commit, est_tokens,
                    has_scripts as i64, metadata_incomplete as i64, frontmatter_json, status, now_rfc3339()])?;
        self.conn
            .execute("DELETE FROM skill_tags WHERE skill_id=?1", params![id])?;
        for t in tags {
            self.conn.execute(
                "INSERT OR IGNORE INTO skill_tags(skill_id,tag) VALUES(?1,?2)",
                params![id, t],
            )?;
        }
        self.conn
            .execute("DELETE FROM skill_triggers WHERE skill_id=?1", params![id])?;
        for t in triggers {
            self.conn.execute("INSERT OR IGNORE INTO skill_triggers(skill_id,trigger_text,weight) VALUES(?1,?2,1.0)", params![id, t])?;
        }
        Ok(())
    }
    fn row_skill(r: &rusqlite::Row) -> rusqlite::Result<Skill> {
        Ok(Skill {
            id: r.get(0)?,
            repo_id: r.get(1)?,
            name: r.get(2)?,
            description: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
            rel_path: r.get(4)?,
            content_hash: r.get(5)?,
            commit: r.get(6)?,
            est_tokens: r.get(7)?,
            has_scripts: r.get::<_, i64>(8)? != 0,
            metadata_incomplete: r.get::<_, i64>(9)? != 0,
            status: r.get(10)?,
            updated_at: r.get(11)?,
            overridden: false,
            baselined: false,
        })
    }
    const SKILL_COLS: &'static str =
        "id,repo_id,name,description,rel_path,content_hash,commit_hash,est_tokens,has_scripts,metadata_incomplete,status,updated_at";
    fn decorate(&self, mut s: Skill) -> Skill {
        s.overridden = self
            .active_override(&s.id, &s.content_hash)
            .unwrap_or(false);
        s.baselined = self.conn.query_row(
            "SELECT baseline_id FROM scan_reports WHERE skill_id=?1 AND content_hash=?2 ORDER BY id DESC LIMIT 1",
            params![s.id, s.content_hash], |r| r.get::<_, Option<String>>(0))
            .optional().ok().flatten().flatten().is_some();
        s
    }
    pub fn get_skill(&self, id: &str) -> Result<Option<Skill>> {
        let s = self
            .conn
            .query_row(
                &format!("SELECT {} FROM skills WHERE id=?1", Self::SKILL_COLS),
                params![id],
                Self::row_skill,
            )
            .optional()?;
        Ok(s.map(|s| self.decorate(s)))
    }
    pub fn list_skills(&self, status: Option<&str>, repo_slug: Option<&str>) -> Result<Vec<Skill>> {
        let mut sql = format!("SELECT {} FROM skills WHERE 1=1", Self::SKILL_COLS);
        if status.is_some() {
            sql += " AND status=?1";
        }
        if repo_slug.is_some() {
            sql += if status.is_some() {
                " AND repo_id=(SELECT id FROM repos WHERE slug=?2)"
            } else {
                " AND repo_id=(SELECT id FROM repos WHERE slug=?1)"
            };
        }
        sql += " ORDER BY id";
        let mut stmt = self.conn.prepare(&sql)?;
        let rows: Vec<Skill> = match (status, repo_slug) {
            (Some(a), Some(b)) => stmt
                .query_map(params![a, b], Self::row_skill)?
                .collect::<std::result::Result<_, _>>()?,
            (Some(a), None) => stmt
                .query_map(params![a], Self::row_skill)?
                .collect::<std::result::Result<_, _>>()?,
            (None, Some(b)) => stmt
                .query_map(params![b], Self::row_skill)?
                .collect::<std::result::Result<_, _>>()?,
            (None, None) => stmt
                .query_map([], Self::row_skill)?
                .collect::<std::result::Result<_, _>>()?,
        };
        // Dekorasi batch: 2 query untuk semua, bukan 2 per skill (latensi route).
        let overridden: std::collections::BTreeSet<(String, String)> = {
            let mut stmt = self
                .conn
                .prepare("SELECT skill_id,content_hash FROM overrides WHERE revoked_at IS NULL")?;
            let r = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            r.collect::<std::result::Result<_, _>>()?
        };
        let baselined: std::collections::BTreeSet<(String, String)> = {
            let mut stmt = self.conn.prepare(
                "SELECT skill_id,content_hash FROM scan_reports WHERE baseline_id IS NOT NULL",
            )?;
            let r = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            r.collect::<std::result::Result<_, _>>()?
        };
        Ok(rows
            .into_iter()
            .map(|mut s| {
                s.overridden = overridden.contains(&(s.id.clone(), s.content_hash.clone()));
                s.baselined = baselined.contains(&(s.id.clone(), s.content_hash.clone()));
                s
            })
            .collect())
    }
    pub fn mark_removed_upstream(&self, repo_id: i64, seen_ids: &[String]) -> Result<usize> {
        let skills = self.list_skills(None, None)?;
        let mut n = 0;
        for s in skills.iter().filter(|s| s.repo_id == repo_id) {
            if !seen_ids.contains(&s.id) && s.status != "removed_upstream" {
                self.conn.execute(
                    "UPDATE skills SET status='removed_upstream', updated_at=?2 WHERE id=?1",
                    params![s.id, now_rfc3339()],
                )?;
                n += 1;
            }
        }
        Ok(n)
    }

    pub fn insert_scan(&self, r: &ScanRecord) -> Result<()> {
        self.conn.execute(
            "INSERT INTO scan_reports(skill_id,content_hash,scanner_version,gate_version,risk_score,
               severity,recommendation,max_issue_severity,analysis_completeness,osv_mode,baseline_id,
               baseline_hash,phantom_findings_json,findings_json,report_path,duration_ms,scanned_at,
               verdict,verdict_reasons_json)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
            params![r.skill_id, r.content_hash, r.scanner_version, r.gate_version, r.risk_score,
                    r.severity, r.recommendation, r.max_issue_severity, r.analysis_completeness,
                    r.osv_mode, r.baseline_id, r.baseline_hash, r.phantom_findings_json,
                    r.findings_json, r.report_path, r.duration_ms,
                    if r.scanned_at.is_empty() { now_rfc3339() } else { r.scanned_at.clone() },
                    r.verdict,
                    r.verdict_reasons_json])?;
        Ok(())
    }
    /// Cache verdict: laporan terakhir untuk hash+versi pemindai+versi gerbang+baseline sama.
    /// Verdict 'error' (timeout/anggaran/pemindai gagal/panik) TIDAK pernah
    /// cache hit: skill itu wajib dipindai ulang pada sync berikutnya,
    /// bukan dikarantina selamanya oleh kegagalan sesaat.
    pub fn cached_scan(
        &self,
        skill_id: &str,
        content_hash: &str,
        scanner_version: &str,
        gate_version: &str,
        baseline_hash: Option<&str>,
    ) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT verdict FROM scan_reports WHERE skill_id=?1 AND content_hash=?2
               AND scanner_version=?3 AND gate_version=?4
               AND verdict IN ('pass','quarantine')
               AND IFNULL(baseline_hash,'')=IFNULL(?5,'') ORDER BY id DESC LIMIT 1",
                params![
                    skill_id,
                    content_hash,
                    scanner_version,
                    gate_version,
                    baseline_hash
                ],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub fn latest_scan_reasons(&self, skill_id: &str) -> Result<Option<(String, String)>> {
        Ok(self.conn.query_row(
            "SELECT verdict, verdict_reasons_json FROM scan_reports WHERE skill_id=?1 ORDER BY id DESC LIMIT 1",
            params![skill_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    /// Rekaman pindai terakhir penuh (semua kolom) untuk inspect (PR3).
    pub fn latest_scan_record(&self, skill_id: &str) -> Result<Option<ScanRecord>> {
        Ok(self
            .conn
            .query_row(
                "SELECT skill_id,content_hash,scanner_version,gate_version,risk_score,severity,
               recommendation,max_issue_severity,analysis_completeness,osv_mode,baseline_id,
               baseline_hash,phantom_findings_json,findings_json,report_path,duration_ms,
               scanned_at,verdict,verdict_reasons_json
             FROM scan_reports WHERE skill_id=?1 ORDER BY id DESC LIMIT 1",
                params![skill_id],
                |r| {
                    Ok(ScanRecord {
                        skill_id: r.get(0)?,
                        content_hash: r.get(1)?,
                        scanner_version: r.get(2)?,
                        gate_version: r.get(3)?,
                        risk_score: r.get(4)?,
                        severity: r.get(5)?,
                        recommendation: r.get(6)?,
                        max_issue_severity: r.get(7)?,
                        analysis_completeness: r.get(8)?,
                        osv_mode: r.get(9)?,
                        baseline_id: r.get(10)?,
                        baseline_hash: r.get(11)?,
                        phantom_findings_json: r.get(12)?,
                        findings_json: r.get(13)?,
                        report_path: r.get(14)?,
                        duration_ms: r.get(15)?,
                        scanned_at: r.get(16)?,
                        verdict: r.get(17)?,
                        verdict_reasons_json: r.get(18)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn add_override(&self, skill_id: &str, content_hash: &str, reason: &str) -> Result<()> {
        if reason.trim().is_empty() {
            return Err("override reason is required".into());
        }
        self.conn.execute(
            "INSERT INTO overrides(skill_id,content_hash,reason,created_at) VALUES(?1,?2,?3,?4)",
            params![skill_id, content_hash, reason, now_rfc3339()],
        )?;
        self.audit("override", &serde_json::json!({"skill_id": skill_id, "content_hash": content_hash, "reason": reason}))?;
        Ok(())
    }
    pub fn revoke_override(&self, skill_id: &str) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE overrides SET revoked_at=?2 WHERE skill_id=?1 AND revoked_at IS NULL",
            params![skill_id, now_rfc3339()],
        )?;
        if n > 0 {
            self.audit(
                "override_revoke",
                &serde_json::json!({"skill_id": skill_id}),
            )?;
        }
        Ok(n > 0)
    }
    /// Override belum dicabut terakhir untuk skill (hash apa pun) untuk
    /// inspect: pemanggil membandingkan content_hash-nya dengan hash
    /// skill saat ini untuk tahu aktif vs kedaluwarsa.
    pub fn latest_override(&self, skill_id: &str) -> Result<Option<OverrideRecord>> {
        Ok(self
            .conn
            .query_row(
                "SELECT skill_id,content_hash,reason,created_at FROM overrides
                 WHERE skill_id=?1 AND revoked_at IS NULL ORDER BY id DESC LIMIT 1",
                params![skill_id],
                |r| {
                    Ok(OverrideRecord {
                        skill_id: r.get(0)?,
                        content_hash: r.get(1)?,
                        reason: r.get(2)?,
                        created_at: r.get(3)?,
                    })
                },
            )
            .optional()?)
    }
    pub fn active_override(&self, skill_id: &str, content_hash: &str) -> Result<bool> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM overrides WHERE skill_id=?1 AND content_hash=?2 AND revoked_at IS NULL",
            params![skill_id, content_hash], |r| r.get(0))?;
        Ok(n > 0)
    }
    pub fn counts(&self) -> Result<(i64, i64, i64)> {
        let q = |sql: &str| -> Result<i64> { Ok(self.conn.query_row(sql, [], |r| r.get(0))?) };
        Ok((
            q("SELECT COUNT(*) FROM skills WHERE status='approved'")?,
            q("SELECT COUNT(*) FROM skills WHERE status='quarantined'")?,
            q("SELECT COUNT(*) FROM skills WHERE status='pending_scan'")?,
        ))
    }

    // ---- Fase 2: indeks routing (tags/triggers/embedding) ----
    pub fn skill_tags(&self, skill_id: &str) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT tag FROM skill_tags WHERE skill_id=?1 ORDER BY tag")?;
        let rows = stmt.query_map(params![skill_id], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }
    pub fn skill_triggers(&self, skill_id: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT trigger_text FROM skill_triggers WHERE skill_id=?1 ORDER BY trigger_text",
        )?;
        let rows = stmt.query_map(params![skill_id], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }
    pub fn set_skill_capabilities(&self, skill_id: &str, caps: &[String]) -> Result<()> {
        self.conn.execute(
            "DELETE FROM skill_capabilities WHERE skill_id=?1",
            params![skill_id],
        )?;
        for c in caps {
            self.conn.execute(
                "INSERT OR IGNORE INTO skill_capabilities(skill_id,capability) VALUES(?1,?2)",
                params![skill_id, c],
            )?;
        }
        Ok(())
    }
    pub fn all_skill_capabilities(
        &self,
    ) -> Result<std::collections::BTreeMap<String, Vec<String>>> {
        let mut stmt = self.conn.prepare(
            "SELECT skill_id,capability FROM skill_capabilities ORDER BY skill_id,capability",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for row in rows {
            let (id, c) = row?;
            out.entry(id).or_default().push(c);
        }
        Ok(out)
    }
    /// Ganti negative triggers satu skill untuk satu sumber
    /// ('frontmatter' | 'config'); sumber lain tidak disentuh.
    /// Entri dinormalisasi lowercase/spasi tunggal, maks 16, maks 40 char.
    pub fn set_skill_negative_triggers(
        &self,
        skill_id: &str,
        triggers: &[String],
        source: &str,
    ) -> Result<()> {
        if source != "frontmatter" && source != "config" {
            return Err(format!("unknown negative trigger source: {source}").into());
        }
        self.conn.execute(
            "DELETE FROM skill_negative_triggers WHERE skill_id=?1 AND source=?2",
            params![skill_id, source],
        )?;
        let mut seen: std::collections::BTreeSet<String> = Default::default();
        for entry in triggers {
            let norm = entry
                .to_lowercase()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if norm.is_empty() || norm.chars().count() > 40 || !seen.insert(norm.clone()) {
                continue;
            }
            if seen.len() > 16 {
                break;
            }
            self.conn.execute(
                "INSERT OR IGNORE INTO skill_negative_triggers(skill_id,trigger_text,source)
                 VALUES(?1,?2,?3)",
                params![skill_id, norm, source],
            )?;
        }
        Ok(())
    }
    /// (trigger_text, source) satu skill, terurut.
    pub fn skill_negative_triggers(&self, skill_id: &str) -> Result<Vec<(String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT trigger_text,source FROM skill_negative_triggers
             WHERE skill_id=?1 ORDER BY trigger_text,source",
        )?;
        let rows = stmt.query_map(params![skill_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }
    /// Semua negative triggers per skill (dedup antar-sumber) untuk routing.
    pub fn all_skill_negative_triggers(
        &self,
    ) -> Result<std::collections::BTreeMap<String, Vec<String>>> {
        let mut stmt = self.conn.prepare(
            "SELECT skill_id,trigger_text FROM skill_negative_triggers
             ORDER BY skill_id,trigger_text",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for row in rows {
            let (id, trig) = row?;
            let v = out.entry(id).or_default();
            if !v.contains(&trig) {
                v.push(trig);
            }
        }
        Ok(out)
    }
    pub fn set_skill_index(
        &self,
        skill_id: &str,
        tags: &[String],
        triggers: &[String],
    ) -> Result<()> {
        self.conn.execute(
            "DELETE FROM skill_tags WHERE skill_id=?1",
            params![skill_id],
        )?;
        for t in tags {
            self.conn.execute(
                "INSERT OR IGNORE INTO skill_tags(skill_id,tag) VALUES(?1,?2)",
                params![skill_id, t],
            )?;
        }
        self.conn.execute(
            "DELETE FROM skill_triggers WHERE skill_id=?1",
            params![skill_id],
        )?;
        for t in triggers {
            self.conn.execute(
                "INSERT OR IGNORE INTO skill_triggers(skill_id,trigger_text,weight) VALUES(?1,?2,1.0)",
                params![skill_id, t])?;
        }
        Ok(())
    }
    /// Simpan vektor f32 little-endian; content_hash ikut di meta per skill
    /// supaya vektor basi (isi berubah) terdeteksi tanpa ubah skema v1.
    pub fn upsert_embedding(
        &self,
        skill_id: &str,
        model: &str,
        vector: &[f32],
        content_hash: &str,
    ) -> Result<()> {
        let mut blob = Vec::with_capacity(vector.len() * 4);
        for v in vector {
            blob.extend_from_slice(&v.to_le_bytes());
        }
        self.conn.execute(
            "INSERT INTO skill_embeddings(skill_id,model,dim,vector) VALUES(?1,?2,?3,?4)
             ON CONFLICT(skill_id) DO UPDATE SET model=?2,dim=?3,vector=?4",
            params![skill_id, model, vector.len() as i64, blob],
        )?;
        self.set_meta(&format!("embedding_hash:{skill_id}"), content_hash)?;
        Ok(())
    }
    pub fn get_embedding(
        &self,
        skill_id: &str,
        model: &str,
        content_hash: &str,
    ) -> Result<Option<Vec<f32>>> {
        if self
            .get_meta(&format!("embedding_hash:{skill_id}"))?
            .as_deref()
            != Some(content_hash)
        {
            return Ok(None);
        }
        let row: Option<(String, Vec<u8>)> = self
            .conn
            .query_row(
                "SELECT model,vector FROM skill_embeddings WHERE skill_id=?1",
                params![skill_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        match row {
            Some((m, blob)) if m == model => Ok(Some(
                blob.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                    .collect(),
            )),
            _ => Ok(None),
        }
    }
    /// Batch untuk routing skala ribuan: hindari N+1 query per skill.
    pub fn all_skill_tags(&self) -> Result<std::collections::BTreeMap<String, Vec<String>>> {
        let mut stmt = self
            .conn
            .prepare("SELECT skill_id,tag FROM skill_tags ORDER BY skill_id,tag")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for row in rows {
            let (id, tag) = row?;
            out.entry(id).or_default().push(tag);
        }
        Ok(out)
    }
    pub fn all_skill_triggers(&self) -> Result<std::collections::BTreeMap<String, Vec<String>>> {
        let mut stmt = self.conn.prepare(
            "SELECT skill_id,trigger_text FROM skill_triggers ORDER BY skill_id,trigger_text",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for row in rows {
            let (id, t) = row?;
            out.entry(id).or_default().push(t);
        }
        Ok(out)
    }
    pub fn all_embeddings(
        &self,
        model: &str,
    ) -> Result<std::collections::BTreeMap<String, (String, Vec<f32>)>> {
        // (skill_id -> (content_hash penanda, vektor))
        let mut stmt = self.conn.prepare(
            "SELECT e.skill_id, e.vector, IFNULL(m.value,'') FROM skill_embeddings e
             LEFT JOIN meta m ON m.key = 'embedding_hash:' || e.skill_id
             WHERE e.model=?1",
        )?;
        let rows = stmt.query_map(params![model], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Vec<u8>>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        let mut out = std::collections::BTreeMap::new();
        for row in rows {
            let (id, blob, hash) = row?;
            out.insert(
                id,
                (
                    hash,
                    blob.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                        .collect(),
                ),
            );
        }
        Ok(out)
    }
    /// Skill yang pindai terakhirnya tidak menghasilkan laporan pemindai
    /// (error pemindai/path, bukan temuan): verdict bukan pass dan tidak
    /// ada skor/rekomendasi. Doctor tidak boleh hijau pada keadaan ini.
    pub fn scanner_error_skill_count(&self) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM scan_reports s WHERE s.id = \
             (SELECT MAX(id) FROM scan_reports WHERE skill_id = s.skill_id) \
             AND s.verdict != 'pass' AND s.risk_score IS NULL \
             AND s.recommendation IS NULL \
             AND s.verdict_reasons_json LIKE '%scan report is unreadable%'",
            [],
            |r| r.get(0),
        )?)
    }
    /// Error pindai beruntun terakhir untuk skill+content hash ini
    /// (verdict 'error' tanpa putus). Dipakai kebijakan P2-B; verdict
    /// error tidak pernah jadi cache hit, jadi hitungan ini hanya
    /// untuk melewati retry secara terlihat, bukan meloloskan.
    pub fn consecutive_scan_errors(&self, skill_id: &str, content_hash: &str) -> Result<u64> {
        let mut stmt = self.conn.prepare(
            "SELECT verdict FROM scan_reports WHERE skill_id=?1 AND content_hash=?2 ORDER BY id DESC",
        )?;
        let rows = stmt.query_map(params![skill_id, content_hash], |r| r.get::<_, String>(0))?;
        let mut count = 0u64;
        for row in rows {
            if row? == "error" {
                count += 1;
            } else {
                break;
            }
        }
        Ok(count)
    }
    /// Agregat laporan kalibrasi lokal (P2-E): (total pindai, pindai
    /// error, skill dengan pindai terakhir error, skill approved
    /// dengan baseline, skill quarantined dengan baseline).
    pub fn gate_report_aggregates(&self) -> Result<(i64, i64, i64, i64, i64)> {
        let q = |sql: &str| -> Result<i64> { Ok(self.conn.query_row(sql, [], |r| r.get(0))?) };
        Ok((
            q("SELECT COUNT(*) FROM scan_reports")?,
            q("SELECT COUNT(*) FROM scan_reports WHERE verdict='error'")?,
            q("SELECT COUNT(*) FROM scan_reports s WHERE s.id = \
               (SELECT MAX(id) FROM scan_reports WHERE skill_id = s.skill_id) \
               AND s.verdict='error'")?,
            q(
                "SELECT COUNT(*) FROM skills sk JOIN scan_reports s ON s.skill_id=sk.id \
               AND s.content_hash=sk.content_hash WHERE sk.status='approved' \
               AND s.baseline_id IS NOT NULL AND s.id = \
               (SELECT MAX(id) FROM scan_reports WHERE skill_id = sk.id)",
            )?,
            q(
                "SELECT COUNT(*) FROM skills sk JOIN scan_reports s ON s.skill_id=sk.id \
               AND s.content_hash=sk.content_hash WHERE sk.status='quarantined' \
               AND s.baseline_id IS NOT NULL AND s.id = \
               (SELECT MAX(id) FROM scan_reports WHERE skill_id = sk.id)",
            )?,
        ))
    }
    pub fn embedding_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM skill_embeddings", [], |r| r.get(0))?)
    }
    /// Skor/severity pindai terakhir untuk output route (blok security).
    pub fn latest_scan_risk(&self, skill_id: &str) -> Result<(Option<i64>, Option<String>)> {
        let row: Option<(Option<i64>, Option<String>)> = self.conn.query_row(
            "SELECT risk_score,severity FROM scan_reports WHERE skill_id=?1 ORDER BY id DESC LIMIT 1",
            params![skill_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        Ok(row.unwrap_or((None, None)))
    }
    pub fn all_latest_scan_risk(&self) -> Result<ScanRiskMap> {
        let mut stmt = self
            .conn
            .prepare("SELECT skill_id,risk_score,severity FROM scan_reports ORDER BY id")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<i64>>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?;
        let mut out = std::collections::BTreeMap::new();
        for row in rows {
            let (id, risk, sev) = row?;
            out.insert(id, (risk, sev));
        }
        Ok(out)
    }
    /// Pindai terakhir per skill untuk kebijakan fully_verified (P1-E):
    /// skill_id -> (content_hash, verdict, osv_mode). Umur snapshot saat
    /// pindai tidak tersimpan; hanya osv_mode yang nyata di DB.
    pub fn all_latest_scan_verification(
        &self,
    ) -> Result<std::collections::BTreeMap<String, (String, String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT skill_id,content_hash,verdict,osv_mode FROM scan_reports ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        let mut out = std::collections::BTreeMap::new();
        for row in rows {
            let (id, hash, verdict, osv_mode) = row?;
            out.insert(id, (hash, verdict, osv_mode));
        }
        Ok(out)
    }
    pub fn repo_slug_of(&self, repo_id: i64) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT slug FROM repos WHERE id=?1",
                params![repo_id],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub fn repo_url_of(&self, repo_id: i64) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT url FROM repos WHERE id=?1", params![repo_id], |r| {
                r.get(0)
            })
            .optional()?)
    }

    // ---- Fase 2: profil proyek + learning lokal ----
    pub fn upsert_profile(
        &self,
        path_hash: &str,
        path: &str,
        profile_json: &str,
        manual: bool,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO project_profiles(path_hash,path,profile_json,detected_at,manual)
             VALUES(?1,?2,?3,?4,?5) ON CONFLICT(path_hash) DO UPDATE SET
             path=?2,profile_json=?3,detected_at=?4,manual=?5",
            params![path_hash, path, profile_json, now_rfc3339(), manual as i64],
        )?;
        Ok(())
    }
    pub fn get_profile(&self, path_hash: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT profile_json FROM project_profiles WHERE path_hash=?1",
                params![path_hash],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub fn clear_profile(&self, path_hash: &str) -> Result<bool> {
        Ok(self.conn.execute(
            "DELETE FROM project_profiles WHERE path_hash=?1",
            params![path_hash],
        )? > 0)
    }
    pub fn record_learning(
        &self,
        event: &str,
        skill_id: &str,
        project_kind: &str,
        task_keywords: &str,
        route_id: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO learning_events(event,skill_id,project_kind,task_keywords,created_at,route_id)
             VALUES(?1,?2,?3,?4,?5,?6)",
            params![event, skill_id, project_kind, task_keywords, now_rfc3339(), route_id],
        )?;
        Ok(())
    }
    /// Hitungan peristiwa learning per jenis event (learning show).
    pub fn learning_event_counts(&self) -> Result<std::collections::BTreeMap<String, i64>> {
        let mut stmt = self
            .conn
            .prepare("SELECT event,COUNT(*) FROM learning_events GROUP BY event ORDER BY event")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
    pub fn record_route_event(&self, ev: &RouteEvent) -> Result<()> {
        let skills_json = serde_json::to_string(
            &ev.skills
                .iter()
                .map(|(id, score)| serde_json::json!({"id": id, "score": score}))
                .collect::<Vec<_>>(),
        )?;
        self.conn.execute(
            "INSERT INTO route_events(route_id,created_at,status,skill_ids_json,task_token_hashes_json)
             VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(route_id) DO UPDATE SET created_at=?2,status=?3,
               skill_ids_json=?4,task_token_hashes_json=?5",
            params![
                ev.route_id,
                ev.created_at,
                ev.status,
                skills_json,
                serde_json::to_string(&ev.task_token_hashes)?
            ],
        )?;
        Ok(())
    }
    pub fn get_route_event(&self, route_id: &str) -> Result<Option<RouteEvent>> {
        let row: Option<(String, String, String, String)> = self
            .conn
            .query_row(
                "SELECT created_at,status,skill_ids_json,task_token_hashes_json
                 FROM route_events WHERE route_id=?1",
                params![route_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        Ok(row.map(|(created_at, status, skills_json, hashes_json)| {
            let skills = serde_json::from_str::<Vec<serde_json::Value>>(&skills_json)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|v| {
                    Some((
                        v.get("id")?.as_str()?.to_string(),
                        v.get("score").and_then(|s| s.as_f64()).unwrap_or(0.0),
                    ))
                })
                .collect();
            RouteEvent {
                route_id: route_id.to_string(),
                created_at,
                status,
                skills,
                task_token_hashes: serde_json::from_str(&hashes_json).unwrap_or_default(),
            }
        }))
    }
    /// Retensi route_events: hapus >180 hari, lalu sisakan 10.000 terbaru.
    /// Mengembalikan jumlah baris terhapus.
    pub fn prune_route_events(&self, now_epoch: i64) -> Result<usize> {
        let cutoff = rfc3339_from_epoch(now_epoch - 180 * 86400);
        let mut n = self.conn.execute(
            "DELETE FROM route_events WHERE created_at < ?1",
            params![cutoff],
        )?;
        n += self.conn.execute(
            "DELETE FROM route_events WHERE route_id IN (
               SELECT route_id FROM route_events
               ORDER BY created_at DESC, route_id DESC LIMIT -1 OFFSET 10000)",
            [],
        )?;
        Ok(n)
    }
    pub fn route_event_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM route_events", [], |r| r.get(0))?)
    }
    pub fn clear_route_events(&self) -> Result<usize> {
        Ok(self.conn.execute("DELETE FROM route_events", [])?)
    }
    /// (event, skill_id, epoch_detik) untuk penyesuaian skor.
    pub fn learning_events(&self) -> Result<Vec<(String, String, i64)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT event,skill_id,created_at FROM learning_events ORDER BY id")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (e, s, ts) = row?;
            out.push((e, s, rfc3339_to_epoch(&ts)));
        }
        Ok(out)
    }
    /// Hapus riwayat learning DAN route_events (learning clear/off, §4.2).
    /// Mengembalikan jumlah peristiwa learning terhapus.
    pub fn clear_learning(&self) -> Result<usize> {
        let n = self.conn.execute("DELETE FROM learning_events", [])?;
        self.conn.execute("DELETE FROM route_events", [])?;
        Ok(n)
    }
}

/// Parse RFC3339 UTC yang ditulis now_rfc3339 (YYYY-MM-DDTHH:MM:SSZ).
pub fn rfc3339_to_epoch(s: &str) -> i64 {
    let num = |a: usize, b: usize| s.get(a..b).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
    let (y, mo, d) = (num(0, 4), num(5, 7), num(8, 10));
    let (h, mi, sec) = (num(11, 13), num(14, 16), num(17, 19));
    // days-from-civil (Howard Hinnant).
    let yy = if mo <= 2 { y - 1 } else { y };
    let era = yy.div_euclid(400);
    let yoe = yy.rem_euclid(400);
    let mp = if mo > 2 { mo - 3 } else { mo + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    days * 86400 + h * 3600 + mi * 60 + sec
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn store_roundtrip_override_hash_bound() {
        let path = std::env::temp_dir().join(format!("phantom-store-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let store = Store::open(&path).unwrap();
        let repo = store
            .upsert_repo(
                "acme-skills",
                "https://github.com/acme/skills",
                "main",
                None,
                "user",
            )
            .unwrap();
        store
            .upsert_skill(
                "acme-skills/demo",
                repo.id,
                "demo",
                "Demo",
                "skills/demo",
                "hash1",
                "abc123",
                100,
                false,
                false,
                "{}",
                "quarantined",
                &[],
                &[],
            )
            .unwrap();
        store
            .add_override("acme-skills/demo", "hash1", "ditinjau manual")
            .unwrap();
        assert!(
            store
                .get_skill("acme-skills/demo")
                .unwrap()
                .unwrap()
                .overridden
        );
        // Hash berubah = override gugur.
        store
            .upsert_skill(
                "acme-skills/demo",
                repo.id,
                "demo",
                "Demo",
                "skills/demo",
                "hash2",
                "def456",
                100,
                false,
                false,
                "{}",
                "quarantined",
                &[],
                &[],
            )
            .unwrap();
        assert!(
            !store
                .get_skill("acme-skills/demo")
                .unwrap()
                .unwrap()
                .overridden
        );
        assert!(store
            .add_override("acme-skills/demo", "hash2", "  ")
            .is_err());
        std::fs::remove_file(&path).ok();
    }

    fn tmp_db(tag: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        std::env::temp_dir().join(format!(
            "phantom-store-{}-{}-{}.db",
            tag,
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ))
    }
    #[test]
    fn migrate_v1_to_v2_with_backup() {
        let path = tmp_db("v1");
        let _ = std::fs::remove_file(&path);
        // DB v1 minimal: meta versi 1 + learning_events tanpa route_id.
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);
                 INSERT INTO meta VALUES('schema_version','1');
                 CREATE TABLE learning_events (
                   id INTEGER PRIMARY KEY, event TEXT NOT NULL, skill_id TEXT,
                   project_kind TEXT, task_keywords TEXT, created_at TEXT NOT NULL);
                 INSERT INTO learning_events(event,skill_id,created_at)
                   VALUES('manual_load','r/pdf','2026-01-01T00:00:00Z');",
            )
            .unwrap();
        }
        let store = Store::open(&path).unwrap();
        // Backup versi lama ada, versi naik, data lama utuh.
        let bak = std::path::PathBuf::from(format!("{}.bak-1", path.display()));
        assert!(bak.exists(), "backup .bak-1 wajib ada");
        assert_eq!(
            store.get_meta("schema_version").unwrap().as_deref(),
            Some("2")
        );
        assert_eq!(store.learning_events().unwrap().len(), 1);
        // Kolom route_id + tabel baru bisa dipakai.
        store
            .record_learning("selected_accepted", "r/pdf", "", "", Some("abc"))
            .unwrap();
        store
            .set_skill_negative_triggers("r/pdf", &["Excel".into()], "frontmatter")
            .unwrap();
        assert_eq!(
            store.all_skill_negative_triggers().unwrap()["r/pdf"],
            vec!["excel"]
        );
        drop(store);
        // Buka ulang v2: tidak ada backup .bak-2.
        let store = Store::open(&path).unwrap();
        assert_eq!(
            store.get_meta("schema_version").unwrap().as_deref(),
            Some("2")
        );
        assert!(!std::path::PathBuf::from(format!("{}.bak-2", path.display())).exists());
        drop(store);
        std::fs::remove_file(&path).ok();
        std::fs::remove_file(&bak).ok();
    }
    #[test]
    fn negative_triggers_crud_by_source() {
        let path = tmp_db("neg");
        let _ = std::fs::remove_file(&path);
        let store = Store::open(&path).unwrap();
        store
            .set_skill_negative_triggers(
                "r/pdf",
                &["Spreadsheet".into(), "excel".into(), "excel".into()],
                "frontmatter",
            )
            .unwrap();
        store
            .set_skill_negative_triggers("r/pdf", &["invoice".into()], "config")
            .unwrap();
        assert_eq!(
            store.skill_negative_triggers("r/pdf").unwrap(),
            vec![
                ("excel".to_string(), "frontmatter".to_string()),
                ("invoice".to_string(), "config".to_string()),
                ("spreadsheet".to_string(), "frontmatter".to_string()),
            ]
        );
        // Ganti frontmatter tidak menyentuh config; dedup antar-sumber di all_.
        store
            .set_skill_negative_triggers("r/pdf", &["invoice".into()], "frontmatter")
            .unwrap();
        assert_eq!(
            store.all_skill_negative_triggers().unwrap()["r/pdf"],
            vec!["invoice"]
        );
        assert!(store
            .set_skill_negative_triggers("r/pdf", &[], "aneh")
            .is_err());
        std::fs::remove_file(&path).ok();
    }
    #[test]
    fn route_events_record_get_prune_and_clear() {
        let path = tmp_db("route");
        let _ = std::fs::remove_file(&path);
        let store = Store::open(&path).unwrap();
        let now = 1_800_000_000i64;
        let ev = |id: &str, epoch: i64| RouteEvent {
            route_id: id.into(),
            created_at: rfc3339_from_epoch(epoch),
            status: "selected".into(),
            skills: vec![("r/pdf".into(), 0.91)],
            task_token_hashes: vec!["deadbeef".into()],
        };
        store.record_route_event(&ev("aaa", now)).unwrap();
        let got = store.get_route_event("aaa").unwrap().unwrap();
        assert_eq!(got.skills, vec![("r/pdf".to_string(), 0.91)]);
        assert_eq!(got.task_token_hashes, vec!["deadbeef"]);
        assert!(store.get_route_event("tidak-ada").unwrap().is_none());
        // Prune >180 hari.
        store
            .record_route_event(&ev("lama", now - 181 * 86400))
            .unwrap();
        store
            .record_route_event(&ev("batas", now - 179 * 86400))
            .unwrap();
        assert_eq!(store.prune_route_events(now).unwrap(), 1);
        assert_eq!(store.route_event_count().unwrap(), 2);
        // Learning counts + clear menghapus keduanya.
        store
            .record_learning("manual_load", "r/pdf", "", "", None)
            .unwrap();
        store
            .record_learning("selected_accepted", "r/pdf", "", "", Some("aaa"))
            .unwrap();
        let counts = store.learning_event_counts().unwrap();
        assert_eq!(counts["manual_load"], 1);
        assert_eq!(counts["selected_accepted"], 1);
        assert_eq!(store.clear_learning().unwrap(), 2);
        assert_eq!(store.route_event_count().unwrap(), 0);
        std::fs::remove_file(&path).ok();
    }
    #[test]
    fn route_events_prune_over_10000_rows() {
        let path = tmp_db("prune10k");
        let _ = std::fs::remove_file(&path);
        let store = Store::open(&path).unwrap();
        let now = 1_800_000_000i64;
        for i in 0..10_005i64 {
            store
                .record_route_event(&RouteEvent {
                    route_id: format!("{i:032x}"),
                    created_at: rfc3339_from_epoch(now - 10_005 + i),
                    status: "no_match".into(),
                    skills: vec![],
                    task_token_hashes: vec![],
                })
                .unwrap();
        }
        assert_eq!(store.prune_route_events(now).unwrap(), 5);
        assert_eq!(store.route_event_count().unwrap(), 10_000);
        // Yang tersisa yang terbaru.
        assert!(store
            .get_route_event(&format!("{:032x}", 10_004))
            .unwrap()
            .is_some());
        assert!(store
            .get_route_event(&format!("{:032x}", 0))
            .unwrap()
            .is_none());
        std::fs::remove_file(&path).ok();
    }
    #[test]
    fn latest_scan_record_full() {
        let path = tmp_db("scanrec");
        let _ = std::fs::remove_file(&path);
        let store = Store::open(&path).unwrap();
        assert!(store.latest_scan_record("r/pdf").unwrap().is_none());
        let rec = ScanRecord {
            skill_id: "r/pdf".into(),
            content_hash: "h1".into(),
            scanner_version: "2.13.9".into(),
            gate_version: "gate-1.1.1".into(),
            risk_score: Some(5),
            severity: Some("LOW".into()),
            recommendation: Some("SAFE".into()),
            max_issue_severity: None,
            analysis_completeness: Some("complete".into()),
            osv_mode: "offline".into(),
            baseline_id: None,
            baseline_hash: None,
            phantom_findings_json: "[]".into(),
            findings_json: "[{\"rule_id\":\"X\"}]".into(),
            report_path: Some("/tmp/r.json".into()),
            duration_ms: Some(123),
            scanned_at: "2026-12-13T00:00:00Z".into(),
            verdict: "pass".into(),
            verdict_reasons_json: "[]".into(),
        };
        store.insert_scan(&rec).unwrap();
        let got = store.latest_scan_record("r/pdf").unwrap().unwrap();
        assert_eq!(got.verdict, "pass");
        assert_eq!(got.risk_score, Some(5));
        assert_eq!(got.scanned_at, "2026-12-13T00:00:00Z");
        assert_eq!(got.findings_json, rec.findings_json);
        std::fs::remove_file(&path).ok();
    }
    #[test]
    fn cached_scan_never_hits_error_verdict() {
        let path = tmp_db("cacheerr");
        let _ = std::fs::remove_file(&path);
        let store = Store::open(&path).unwrap();
        let mut rec = ScanRecord {
            skill_id: "r/pdf".into(),
            content_hash: "h1".into(),
            scanner_version: "2.13.9".into(),
            gate_version: "gate-1.1.1".into(),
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
            scanned_at: String::new(),
            verdict: "error".into(),
            verdict_reasons_json: "[]".into(),
        };
        store.insert_scan(&rec).unwrap();
        assert!(store
            .cached_scan("r/pdf", "h1", "2.13.9", "gate-1.1.1", None)
            .unwrap()
            .is_none());
        rec.verdict = "pass".into();
        store.insert_scan(&rec).unwrap();
        assert_eq!(
            store
                .cached_scan("r/pdf", "h1", "2.13.9", "gate-1.1.1", None)
                .unwrap()
                .as_deref(),
            Some("pass")
        );
        // Hash / versi berbeda = miss.
        assert!(store
            .cached_scan("r/pdf", "h2", "2.13.9", "gate-1.1.1", None)
            .unwrap()
            .is_none());
        assert!(store
            .cached_scan("r/pdf", "h1", "9.9.9", "gate-1.1.1", None)
            .unwrap()
            .is_none());
        std::fs::remove_file(&path).ok();
    }
}
