//! Lapisan aplikasi bersama CLI + MCP: indeks, route, load, search, status.
//! Hanya skill approved (atau karantina dengan override manusia aktif)
//! yang pernah keluar dari sini. Quarantined skills tidak pernah dimuat.
use phantomskill_core::{
    estimate_tokens, hash_dir, sha256_hex, walk_files, Config, Layout, Result,
};
use phantomskill_embed::{model_hash, model_present, Embedder, MODEL_NAME};
use phantomskill_route::{
    derive_tags, derive_triggers, detect_profile, embedding_task_text, expand_task_tokens,
    route as route_match, search as search_match, Candidate, ProjectProfile, RouteOutcome,
    RouteRequest, ScoredSkill,
};
use phantomskill_store::{rfc3339_to_epoch, RouteEvent, Store};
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
        let layout = Layout::new(phantomskill_core::resolve_data_dir(data_dir));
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
                    Err(err) => eprintln!("[phantomskill] embedding unavailable: {err}"),
                }
            }
        }
        slot
    }

    pub fn embedding_available(&self) -> bool {
        self.config.embedding.enabled && model_present(&self.layout.models())
    }

    /// fully_verified per skill dari data nyata tersimpan (P1-E):
    /// pindai terakhir untuk content_hash saat ini berverdict pass DAN
    /// osv_mode saat pindai "online", atau "local-snapshot" dengan
    /// snapshot yang masih segar sekarang. Umur snapshot saat pindai
    /// tidak tersimpan di DB, jadi kesegaran snapshot dinilai saat ini
    /// (sama seperti inspect); osv_mode "local-fallback"
    /// (vuln_check=not_run) dan pindai hilang/basi tidak pernah
    /// fully_verified.
    fn skill_fully_verified(
        &self,
        skill: &phantomskill_store::Skill,
        latest: &std::collections::BTreeMap<String, (String, String, String)>,
    ) -> bool {
        let Some((hash, verdict, osv_mode)) = latest.get(&skill.id) else {
            return false;
        };
        if hash != &skill.content_hash || verdict != "pass" {
            return false;
        }
        match osv_mode.as_str() {
            "online" => true,
            "local-snapshot" => phantomskill_core::osv::osv_state(
                &self.layout.osv(),
                false,
                self.config.security.osv_max_age_days,
            )
            .check
            .fully_verified(),
            _ => false,
        }
    }

    /// Kebijakan routable (P1-E). Default (require_fully_verified=false):
    /// perilaku lama — approved routable walau vuln_check=not_run.
    /// Bila policy on: approved harus fully_verified. Skill karantina
    /// dengan override manusia aktif tetap routable di kedua mode:
    /// override adalah keputusan manusia eksplisit beralasan dan
    /// audit-logged yang memang mengesampingkan gerbang; policy ini
    /// tidak membatalkannya diam-diam (tetap ditandai overridden).
    fn routable(
        &self,
        skill: &phantomskill_store::Skill,
        latest: &std::collections::BTreeMap<String, (String, String, String)>,
    ) -> bool {
        if skill.status == "quarantined" && skill.overridden {
            return true;
        }
        if skill.status != "approved" {
            return false;
        }
        !self.config.security.require_fully_verified || self.skill_fully_verified(skill, latest)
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
        let all_negative = store.all_skill_negative_triggers()?;
        let all_embeddings = store.all_embeddings(MODEL_NAME)?;
        let all_risk = store.all_latest_scan_risk()?;
        let all_verification = store.all_latest_scan_verification()?;
        let mut out = Vec::new();
        for s in store.list_skills(None, None)? {
            if !self.routable(&s, &all_verification) {
                continue;
            }
            let (slug, url) = repos.get(&s.repo_id).cloned().unwrap_or_default();
            let (risk, severity) = all_risk.get(&s.id).cloned().unwrap_or((None, None));
            let tags = all_tags.get(&s.id).cloned().unwrap_or_default();
            let triggers = all_triggers.get(&s.id).cloned().unwrap_or_default();
            let caps = all_caps.get(&s.id).cloned().unwrap_or_default();
            // Negative: frontmatter tersimpan + override config lokal
            // (config dibaca segar tiap route, tidak dipersist agar
            // penghapusan di config langsung berlaku).
            let mut negative = all_negative.get(&s.id).cloned().unwrap_or_default();
            if let Some(entries) = self.config.routing.negative.get(&s.id) {
                for e in entries {
                    let norm = e
                        .to_lowercase()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    if !norm.is_empty() && !negative.contains(&norm) {
                        negative.push(norm);
                    }
                }
            }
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
                negative_triggers: negative,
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
            let have_negative = store.all_skill_negative_triggers()?;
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
                            caps =
                                phantomskill_index::extract_capabilities(strip_frontmatter(&raw));
                            if !caps.is_empty() {
                                store.set_skill_capabilities(&c.id, &caps)?;
                            }
                        }
                    }
                    // Backfill negative triggers frontmatter untuk instalasi
                    // lama (sync baru mengisinya langsung; pola caps di atas).
                    if !have_negative.contains_key(&c.id) {
                        let slug = store.repo_slug_of(skill.repo_id)?.unwrap_or_default();
                        let md = self
                            .layout
                            .repos()
                            .join(&slug)
                            .join(&skill.commit)
                            .join(&skill.rel_path)
                            .join("SKILL.md");
                        if let Ok(raw) = std::fs::read_to_string(&md) {
                            let neg = phantomskill_index::parse_negative_triggers(&raw);
                            if !neg.is_empty() {
                                store.set_skill_negative_triggers(&c.id, &neg, "frontmatter")?;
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
                route_id: None,
                status: "not_initialized".into(), skills: Vec::new(), top_candidates: Vec::new(), withheld: Vec::new(),
                total_est_tokens: 0,
                token_budget: token_budget.unwrap_or(self.config.routing.token_budget),
                embedding: "unavailable".into(),
                reason: "PhantomSkill is not set up yet; run `phantomskill init` then `phantomskill sync` in a terminal".into(),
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
        let outcome = route_match(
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
        );
        Ok(self.finish_route(outcome, task, context_hint))
    }

    fn learning_on(&self, store: &Store) -> bool {
        self.config.learning.enabled
            && store.get_meta("learning_enabled").ok().flatten().as_deref() != Some("off")
    }

    /// Lampirkan route_id acak 128-bit hex + catat route_events (tanpa teks
    /// tugas mentah, hanya hash token) bila learning aktif; pangkas retensi.
    /// Kegagalan pencatatan tidak menggagalkan route (learning = bantu).
    fn finish_route(
        &self,
        mut out: RouteOutcome,
        task: &str,
        context_hint: Option<&str>,
    ) -> RouteOutcome {
        if !matches!(out.status.as_str(), "selected" | "suggestions" | "no_match") {
            return out;
        }
        let route_id = new_route_id();
        out.route_id = Some(route_id.clone());
        if let Ok(store) = self.store.lock() {
            if self.learning_on(&store) {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                let text = match context_hint {
                    Some(h) if !h.trim().is_empty() => format!("{task} {h}"),
                    _ => task.to_string(),
                };
                let hashes: Vec<String> = expand_task_tokens(&text)
                    .iter()
                    .map(|tok| sha256_hex(tok.as_bytes()))
                    .collect();
                let ev = RouteEvent {
                    route_id,
                    created_at: phantomskill_core::rfc3339_from_epoch(now),
                    status: out.status.clone(),
                    skills: out.skills.iter().map(|s| (s.id.clone(), s.score)).collect(),
                    task_token_hashes: hashes,
                };
                if let Err(e) = store.prune_route_events(now) {
                    eprintln!("[phantomskill] pruning route_events failed: {e}");
                }
                if let Err(e) = store.record_route_event(&ev) {
                    eprintln!("[phantomskill] recording route_event failed: {e}");
                }
            }
        }
        out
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
        route_id: Option<&str>,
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
            let latest = {
                let store = self.store.lock().unwrap();
                store.all_latest_scan_verification()?
            };
            if !self.routable(&skill, &latest) {
                let error = if skill.status == "approved"
                    && self.config.security.require_fully_verified
                {
                    "skill is approved but not fully_verified (vuln_check was not online/fresh-snapshot at scan time) and security.require_fully_verified=true; refresh the OSV snapshot or enable osv_lookup and re-sync, or set require_fully_verified=false"
                } else {
                    "skill is quarantined and cannot be loaded"
                };
                skills.push(serde_json::json!({"id": id, "error": error}));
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
                    self.record_load_attributed(id, route_id);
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
            self.record_load_attributed(id, route_id);
        }
        Ok(serde_json::json!({
            "skills": skills, "token_budget": budget, "total_est_tokens": total,
        }))
    }

    /// Catat load dengan atribusi route (spec §4.2): skill di hasil route
    /// dalam jendela atribusi -> selected_accepted/suggestion_chosen;
    /// selain itu (tanpa route_id, kedaluwarsa, skill di luar hasil,
    /// jendela 0) -> manual_load. Klien lama tanpa route_id tetap jalan.
    fn record_load_attributed(&self, skill_id: &str, route_id: Option<&str>) {
        if !self.config.learning.enabled {
            return;
        }
        if let Ok(store) = self.store.lock() {
            if !self.learning_on(&store) {
                return;
            }
            let mut event = "manual_load";
            let mut stored_route: Option<&str> = None;
            let window = self.config.learning.attribution_window_mins;
            if let Some(rid) =
                route_id.filter(|r| r.len() == 32 && r.chars().all(|c| c.is_ascii_hexdigit()))
            {
                if let Ok(Some(ev)) = store.get_route_event(rid) {
                    stored_route = Some(rid);
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0);
                    let age = now - rfc3339_to_epoch(&ev.created_at);
                    let in_window =
                        window > 0 && age >= 0 && age <= (window as i64).saturating_mul(60);
                    if in_window && ev.skills.iter().any(|(id, _)| id == skill_id) {
                        event = match ev.status.as_str() {
                            "selected" => "selected_accepted",
                            "suggestions" => "suggestion_chosen",
                            _ => "manual_load",
                        };
                    }
                }
            }
            let _ = store.record_learning(event, skill_id, "", "", stored_route);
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
        // Bootstrap honesty for directory/MCPB installs: a fresh bundle
        // serves status but cannot route until init+sync+index ran in a
        // terminal. Say so in-band instead of returning empty routes.
        let model_ok = model_present(&self.layout.models());
        let ready = model_ok && approved > 0;
        let mut next_steps: Vec<&str> = Vec::new();
        if !model_ok {
            next_steps.push("Run `phantomskill init --profile developer` in a terminal (downloads the scanner, model, and baselines, SHA-256-verified).");
        }
        if approved == 0 {
            next_steps.push("Run `phantomskill sync` (first sync scans every skill; expect 10-25 minutes for the starter set), then `phantomskill index`.");
        }
        Ok(serde_json::json!({
            "setup": {"ready": ready, "next_steps": next_steps},
            "version": env!("CARGO_PKG_VERSION"),
            "gate_version": phantomskill_core::GATE_VERSION,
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
            "require_fully_verified": self.config.security.require_fully_verified,
            "vuln_check": phantomskill_core::osv::osv_state(
                &self.layout.osv(),
                self.config.security.osv_lookup,
                self.config.security.osv_max_age_days,
            ).check.label(),
        }))
    }
}

/// route_id acak 128-bit hex, lokal saja. Entropi dari RandomState std
/// (kunci acak OS per instans) + waktu/pid/counter, di-hash SHA-256.
fn new_route_id() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut seed = Vec::new();
    for _ in 0..2 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(COUNTER.fetch_add(1, Ordering::SeqCst));
        seed.extend_from_slice(&h.finish().to_le_bytes());
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    seed.extend_from_slice(&nanos.to_le_bytes());
    seed.extend_from_slice(&std::process::id().to_le_bytes());
    sha256_hex(&seed)[..32].to_string()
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
                   "keyword": (s.layers.keyword * 1000.0).round() / 1000.0,
                   "negative": (s.layers.negative * 1000.0).round() / 1000.0},
    })
}

pub fn route_json(out: &RouteOutcome) -> serde_json::Value {
    serde_json::json!({
        "route_id": out.route_id,
        "status": out.status,
        "skills": out.skills.iter().map(skill_json).collect::<Vec<_>>(),
        "top_candidates": out.top_candidates.iter().map(skill_json).collect::<Vec<_>>(),
        "withheld": out.withheld,
        "total_est_tokens": out.total_est_tokens,
        "token_budget": out.token_budget,
        "embedding": out.embedding,
        "reason": out.reason,
        "next": if out.status == "selected" || out.status == "suggestions" {
            "Call phantom_load with the chosen skill id(s) and this route_id to load content."
        } else { "" },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_service(tag: &str) -> (PhantomService, PathBuf) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "phantom-svc-{}-{}-{}",
            tag,
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let svc = PhantomService::open(Some(&dir)).unwrap();
        (svc, dir)
    }

    /// Pasang skill approved (atau status lain) lengkap dengan file cache.
    fn add_skill(svc: &PhantomService, name: &str, desc: &str, status: &str) -> String {
        let id = format!("acme-skills/{name}");
        let rel = format!("skills/{name}");
        let dir = svc
            .layout
            .repos()
            .join("acme-skills")
            .join("abc123")
            .join(&rel);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: {desc}\n---\n# {name}\nIsi skill {name}.\n"),
        )
        .unwrap();
        let hash = hash_dir(&dir).unwrap();
        let store = svc.store.lock().unwrap();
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
                &id,
                repo.id,
                name,
                desc,
                &rel,
                &hash,
                "abc123",
                100,
                false,
                false,
                "{}",
                status,
                &[name.to_string()],
                &[name.replace('-', " ")],
            )
            .unwrap();
        id
    }

    fn counts(svc: &PhantomService) -> std::collections::BTreeMap<String, i64> {
        svc.store.lock().unwrap().learning_event_counts().unwrap()
    }

    #[test]
    fn route_load_attribution_selected_manual_expired_suggestion() {
        let (svc, dir) = tmp_service("attr");
        let pdf = add_skill(
            &svc,
            "pdf",
            "Create edit merge split PDF documents",
            "approved",
        );
        // Route nyata -> route_id 32 hex, tersimpan tanpa teks mentah.
        let out = svc
            .route("merge pdf documents", None, None, None, None)
            .unwrap();
        assert_eq!(out.status, "selected");
        let rid = out.route_id.clone().expect("route_id ada");
        assert_eq!(rid.len(), 32);
        assert!(rid.chars().all(|c| c.is_ascii_hexdigit()));
        {
            let store = svc.store.lock().unwrap();
            let ev = store.get_route_event(&rid).unwrap().unwrap();
            assert_eq!(ev.status, "selected");
            assert!(ev.skills.iter().any(|(id, _)| id == &pdf));
            assert!(!ev.task_token_hashes.is_empty());
            assert!(ev.task_token_hashes.iter().all(|h| h.len() == 64));
        }
        let json = route_json(&out);
        assert_eq!(json["route_id"], rid);
        // Load dengan route_id dalam jendela -> selected_accepted.
        let loaded = svc
            .load(std::slice::from_ref(&pdf), None, Some(&rid))
            .unwrap();
        assert!(loaded["skills"][0]["content"].is_string());
        assert_eq!(counts(&svc)["selected_accepted"], 1);
        // Klien lama tanpa route_id -> manual_load, tetap jalan.
        svc.load(std::slice::from_ref(&pdf), None, None).unwrap();
        assert_eq!(counts(&svc)["manual_load"], 1);
        // Suggestion: route_event suggestions segar -> suggestion_chosen.
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        {
            let store = svc.store.lock().unwrap();
            store
                .record_route_event(&RouteEvent {
                    route_id: "a".repeat(32),
                    created_at: phantomskill_core::rfc3339_from_epoch(now),
                    status: "suggestions".into(),
                    skills: vec![(pdf.clone(), 0.5)],
                    task_token_hashes: vec![],
                })
                .unwrap();
            // Kedaluwarsa: 31 menit lalu, jendela default 30.
            store
                .record_route_event(&RouteEvent {
                    route_id: "b".repeat(32),
                    created_at: phantomskill_core::rfc3339_from_epoch(now - 31 * 60),
                    status: "selected".into(),
                    skills: vec![(pdf.clone(), 0.9)],
                    task_token_hashes: vec![],
                })
                .unwrap();
        }
        svc.load(std::slice::from_ref(&pdf), None, Some(&"a".repeat(32)))
            .unwrap();
        assert_eq!(counts(&svc)["suggestion_chosen"], 1);
        svc.load(std::slice::from_ref(&pdf), None, Some(&"b".repeat(32)))
            .unwrap();
        assert_eq!(counts(&svc)["manual_load"], 2, "kedaluwarsa = manual");
        // route_id tak dikenal -> manual.
        svc.load(std::slice::from_ref(&pdf), None, Some(&"c".repeat(32)))
            .unwrap();
        assert_eq!(counts(&svc)["manual_load"], 3);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn learning_off_clears_route_events_and_stops_recording() {
        let (mut svc, dir) = tmp_service("off");
        let pdf = add_skill(
            &svc,
            "pdf",
            "Create edit merge split PDF documents",
            "approved",
        );
        let out = svc
            .route("merge pdf documents", None, None, None, None)
            .unwrap();
        assert!(out.route_id.is_some());
        assert_eq!(svc.store.lock().unwrap().route_event_count().unwrap(), 1);
        // learning off (jalur CLI): meta off + clear menghapus keduanya.
        {
            let store = svc.store.lock().unwrap();
            store.set_meta("learning_enabled", "off").unwrap();
            store.clear_learning().unwrap();
            assert_eq!(store.route_event_count().unwrap(), 0);
        }
        // Route saat off: route_id tetap dikembalikan, tidak dicatat.
        let out = svc
            .route("merge pdf documents", None, None, None, None)
            .unwrap();
        assert!(out.route_id.is_some());
        assert_eq!(svc.store.lock().unwrap().route_event_count().unwrap(), 0);
        // Load saat off: tidak ada event.
        svc.load(std::slice::from_ref(&pdf), None, out.route_id.as_deref())
            .unwrap();
        assert!(counts(&svc).is_empty());
        // Config learning.enabled=false juga tidak mencatat route.
        svc.config.learning.enabled = false;
        svc.store
            .lock()
            .unwrap()
            .set_meta("learning_enabled", "on")
            .unwrap();
        svc.route("merge pdf documents", None, None, None, None)
            .unwrap();
        assert_eq!(svc.store.lock().unwrap().route_event_count().unwrap(), 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn negative_frontmatter_and_config_override_in_candidates() {
        let (mut svc, dir) = tmp_service("neg");
        let pdf = add_skill(
            &svc,
            "pdf",
            "Create edit merge split PDF documents",
            "approved",
        );
        let _sheet = add_skill(
            &svc,
            "spreadsheet",
            "Spreadsheet excel csv tables formulas",
            "approved",
        );
        // Frontmatter tersimpan (jalur sync) + override config.
        svc.store
            .lock()
            .unwrap()
            .set_skill_negative_triggers(&pdf, &["spreadsheet".into()], "frontmatter")
            .unwrap();
        svc.config
            .routing
            .negative
            .insert(pdf.clone(), vec!["Excel".into()]);
        let out = svc
            .route(
                "merge pdf documents spreadsheet excel",
                None,
                None,
                None,
                None,
            )
            .unwrap();
        let pdf_hit = out.skills.iter().find(|s| s.id == pdf);
        if let Some(hit) = pdf_hit {
            assert!(
                (hit.layers.negative + 0.24).abs() < 1e-9,
                "negative={}",
                hit.layers.negative
            );
            assert!(hit.reason.contains("negative trigger"));
            let json = skill_json(hit);
            assert_eq!(json["layers"]["negative"], -0.24);
        } else {
            // Penalti menjatuhkan pdf dari hasil: juga sah (ambang), tapi
            // kandidat harus membawa kedua sumber negative.
            let cands = svc.approved_candidates().unwrap();
            let c = cands.iter().find(|c| c.id == pdf).unwrap();
            assert!(c.negative_triggers.contains(&"spreadsheet".to_string()));
            assert!(c.negative_triggers.contains(&"excel".to_string()));
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    fn add_scan(svc: &PhantomService, id: &str, verdict: &str, osv_mode: &str) {
        let hash = svc
            .store
            .lock()
            .unwrap()
            .get_skill(id)
            .unwrap()
            .unwrap()
            .content_hash;
        svc.store
            .lock()
            .unwrap()
            .insert_scan(&phantomskill_store::ScanRecord {
                skill_id: id.into(),
                content_hash: hash,
                scanner_version: "test".into(),
                gate_version: phantomskill_core::GATE_VERSION.into(),
                risk_score: Some(0),
                severity: Some("LOW".into()),
                recommendation: Some("SAFE".into()),
                max_issue_severity: Some("NONE".into()),
                analysis_completeness: Some("complete".into()),
                osv_mode: osv_mode.into(),
                baseline_id: None,
                baseline_hash: None,
                phantom_findings_json: "[]".into(),
                findings_json: "[]".into(),
                report_path: None,
                duration_ms: Some(1),
                scanned_at: String::new(),
                verdict: verdict.into(),
                verdict_reasons_json: "[]".into(),
            })
            .unwrap();
    }

    #[test]
    fn require_fully_verified_policy_default_off_and_on() {
        let (mut svc, dir) = tmp_service("fv");
        // Approved tapi vuln_check=not_run (osv_mode local-fallback).
        let pdf = add_skill(
            &svc,
            "pdf",
            "Create edit merge split PDF documents",
            "approved",
        );
        add_scan(&svc, &pdf, "pass", "local-fallback");
        // Default: routable + loadable (perilaku lama dipertahankan).
        assert!(!svc.config.security.require_fully_verified);
        assert!(svc
            .approved_candidates()
            .unwrap()
            .iter()
            .any(|c| c.id == pdf));
        assert!(
            svc.load(std::slice::from_ref(&pdf), None, None).unwrap()["skills"][0]["content"]
                .is_string()
        );
        // Policy on: tidak routable, load ditolak dengan alasan policy.
        svc.config.security.require_fully_verified = true;
        assert!(svc
            .approved_candidates()
            .unwrap()
            .iter()
            .all(|c| c.id != pdf));
        let loaded = svc.load(std::slice::from_ref(&pdf), None, None).unwrap();
        assert!(loaded["skills"][0]["error"]
            .as_str()
            .unwrap()
            .contains("require_fully_verified"));
        assert!(loaded["skills"][0].get("content").is_none());
        // Pindai ulang dengan vuln_check online: fully_verified, routable.
        add_scan(&svc, &pdf, "pass", "online");
        assert!(svc
            .approved_candidates()
            .unwrap()
            .iter()
            .any(|c| c.id == pdf));
        assert!(
            svc.load(std::slice::from_ref(&pdf), None, None).unwrap()["skills"][0]["content"]
                .is_string()
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn human_override_still_routable_under_fully_verified_policy() {
        let (mut svc, dir) = tmp_service("fv-override");
        let bad = add_skill(
            &svc,
            "pdf",
            "Create edit merge split PDF documents",
            "quarantined",
        );
        add_scan(&svc, &bad, "quarantine", "local-fallback");
        // Tanpa override: tidak routable di mode apa pun.
        svc.config.security.require_fully_verified = true;
        assert!(svc
            .approved_candidates()
            .unwrap()
            .iter()
            .all(|c| c.id != bad));
        // Override manusia (reason + audit) mengesampingkan policy,
        // tetap ditandai overridden.
        let hash = svc
            .store
            .lock()
            .unwrap()
            .get_skill(&bad)
            .unwrap()
            .unwrap()
            .content_hash;
        svc.store
            .lock()
            .unwrap()
            .add_override(&bad, &hash, "reviewed manually for test")
            .unwrap();
        let cands = svc.approved_candidates().unwrap();
        let c = cands
            .iter()
            .find(|c| c.id == bad)
            .expect("override routable");
        assert!(c.overridden);
        assert!(
            svc.load(std::slice::from_ref(&bad), None, None).unwrap()["skills"][0]["content"]
                .is_string()
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn quarantined_never_routed_or_loaded() {
        let (svc, dir) = tmp_service("quar");
        let bad = add_skill(
            &svc,
            "pdf",
            "Create edit merge split PDF documents",
            "quarantined",
        );
        let out = svc
            .route("merge pdf documents", None, None, None, None)
            .unwrap();
        assert!(out.skills.iter().all(|s| s.id != bad));
        let loaded = svc.load(std::slice::from_ref(&bad), None, None).unwrap();
        assert!(loaded["skills"][0]["error"].is_string());
        assert!(counts(&svc).is_empty(), "karantina tidak mencatat learning");
        std::fs::remove_dir_all(&dir).ok();
    }
}
