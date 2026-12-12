//! Lapisan aplikasi bersama CLI + MCP: indeks, route, load, search, status.
//! Hanya skill approved (atau karantina dengan override manusia aktif)
//! yang pernah keluar dari sini. Skill karantina tidak pernah dimuat.
use phantom_core::{estimate_tokens, hash_dir, sha256_hex, walk_files, Config, Layout, Result};
use phantom_embed::{model_hash, model_present, Embedder, MODEL_NAME};
use phantom_route::{
    derive_tags, derive_triggers, detect_profile, embedding_task_text, route as route_match,
    search as search_match, Candidate, ProjectProfile, RouteOutcome, RouteRequest, ScoredSkill,
};
use phantom_store::Store;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct PhantomService {
    pub layout: Layout,
    pub config: Config,
    pub store: Mutex<Store>,
    embedder: Mutex<Option<Embedder>>,
    embedder_tried: Mutex<bool>,
}

/// Penanda kesegaran vektor: hash isi + versi teks indeks kemampuan.
fn embedding_index_hash(content_hash: &str, _caps: &[String]) -> String {
    // Kemampuan sengaja TIDAK masuk teks embedding: uji 12 Des 2026
    // menunjukkan judul bagian mengencerkan deskripsi dan menurunkan
    // top-1 kebutuhan murni 83,3% -> 60,4%. Kemampuan hanya lapis
    // keyword/trigger. Hash penanda = hash isi seperti semula.
    content_hash.to_string()
}

impl PhantomService {
    pub fn open(data_dir: Option<&Path>) -> Result<PhantomService> {
        let layout = Layout::new(phantom_core::resolve_data_dir(data_dir));
        layout.ensure()?;
        let config = Config::load(&layout.config())?;
        let store = Store::open(&layout.db())?;
        Ok(PhantomService {
            layout,
            config,
            store: Mutex::new(store),
            embedder: Mutex::new(None),
            embedder_tried: Mutex::new(false),
        })
    }

    pub fn initialized(&self) -> bool {
        let store = self.store.lock().unwrap();
        store.list_repos().map(|r| !r.is_empty()).unwrap_or(false)
            || store
                .counts()
                .map(|(a, q, p)| a + q + p > 0)
                .unwrap_or(false)
    }

    fn embedder(&self) -> std::sync::MutexGuard<'_, Option<Embedder>> {
        let mut tried = self.embedder_tried.lock().unwrap();
        let mut slot = self.embedder.lock().unwrap();
        if !*tried {
            *tried = true;
            if self.config.embedding.enabled && model_present(&self.layout.models()) {
                match Embedder::load(&self.layout.models()) {
                    Ok(e) => *slot = Some(e),
                    Err(err) => eprintln!("[phantomskill] embedding tidak tersedia: {err}"),
                }
            }
        }
        slot
    }

    pub fn embedding_available(&self) -> bool {
        self.config.embedding.enabled && model_present(&self.layout.models())
    }

    fn approved_candidates(&self) -> Result<Vec<Candidate>> {
        let store = self.store.lock().unwrap();
        let repos: std::collections::BTreeMap<i64, (String, String)> = store
            .list_repos()?
            .into_iter()
            .map(|r| (r.id, (r.slug, r.url)))
            .collect();
        let all_tags = store.all_skill_tags()?;
        let all_caps = store.all_skill_capabilities()?;
        let all_triggers = store.all_skill_triggers()?;
        let all_embeddings = store.all_embeddings(MODEL_NAME)?;
        let all_risk = store.all_latest_scan_risk()?;
        let mut out = Vec::new();
        for s in store.list_skills(None, None)? {
            let routable = s.status == "approved" || (s.status == "quarantined" && s.overridden);
            if !routable {
                continue;
            }
            let (slug, url) = repos.get(&s.repo_id).cloned().unwrap_or_default();
            let (risk, severity) = all_risk.get(&s.id).cloned().unwrap_or((None, None));
            let tags = all_tags.get(&s.id).cloned().unwrap_or_default();
            let triggers = all_triggers.get(&s.id).cloned().unwrap_or_default();
            let caps = all_caps.get(&s.id).cloned().unwrap_or_default();
            // Vektor hanya segar bila hash penanda cocok dengan versi teks
            // indeks saat ini (isi + kemampuan); vektor lama tanpa kemampuan
            // dianggap basi dan dibangun ulang oleh build_index.
            let expected_hash = embedding_index_hash(&s.content_hash, &caps);
            let embedding = all_embeddings
                .get(&s.id)
                .filter(|(hash, _)| hash == &expected_hash)
                .map(|(_, v)| v.clone());
            out.push(Candidate {
                id: s.id.clone(),
                name: s.name.clone(),
                description: s.description.clone(),
                tags: if tags.is_empty() {
                    derive_tags(&s.name, &s.description, &[])
                } else {
                    tags
                },
                triggers: if triggers.is_empty() {
                    derive_triggers(&s.name, &s.description, &[])
                } else {
                    triggers
                },
                capabilities: caps,
                est_tokens: s.est_tokens.max(0) as usize,
                metadata_incomplete: s.metadata_incomplete,
                source_repo: if url.is_empty() { slug } else { url },
                overridden: s.overridden,
                baselined: s.baselined,
                risk_score: risk,
                severity,
                embedding,
            });
        }
        Ok(out)
    }

    /// Bangun/perbarui indeks routing: trigger/tag turunan + embedding skill
    /// lolos gerbang yang belum punya vektor segar. Offline.
    pub fn build_index(&self) -> Result<serde_json::Value> {
        let candidates = self.approved_candidates()?;
        let mut indexed = 0usize;
        let mut embedded = 0usize;
        let mut missing: Vec<(String, String, String)> = Vec::new(); // id, hash, text
        {
            // Jalur cepat: hanya tulis indeks untuk skill yang belum punya
            // tag/trigger tersimpan; route tidak menulis DB tiap panggilan.
            let store = self.store.lock().unwrap();
            let have_tags = store.all_skill_tags()?;
            let have_triggers = store.all_skill_triggers()?;
            let have_caps = store.all_skill_capabilities()?;
            for c in &candidates {
                let skill = store.get_skill(&c.id)?;
                if let Some(skill) = skill {
                    if !have_tags.contains_key(&c.id) || !have_triggers.contains_key(&c.id) {
                        store.set_skill_index(&c.id, &c.tags, &c.triggers)?;
                    }
                    // Kemampuan: backfill dari SKILL.md cache untuk instalasi
                    // lama yang belum punya baris kemampuan (sekali, lalu
                    // tersimpan; skill tanpa judul spesifik tetap kosong dan
                    // dicoba lagi tiap index, biayanya baca satu file).
                    let mut caps = c.capabilities.clone();
                    if !have_caps.contains_key(&c.id) {
                        let slug = store.repo_slug_of(skill.repo_id)?.unwrap_or_default();
                        let md = self
                            .layout
                            .repos()
                            .join(&slug)
                            .join(&skill.commit)
                            .join(&skill.rel_path)
                            .join("SKILL.md");
                        if let Ok(raw) = std::fs::read_to_string(&md) {
                            caps = phantom_index::extract_capabilities(strip_frontmatter(&raw));
                            if !caps.is_empty() {
                                store.set_skill_capabilities(&c.id, &caps)?;
                            }
                        }
                    }
                    indexed += 1;
                    let expected = embedding_index_hash(&skill.content_hash, &caps);
                    if c.embedding.is_none() {
                        // c.embedding sudah None bila hash penanda tidak cocok
                        // dengan kemampuan tersimpan; kemampuan hasil backfill
                        // baru juga memaksa vektor dibangun ulang.
                        let text = format!(
                            "{}: {} {}",
                            c.name.replace('-', " "),
                            c.description,
                            c.tags.join(" ")
                        );
                        missing.push((c.id.clone(), expected, text));
                    }
                }
            }
        }
        let mut embedding_status = "unavailable";
        if !missing.is_empty() {
            let mut slot = self.embedder();
            if let Some(emb) = slot.as_mut() {
                let texts: Vec<String> = missing.iter().map(|m| m.2.clone()).collect();
                let vecs = emb.embed(&texts)?;
                let store = self.store.lock().unwrap();
                for ((id, hash, _), vec) in missing.iter().zip(vecs.iter()) {
                    store.upsert_embedding(id, MODEL_NAME, vec, hash)?;
                    embedded += 1;
                }
                embedding_status = "available";
            }
        } else if self.embedding_available() {
            embedding_status = "available";
        }
        if embedded > 0 {
            let store = self.store.lock().unwrap();
            store.audit(
                "index",
                &serde_json::json!({
                "indexed": indexed, "embedded": embedded, "embedding": embedding_status }),
            )?;
        }
        Ok(serde_json::json!({
            "approved_skills": candidates.len(), "indexed": indexed,
            "embedded_new": embedded, "embedding": embedding_status,
            "model": MODEL_NAME,
        }))
    }

    fn profile_for(&self, project_path: Option<&str>) -> Option<ProjectProfile> {
        let path = PathBuf::from(project_path?);
        if !path.is_dir() {
            return None;
        }
        let profile = detect_profile(&path);
        let hash = sha256_hex(path.to_string_lossy().as_bytes());
        if let Ok(store) = self.store.lock() {
            let _ = store.upsert_profile(
                &hash,
                &path.to_string_lossy(),
                &serde_json::to_string(&profile).unwrap_or_default(),
                false,
            );
        }
        Some(profile)
    }

    pub fn route(
        &self,
        task: &str,
        project_path: Option<&str>,
        context_hint: Option<&str>,
        max_skills: Option<usize>,
        token_budget: Option<usize>,
    ) -> Result<RouteOutcome> {
        if !self.initialized() {
            return Ok(RouteOutcome {
                status: "not_initialized".into(), skills: Vec::new(), withheld: Vec::new(),
                total_est_tokens: 0,
                token_budget: token_budget.unwrap_or(self.config.routing.token_budget),
                embedding: "unavailable".into(),
                reason: "PhantomSkill belum disiapkan; jalankan `phantomskill init` lalu `phantomskill sync` di terminal".into(),
            });
        }
        // Indeks segar sebelum route; jalur cepat bila embedding sudah lengkap.
        let index_fresh = {
            let store = self.store.lock().unwrap();
            let (approved, _, _) = store.counts()?;
            !self.embedding_available() || store.embedding_count()? >= approved
        };
        if !index_fresh {
            let _ = self.build_index();
        }
        let candidates = self.approved_candidates()?;
        let profile = self.profile_for(project_path);
        let budget = token_budget
            .unwrap_or(self.config.routing.token_budget)
            .min(self.config.routing.token_budget)
            .max(1);
        let max_skills = max_skills
            .unwrap_or(self.config.routing.max_skills)
            .min(self.config.routing.max_skills)
            .clamp(1, 3);
        let task_vec = {
            let mut slot = self.embedder();
            match slot.as_mut() {
                Some(emb) => emb
                    .embed_one(&embedding_task_text(task, context_hint, profile.as_ref()))
                    .ok(),
                None => None,
            }
        };
        let (learning, learning_on) = {
            let store = self.store.lock().unwrap();
            let on = self.config.learning.enabled
                && store.get_meta("learning_enabled")?.as_deref() != Some("off");
            (
                if on {
                    store.learning_events()?
                } else {
                    Vec::new()
                },
                on,
            )
        };
        let _ = learning_on;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        Ok(route_match(
            &candidates,
            &self.config.routing,
            &RouteRequest {
                task,
                context_hint,
                profile: profile.as_ref(),
                max_skills,
                token_budget: budget,
                task_embedding: task_vec.as_deref(),
                learning: &learning,
                now_epoch: now,
                half_life_days: self.config.learning.half_life_days,
            },
        ))
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<ScoredSkill>> {
        let _ = self.build_index();
        let candidates = self.approved_candidates()?;
        Ok(search_match(&candidates, query, limit))
    }

    /// Muat isi skill terpilih dalam budget. Id tak dikenal/karantina =
    /// error per id. Hash cache diverifikasi sebelum isi dikembalikan.
    pub fn load(
        &self,
        skill_ids: &[String],
        token_budget: Option<usize>,
    ) -> Result<serde_json::Value> {
        let budget = token_budget
            .unwrap_or(self.config.routing.token_budget)
            .min(self.config.routing.token_budget)
            .max(1);
        let effective = ((budget as f64)
            * (1.0 - self.config.routing.budget_safety_margin.clamp(0.0, 0.5)))
            as usize;
        let mut skills = Vec::new();
        let mut total = 0usize;
        for id in skill_ids.iter().take(3) {
            let (skill, slug) = {
                let store = self.store.lock().unwrap();
                match store.get_skill(id)? {
                    Some(s) => {
                        let slug = store.repo_slug_of(s.repo_id)?.unwrap_or_default();
                        (s, slug)
                    }
                    None => {
                        skills.push(serde_json::json!({"id": id,
                            "error": "unknown or not approved skill id"}));
                        continue;
                    }
                }
            };
            let routable =
                skill.status == "approved" || (skill.status == "quarantined" && skill.overridden);
            if !routable {
                skills.push(serde_json::json!({"id": id,
                    "error": "skill is quarantined and cannot be loaded"}));
                continue;
            }
            let dir = self
                .layout
                .repos()
                .join(&slug)
                .join(&skill.commit)
                .join(&skill.rel_path);
            match hash_dir(&dir) {
                Ok(h) if h == skill.content_hash => {}
                _ => {
                    skills.push(serde_json::json!({"id": id,
                        "error": "cached skill content hash mismatch; run phantomskill sync"}));
                    continue;
                }
            }
            let raw = match std::fs::read_to_string(dir.join("SKILL.md")) {
                Ok(t) => t,
                Err(e) => {
                    skills.push(serde_json::json!({"id": id, "error": format!("cannot read SKILL.md: {e}")}));
                    continue;
                }
            };
            let body = strip_frontmatter(&raw);
            let est = estimate_tokens(body);
            if total + est > effective && !skills.iter().any(|s| s.get("content").is_some()) {
                if self.config.routing.allow_truncate && skill_ids.len() == 1 {
                    let keep_chars = effective.saturating_mul(4);
                    let truncated: String = body.chars().take(keep_chars).collect();
                    total += estimate_tokens(&truncated);
                    skills.push(serde_json::json!({
                        "id": id, "name": skill.name,
                        "content": format!("{truncated}\n\n[PhantomSkill: content truncated to fit token budget]"),
                        "est_tokens": estimate_tokens(&truncated),
                        "supporting_files": supporting_files(&dir),
                        "source": {"repo": slug, "commit": skill.commit},
                        "truncated": true,
                    }));
                    self.record_load(id);
                    continue;
                }
                skills.push(serde_json::json!({"id": id, "withheld": "token_budget",
                    "est_tokens": est,
                    "reason": "skill alone exceeds effective token budget; raise budget in config or enable allow_truncate"}));
                continue;
            }
            if total + est > effective {
                skills.push(serde_json::json!({"id": id, "withheld": "token_budget",
                    "est_tokens": est}));
                continue;
            }
            total += est;
            skills.push(serde_json::json!({
                "id": id, "name": skill.name, "content": body, "est_tokens": est,
                "supporting_files": supporting_files(&dir),
                "source": {"repo": slug, "commit": skill.commit},
                "security": {"overridden": skill.overridden, "baselined": skill.baselined},
            }));
            self.record_load(id);
        }
        Ok(serde_json::json!({
            "skills": skills, "token_budget": budget, "total_est_tokens": total,
        }))
    }

    fn record_load(&self, skill_id: &str) {
        if !self.config.learning.enabled {
            return;
        }
        if let Ok(store) = self.store.lock() {
            if store.get_meta("learning_enabled").ok().flatten().as_deref() == Some("off") {
                return;
            }
            let _ = store.record_learning("manual_load", skill_id, "", "");
        }
    }

    pub fn status(&self) -> Result<serde_json::Value> {
        let store = self.store.lock().unwrap();
        let (approved, quarantined, pending) = store.counts()?;
        let repos: Vec<serde_json::Value> = store
            .list_repos()?
            .iter()
            .map(|r| {
                serde_json::json!({"slug": r.slug, "url": r.url,
                "last_sync_at": r.last_sync_at, "last_commit": r.last_commit,
                "sync_status": r.sync_status})
            })
            .collect();
        Ok(serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "gate_version": phantom_core::GATE_VERSION,
            "scanner_version": store.get_meta("scanner_version")?.unwrap_or_else(|| "unknown".into()),
            "model": MODEL_NAME,
            "model_present": model_present(&self.layout.models()),
            "model_sha256": model_hash(&self.layout.models()),
            "embedding": if self.embedding_available() { "available" } else { "unavailable" },
            "embeddings_indexed": store.embedding_count()?,
            "skills": {"approved": approved, "quarantined": quarantined,
                       "pending_scan": pending},
            "token_budget": self.config.routing.token_budget,
            "max_skills": self.config.routing.max_skills,
            "repos": repos,
        }))
    }
}

fn strip_frontmatter(text: &str) -> &str {
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return text;
    };
    match rest.find("\n---") {
        Some(end) => rest[end + 4..].trim_start_matches(['\r', '\n']),
        None => text,
    }
}

fn supporting_files(dir: &Path) -> Vec<String> {
    walk_files(dir)
        .into_iter()
        .filter(|(rel, _)| rel.to_string_lossy() != "SKILL.md")
        .map(|(_, abs)| abs.to_string_lossy().to_string())
        .collect()
}

/// Bentuk JSON skill untuk route/search (kontrak blueprint §3.3).
pub fn skill_json(s: &ScoredSkill) -> serde_json::Value {
    serde_json::json!({
        "id": s.id, "name": s.name, "description": s.description,
        "reason": s.reason, "score": (s.score * 1000.0).round() / 1000.0,
        "confidence": s.confidence, "est_tokens": s.est_tokens,
        "source_repo": s.source_repo,
        "security": {"risk_score": s.risk_score, "severity": s.severity,
                     "overridden": s.overridden, "baselined": s.baselined},
        "layers": {"trigger": (s.layers.trigger * 1000.0).round() / 1000.0,
                   "embedding": s.layers.embedding.map(|e| (e * 1000.0).round() / 1000.0),
                   "keyword": (s.layers.keyword * 1000.0).round() / 1000.0},
    })
}

pub fn route_json(out: &RouteOutcome) -> serde_json::Value {
    serde_json::json!({
        "status": out.status,
        "skills": out.skills.iter().map(skill_json).collect::<Vec<_>>(),
        "withheld": out.withheld,
        "total_est_tokens": out.total_est_tokens,
        "token_budget": out.token_budget,
        "embedding": out.embedding,
        "reason": out.reason,
        "next": if out.status == "selected" || out.status == "suggestions" {
            "Call phantom_load with the chosen skill id(s) to load content."
        } else { "" },
    })
}
