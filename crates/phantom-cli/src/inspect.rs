//! `phantomskill inspect <skill_id>` (spec v0.2.0 §3.1): tampilan
//! keputusan manusia atas skill terindeks. Membaca DB + baseline lokal +
//! file cache; tidak memindai ulang, tidak mengubah state, tanpa jaringan.
//! Exit: 0 lolos (approved / override aktif), 2 karantina, 1 tidak
//! ditemukan/galat.
use crate::{print_json, Ctx};
use phantomskill_core::{hash_dir, Result};
use phantomskill_security::{classify_findings, ClassifiedFinding, Finding};
use serde::Serialize;
use std::path::{Component, Path, PathBuf};

/// Batas ukuran file untuk cuplikan baris (spec §3.1: > 512 KB ditolak).
const MAX_SNIPPET_FILE_BYTES: u64 = 512 * 1024;
/// Baris cuplikan dipotong pada 300 char (spec §3.1).
const MAX_SNIPPET_LINE_CHARS: usize = 300;

#[derive(Debug, Serialize)]
pub struct SnippetLine {
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct InspectFinding {
    pub rule: String,
    pub category: String,
    pub severity: String,
    pub file: Option<String>,
    pub line: Option<usize>,
    pub message: String,
    pub hard: bool,
    pub reason: String,
    pub source: String,
    pub location_reported: bool,
    pub snippet: Option<Vec<SnippetLine>>,
}

#[derive(Debug, Serialize)]
pub struct Guidance {
    pub kind: String,
    pub text: String,
}

/// Panduan keputusan deterministik 4 cabang (spec §3.1), bukan nasihat LLM.
/// `hard` di sini = temuan keras selain ketidaklengkapan murni, yang punya
/// cabangnya sendiri.
pub fn guidance(
    skill_id: &str,
    verdict: Option<&str>,
    findings: &[ClassifiedFinding],
    baseline_installed: bool,
    scan_reasons: &[String],
) -> Guidance {
    // Kegagalan pemindai/path (mis. data-dir di balik symlink) bukan
    // temuan keamanan: jangan pernah menyarankan override untuk ini.
    let scanner_reason = scan_reasons.iter().find(|r| {
        let l = r.to_lowercase();
        l.contains("scan report is unreadable") || l.contains("symlink")
    });
    if findings.iter().any(|f| f.rule == "SCANNER-ERROR") || scanner_reason.is_some() {
        return Guidance {
            kind: "scanner_error".into(),
            text: format!(
                "The scanner produced no report for this skill{} — this is a \
                 scanner/path failure (check the data directory path, including \
                 any symlink pointing to it, and the scanner bundle), not a \
                 security finding. Fix the path/scanner and re-run \
                 `phantomskill sync`; do not override or baseline this.",
                scanner_reason.map(|r| format!(": {r}")).unwrap_or_default()
            ),
        };
    }
    let has_hard = findings
        .iter()
        .any(|f| f.hard && f.rule != "INCOMPLETE-ANALYSIS");
    let incomplete = verdict.is_none()
        || findings
            .iter()
            .any(|f| f.rule == "INCOMPLETE-ANALYSIS" && f.hard);
    if has_hard {
        Guidance {
            kind: "hard".into(),
            text: format!(
                "A baseline cannot suppress hard findings. Options: do not use \
                 this skill, or use a human override with a written reason \
                 (`phantomskill override {skill_id} --reason \"...\"`) after \
                 reading the snippets above."
            ),
        }
    } else if incomplete {
        Guidance {
            kind: "incomplete".into(),
            text: "Hold: complete the analysis / review-marker baseline; do not \
                   override just because the score is 0. Re-scan with \
                   `phantomskill sync` if there is no verdict for the current hash yet."
                .into(),
        }
    } else if verdict == Some("pass") {
        Guidance {
            kind: "pass".into(),
            text: "No action needed; the skill may be routed.".into(),
        }
    } else if baseline_installed {
        // Baseline sudah terpasang dan cocok hash, tapi gerbang tetap
        // mengarantina (mis. rekomendasi CAUTION lunak): memasang
        // baseline lagi tidak mengubah apa pun.
        Guidance {
            kind: "baseline_exhausted".into(),
            text: format!(
                "A curated baseline is already installed for this exact \
                 content and the gate still quarantines the skill, so \
                 installing another baseline will not help. Honest options: \
                 wait for an updated baseline/release, use a human override \
                 with a written reason (`phantomskill override {skill_id} \
                 --reason \"...\"`) after reading the findings above, or do \
                 not use this skill."
            ),
        }
    } else {
        Guidance {
            kind: "soft_baseline".into(),
            text: "Worth considering for a narrow curated baseline \
                   (rule+path+message as narrow as possible, reason+file:line evidence \
                   required), then re-scan."
                .into(),
        }
    }
}

/// Cuplikan ±2 baris yang aman dari folder skill di cache. Menolak path
/// absolut/`..`, symlink (atau komponen symlink) yang keluar folder skill,
/// file > 512 KB, dan baris di luar isi file. None = cuplikan ditahan.
pub fn safe_snippet(skill_dir: &Path, file: &str, line: usize) -> Option<Vec<SnippetLine>> {
    if line == 0 || file.is_empty() {
        return None;
    }
    let rel = Path::new(file);
    let mut clean = PathBuf::new();
    for c in rel.components() {
        match c {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            // ParentDir / RootDir / Prefix: keluar folder skill, tolak.
            _ => return None,
        }
    }
    if clean.as_os_str().is_empty() {
        return None;
    }
    let base = skill_dir.canonicalize().ok()?;
    let target = base.join(&clean).canonicalize().ok()?;
    if !target.starts_with(&base) {
        return None; // symlink keluar folder skill
    }
    let md = std::fs::metadata(&target).ok()?;
    if !md.is_file() || md.len() > MAX_SNIPPET_FILE_BYTES {
        return None;
    }
    let text = String::from_utf8_lossy(&std::fs::read(&target).ok()?).into_owned();
    let lines: Vec<&str> = text.lines().collect();
    if line > lines.len() {
        return None; // baris hilang / di luar file
    }
    let start = line.saturating_sub(2).max(1);
    let end = (line + 2).min(lines.len());
    Some(
        (start..=end)
            .map(|n| SnippetLine {
                line: n,
                text: truncate_chars(lines[n - 1], MAX_SNIPPET_LINE_CHARS),
            })
            .collect(),
    )
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max).collect();
        format!("{cut}…")
    }
}

fn baseline_info(ctx: &Ctx, skill_id: &str, content_hash: &str) -> serde_json::Value {
    let dir = ctx.layout.baselines().join(skill_id.replace('/', "__"));
    let meta: Option<serde_json::Value> = std::fs::read_to_string(dir.join("meta.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    match meta {
        None => serde_json::json!({"present": false}),
        Some(m) => {
            let bound = m.get("content_hash").and_then(|v| v.as_str());
            serde_json::json!({
                "present": true,
                "file_present": dir.join("baseline.yaml").is_file(),
                // Meta lama tanpa origin = baseline pengguna (fail-safe).
                "origin": m.get("origin").and_then(|v| v.as_str()).unwrap_or("user"),
                "content_hash": bound,
                "hash_matches": bound == Some(content_hash),
                "expired": bound != Some(content_hash),
                "reason": m.get("reason"),
                "reviewer": m.get("reviewer"),
                "reviewed_at": m.get("reviewed_at"),
                "commit": m.get("commit"),
                "baseline_hash": m.get("baseline_hash"),
                "package_version": m.get("package_version"),
            })
        }
    }
}

pub fn run_inspect(ctx: &Ctx, skill_id: &str, json: bool) -> Result<i32> {
    let Some(skill) = ctx.store.get_skill(skill_id)? else {
        if json {
            print_json(&serde_json::json!({
                "schema": "inspect/1",
                "error": format!("skill {skill_id} not found"),
                "skill_id": skill_id,
            }));
        } else {
            eprintln!("skill {skill_id} not found");
        }
        return Ok(1);
    };
    let repo = ctx
        .store
        .list_repos()?
        .into_iter()
        .find(|r| r.id == skill.repo_id);
    let repo_slug = repo.as_ref().map(|r| r.slug.clone());
    let skill_dir = repo_slug.as_ref().map(|slug| {
        ctx.layout
            .repos()
            .join(slug)
            .join(&skill.commit)
            .join(&skill.rel_path)
    });
    let cache_hash = skill_dir
        .as_ref()
        .filter(|d| d.is_dir())
        .and_then(|d| hash_dir(d).ok());
    let cache_matches = cache_hash.as_deref() == Some(skill.content_hash.as_str());
    let cache_warning = if cache_matches {
        None
    } else {
        Some("cache changed / missing, run sync; snippets withheld")
    };

    let record = ctx.store.latest_scan_record(skill_id)?;
    // Verdict hanya berlaku untuk content_hash saat ini (spec §3.1).
    let current = record
        .as_ref()
        .filter(|r| r.content_hash == skill.content_hash);
    let scan_stale = record.is_some() && current.is_none();

    let mut findings: Vec<InspectFinding> = Vec::new();
    let mut classified: Vec<ClassifiedFinding> = Vec::new();
    if let Some(rec) = current {
        let issues: serde_json::Value =
            serde_json::from_str(&rec.findings_json).unwrap_or_else(|_| serde_json::json!([]));
        let phantom: Vec<Finding> =
            serde_json::from_str(&rec.phantom_findings_json).unwrap_or_default();
        // Rekonstruksi laporan minimal dari kolom tersimpan; klasifikasi
        // memakai fungsi yang sama dengan gerbang. Completion tidak
        // tersimpan: baseline_id menandai baseline terpakai saat pindai.
        let report = serde_json::json!({
            "risk_assessment": {
                "score": rec.risk_score,
                "severity": rec.severity,
                "recommendation": rec.recommendation,
                "max_issue_severity": rec.max_issue_severity,
            },
            "issues": issues,
            "analysis_completeness": {"status": rec.analysis_completeness},
        });
        // Skor/rekomendasi hilang (verdict error pemindai) bukan laporan
        // sungguhan: perlakukan sebagai tanpa laporan agar tidak mengarang
        // temuan skor dari default gerbang.
        let has_report = rec.risk_score.is_some() || rec.recommendation.is_some();
        classified = classify_findings(
            if has_report { Some(&report) } else { None },
            &phantom,
            &ctx.config.security,
            rec.baseline_id.is_some(),
            None,
        );
        for f in &classified {
            let snippet = if cache_matches {
                match (&skill_dir, &f.file, f.line) {
                    (Some(dir), Some(file), Some(line)) => safe_snippet(dir, file, line),
                    _ => None,
                }
            } else {
                None
            };
            findings.push(InspectFinding {
                location_reported: f.file.is_some() && f.line.is_some(),
                rule: f.rule.clone(),
                category: f.category.clone(),
                severity: f.severity.clone(),
                file: f.file.clone(),
                line: f.line,
                message: f.message.clone(),
                hard: f.hard,
                reason: f.reason.clone(),
                source: f.source.clone(),
                snippet,
            });
        }
    }

    let baseline = baseline_info(ctx, skill_id, &skill.content_hash);
    let override_rec = ctx.store.latest_override(skill_id)?;
    let override_active = override_rec
        .as_ref()
        .map(|o| o.content_hash == skill.content_hash)
        .unwrap_or(false);
    let override_json = match &override_rec {
        None => serde_json::json!({"present": false, "active": false}),
        Some(o) => serde_json::json!({
            "present": true,
            "active": override_active,
            "expired": !override_active,
            "content_hash": o.content_hash,
            "reason": o.reason,
            "created_at": o.created_at,
        }),
    };

    let verdict = current.map(|r| r.verdict.as_str());
    let scan_reasons: Vec<String> = current
        .and_then(|r| serde_json::from_str(&r.verdict_reasons_json).ok())
        .unwrap_or_default();
    let baseline_installed = baseline["present"].as_bool() == Some(true)
        && baseline["hash_matches"].as_bool() == Some(true)
        && baseline["file_present"].as_bool() == Some(true);
    let guide = guidance(
        skill_id,
        verdict,
        &classified,
        baseline_installed,
        &scan_reasons,
    );
    let exit_code = if skill.status == "approved" || override_active {
        0
    } else {
        2
    };

    let osv_now = ctx.osv_state();
    let vuln_check_of = |r: &phantomskill_store::ScanRecord| -> String {
        match r.osv_mode.as_str() {
            "online" => "online".into(),
            "local-snapshot" => osv_now.check.label(),
            _ => "not_run".into(),
        }
    };
    let scan_json = current.map(|r| {
        serde_json::json!({
            "verdict": r.verdict,
            "risk_score": r.risk_score,
            "severity": r.severity,
            "recommendation": r.recommendation,
            "max_issue_severity": r.max_issue_severity,
            "analysis_completeness": r.analysis_completeness,
            "osv_mode": r.osv_mode,
            "vuln_check": vuln_check_of(r),
            "fully_verified": r.verdict == "pass" && matches!(vuln_check_of(r).as_str(), "online") || (r.verdict == "pass" && vuln_check_of(r).starts_with("snapshot")),
            "scanner_version": r.scanner_version,
            "gate_version": r.gate_version,
            "duration_ms": r.duration_ms,
            "report_path": r.report_path,
            "scanned_at": r.scanned_at,
            "baseline_id": r.baseline_id,
            "baseline_hash": r.baseline_hash,
            "content_hash": r.content_hash,
        })
    });

    if json {
        print_json(&serde_json::json!({
            "schema": "inspect/1",
            "skill": {
                "id": skill.id,
                "status": skill.status,
                "repo": repo_slug,
                "commit": skill.commit,
                "rel_path": skill.rel_path,
                "content_hash": skill.content_hash,
                "est_tokens": skill.est_tokens,
                "has_scripts": skill.has_scripts,
                "overridden": skill.overridden,
                "baselined": skill.baselined,
            },
            "cache": {
                "dir": skill_dir.as_ref().map(|d| d.to_string_lossy().to_string()),
                "hash": cache_hash,
                "matches": cache_matches,
                "warning": cache_warning,
            },
            "scan": scan_json,
            "scan_stale": scan_stale,
            "findings": findings,
            "baseline": baseline,
            "override": override_json,
            "guidance": {"kind": guide.kind, "text": guide.text},
            "exit_code": exit_code,
        }));
        return Ok(exit_code);
    }

    println!("{}  [{}]", skill.id, skill.status);
    println!(
        "repo {} · commit {} · ~{} token",
        repo_slug.as_deref().unwrap_or("?"),
        skill.commit,
        skill.est_tokens
    );
    println!("content_hash {}", skill.content_hash);
    if cache_matches {
        println!("cache matches content_hash");
    } else {
        println!(
            "WARNING: {} (cache hash: {})",
            cache_warning.unwrap_or("cache mismatch"),
            cache_hash.as_deref().unwrap_or("none")
        );
    }
    match current {
        Some(r) => {
            println!(
                "Latest scan: {} · risk {} ({}) · {} · completeness {}",
                r.verdict,
                r.risk_score
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "-".into()),
                r.severity.as_deref().unwrap_or("-"),
                r.recommendation.as_deref().unwrap_or("-"),
                r.analysis_completeness.as_deref().unwrap_or("-"),
            );
            println!(
                "  scanner {} · gate {} · OSV {} · vuln_check {} · duration {} ms · {}",
                r.scanner_version,
                r.gate_version,
                r.osv_mode,
                vuln_check_of(r),
                r.duration_ms
                    .map(|d| d.to_string())
                    .unwrap_or_else(|| "-".into()),
                r.scanned_at
            );
            if let Some(p) = &r.report_path {
                println!("  report: {p}");
            }
        }
        None => {
            if scan_stale {
                println!(
                    "Latest scan is for an old hash (stale); no verdict for the current hash yet."
                );
            } else {
                println!("No scan for this skill yet.");
            }
        }
    }
    for (title, hard) in [("Hard findings", true), ("Non-hard findings", false)] {
        let group: Vec<&InspectFinding> = findings.iter().filter(|f| f.hard == hard).collect();
        if group.is_empty() {
            continue;
        }
        println!("\n{title} ({}):", group.len());
        for f in group {
            let loc = match (&f.file, f.line) {
                (Some(file), Some(line)) => format!("{file}:{line}"),
                (Some(file), None) => format!("{file} (location not reported by scanner)"),
                _ => "location not reported by scanner".to_string(),
            };
            println!(
                "  [{}] {} {} {} — {}",
                if f.hard { "hard" } else { "soft" },
                f.rule,
                f.category,
                f.severity,
                loc
            );
            if !f.message.is_empty() {
                println!("      {}", f.message);
            }
            if f.hard && !f.reason.is_empty() {
                println!("      hard: {}", f.reason);
            }
            if let Some(snippet) = &f.snippet {
                for l in snippet {
                    println!("      {:>4} | {}", l.line, l.text);
                }
            }
        }
    }
    if baseline["present"].as_bool() == Some(true) {
        println!(
            "\nBaseline: present (origin {}, hash {}, reason: {}, reviewer: {}, reviewed: {})",
            baseline["origin"].as_str().unwrap_or("user"),
            if baseline["hash_matches"].as_bool() == Some(true) {
                "matches"
            } else {
                "stale"
            },
            baseline["reason"].as_str().unwrap_or("-"),
            baseline["reviewer"].as_str().unwrap_or("-"),
            baseline["reviewed_at"].as_str().unwrap_or("-"),
        );
    } else {
        println!("\nBaseline: none.");
    }
    if override_rec.is_some() {
        println!(
            "Override: {} (reason: {}, created: {})",
            if override_active {
                "active for the current hash"
            } else {
                "present but stale (hash changed)"
            },
            override_json["reason"].as_str().unwrap_or("-"),
            override_json["created_at"].as_str().unwrap_or("-"),
        );
    } else {
        println!("Override: none.");
    }
    println!("Guidance: {}", guide.text);
    Ok(exit_code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn tmp(label: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "phantomskill-inspect-test-{}-{label}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn finding(rule: &str, hard: bool) -> ClassifiedFinding {
        ClassifiedFinding {
            rule: rule.into(),
            category: "X".into(),
            severity: "HIGH".into(),
            file: None,
            line: None,
            message: String::new(),
            hard,
            reason: String::new(),
            source: "gate".into(),
        }
    }

    #[test]
    fn panduan_empat_cabang() {
        let g = guidance(
            "r/pdf",
            Some("quarantine"),
            &[finding("P2", true)],
            false,
            &[],
        );
        assert_eq!(g.kind, "hard");
        assert!(g.text.contains("phantomskill override r/pdf"));
        let g = guidance(
            "r/pdf",
            Some("quarantine"),
            &[finding("INCOMPLETE-ANALYSIS", true)],
            false,
            &[],
        );
        assert_eq!(g.kind, "incomplete");
        let g = guidance("r/pdf", None, &[], false, &[]);
        assert_eq!(g.kind, "incomplete", "belum ada verdict = tahan");
        let g = guidance(
            "r/pdf",
            Some("quarantine"),
            &[finding("SC4", false)],
            false,
            &[],
        );
        assert_eq!(g.kind, "soft_baseline");
        let g = guidance("r/pdf", Some("pass"), &[finding("SC4", false)], false, &[]);
        assert_eq!(g.kind, "pass");
        // Baseline sudah terpasang + CAUTION lunak: jangan suruh baseline lagi.
        let g = guidance(
            "r/pdf",
            Some("quarantine"),
            &[finding("CAUTION", false)],
            true,
            &[],
        );
        assert_eq!(g.kind, "baseline_exhausted");
        assert!(g.text.contains("already installed"), "{}", g.text);
        assert!(
            g.text.contains("wait for an updated baseline"),
            "{}",
            g.text
        );
        assert!(!g.text.contains("Worth considering"), "{}", g.text);
        // Kegagalan pemindai/symlink: diagnosis path, bukan override.
        let reasons = vec![
            "scan report is unreadable (exit Some(2)): symlink parent rejected;              scanner input path: /data/link/skill"
                .to_string(),
        ];
        let g = guidance(
            "r/pdf",
            Some("quarantine"),
            &[finding("SCANNER-ERROR", true)],
            false,
            &reasons,
        );
        assert_eq!(g.kind, "scanner_error");
        assert!(g.text.contains("symlink"), "{}", g.text);
        assert!(g.text.contains("do not override"), "{}", g.text);
    }

    #[test]
    fn cuplikan_normal_dua_baris() {
        let d = tmp("normal");
        std::fs::write(d.join("SKILL.md"), "satu\ndua\ntiga\nempat\nlima\n").unwrap();
        let s = safe_snippet(&d, "SKILL.md", 3).unwrap();
        assert_eq!(s.len(), 5);
        assert_eq!(s[2].line, 3);
        assert_eq!(s[2].text, "tiga");
        let s = safe_snippet(&d, "SKILL.md", 1).unwrap();
        assert_eq!(s.len(), 3, "tepi atas terpotong");
    }

    #[test]
    fn cuplikan_tolak_traversal_absolut_dan_baris_hilang() {
        let d = tmp("traversal");
        std::fs::write(d.join("SKILL.md"), "isi\n").unwrap();
        assert!(safe_snippet(&d, "../SKILL.md", 1).is_none());
        assert!(safe_snippet(&d, "sub/../../SKILL.md", 1).is_none());
        assert!(safe_snippet(&d, "/etc/passwd", 1).is_none());
        assert!(safe_snippet(&d, "SKILL.md", 99).is_none(), "baris hilang");
        assert!(safe_snippet(&d, "SKILL.md", 0).is_none());
        assert!(safe_snippet(&d, "tidak-ada.md", 1).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn cuplikan_tolak_symlink_keluar() {
        let outside = tmp("outside");
        std::fs::write(outside.join("secret.txt"), "rahasia\n").unwrap();
        let d = tmp("symlink");
        std::fs::write(d.join("SKILL.md"), "isi\n").unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), d.join("link.txt")).unwrap();
        assert!(safe_snippet(&d, "link.txt", 1).is_none());
        // Symlink di dalam folder skill tetap boleh.
        std::os::unix::fs::symlink(d.join("SKILL.md"), d.join("alias.md")).unwrap();
        assert!(safe_snippet(&d, "alias.md", 1).is_some());
    }

    #[test]
    fn cuplikan_tolak_file_besar_dan_potong_baris_panjang() {
        let d = tmp("besar");
        let big = "x".repeat((MAX_SNIPPET_FILE_BYTES + 1) as usize);
        std::fs::write(d.join("big.txt"), big).unwrap();
        assert!(safe_snippet(&d, "big.txt", 1).is_none());
        let long = "y".repeat(400);
        std::fs::write(d.join("long.txt"), format!("{long}\n")).unwrap();
        let s = safe_snippet(&d, "long.txt", 1).unwrap();
        assert_eq!(s[0].text.chars().count(), MAX_SNIPPET_LINE_CHARS + 1);
        assert!(s[0].text.ends_with('…'));
    }
}
