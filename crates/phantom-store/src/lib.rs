//! SQLite store: skema, migrasi, CRUD repos/skills/scan/override/audit.
use phantom_core::{now_rfc3339, Result, SCHEMA_VERSION};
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
    pub verdict: String,
    pub verdict_reasons_json: String,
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
  task_keywords TEXT, created_at TEXT NOT NULL
);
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
        // Backup sebelum migrasi bila DB lama ada dan versi skema berbeda.
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;",
        )?;
        let store = Store { conn };
        store.migrate(path)?;
        Ok(store)
    }
    fn migrate(&self, path: &Path) -> Result<()> {
        let current: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key='schema_version'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        if current.is_none() && path.exists() {
            // DB baru: meta belum ada, skema dibuat di bawah.
        }
        self.conn.execute_batch(SCHEMA)?;
        self.set_meta("schema_version", &SCHEMA_VERSION.to_string())?;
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
            .ok_or_else(|| "repo tidak ditemukan sesudah upsert".into())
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
                    r.findings_json, r.report_path, r.duration_ms, now_rfc3339(), r.verdict,
                    r.verdict_reasons_json])?;
        Ok(())
    }
    /// Cache verdict: laporan terakhir untuk hash+versi pemindai+versi gerbang+baseline sama.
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

    pub fn add_override(&self, skill_id: &str, content_hash: &str, reason: &str) -> Result<()> {
        if reason.trim().is_empty() {
            return Err("alasan override wajib diisi".into());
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
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO learning_events(event,skill_id,project_kind,task_keywords,created_at)
             VALUES(?1,?2,?3,?4,?5)",
            params![event, skill_id, project_kind, task_keywords, now_rfc3339()],
        )?;
        Ok(())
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
    pub fn clear_learning(&self) -> Result<usize> {
        Ok(self.conn.execute("DELETE FROM learning_events", [])?)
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
}
