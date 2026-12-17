//! Batch review UX karantina (P1-C): ringkasan per skill + laporan
//! tergrup per rule dari data pindai yang sudah tersimpan
//! (`scan_reports.findings_json` / `phantom_findings_json` /
//! `verdict_reasons_json`). Hanya membaca; tidak pernah meng-override,
//! meng-approve, atau mengubah state apa pun. Override tetap jalur
//! manusia yang lama (`phantomskill override --reason ...`).
use crate::Ctx;
use phantomskill_core::{now_rfc3339, Result};
use phantomskill_security::{classify_findings, Finding};
use phantomskill_store::{ScanRecord, Skill};
use std::collections::BTreeMap;
use std::path::Path;

/// Ringkasan satu skill karantina. Bentuk JSON = field skill lama
/// (aditif, tidak ada yang dihapus) + verdict/reasons/findings ringkas
/// dari pindai terakhir untuk content_hash saat ini. Pindai untuk hash
/// lama ditandai `scan_stale` dan temuannya tidak ditampilkan sebagai
/// bukti hash saat ini.
pub fn skill_summary(ctx: &Ctx, skill: &Skill) -> Result<serde_json::Value> {
    let record = ctx.store.latest_scan_record(&skill.id)?;
    Ok(summarize(skill, record.as_ref(), &ctx.config.security))
}

pub fn summarize(
    skill: &Skill,
    record: Option<&ScanRecord>,
    cfg: &phantomskill_core::SecurityConfig,
) -> serde_json::Value {
    let current = record.filter(|r| r.content_hash == skill.content_hash);
    let scan_stale = record.is_some() && current.is_none();
    let mut findings: Vec<serde_json::Value> = Vec::new();
    let mut reasons: Vec<String> = Vec::new();
    if let Some(rec) = current {
        reasons = serde_json::from_str(&rec.verdict_reasons_json).unwrap_or_default();
        let issues: serde_json::Value =
            serde_json::from_str(&rec.findings_json).unwrap_or_else(|_| serde_json::json!([]));
        let phantom: Vec<Finding> =
            serde_json::from_str(&rec.phantom_findings_json).unwrap_or_default();
        // Sama seperti inspect: skor/rekomendasi hilang = pemindai tidak
        // menghasilkan laporan, bukan laporan bersih.
        let has_report = rec.risk_score.is_some() || rec.recommendation.is_some();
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
        for f in classify_findings(
            if has_report { Some(&report) } else { None },
            &phantom,
            cfg,
            rec.baseline_id.is_some(),
            None,
        ) {
            let location = match (&f.file, f.line) {
                (Some(file), Some(line)) => Some(format!("{file}:{line}")),
                (Some(file), None) => Some(file.clone()),
                _ => None,
            };
            findings.push(serde_json::json!({
                "rule": f.rule,
                "category": f.category,
                "severity": f.severity,
                "hard": f.hard,
                "source": f.source,
                "file": f.file,
                "line": f.line,
                "location": location,
                "message": f.message,
                "reason": f.reason,
            }));
        }
    }
    let hard = findings.iter().filter(|f| f["hard"] == true).count();
    let mut rules: Vec<String> = findings
        .iter()
        .filter_map(|f| f["rule"].as_str().map(str::to_string))
        .collect();
    rules.sort();
    rules.dedup();
    let mut out = serde_json::to_value(skill).unwrap_or_else(|_| serde_json::json!({}));
    out["verdict"] = serde_json::json!(current.map(|r| r.verdict.clone()));
    out["scan_stale"] = serde_json::json!(scan_stale);
    out["risk_score"] = serde_json::json!(current.and_then(|r| r.risk_score));
    out["severity"] = serde_json::json!(current.and_then(|r| r.severity.clone()));
    out["recommendation"] = serde_json::json!(current.and_then(|r| r.recommendation.clone()));
    out["osv_mode"] = serde_json::json!(current.map(|r| r.osv_mode.clone()));
    out["scanner_version"] = serde_json::json!(current.map(|r| r.scanner_version.clone()));
    out["gate_version"] = serde_json::json!(current.map(|r| r.gate_version.clone()));
    out["scanned_at"] = serde_json::json!(current.map(|r| r.scanned_at.clone()));
    out["reasons"] = serde_json::json!(reasons);
    out["rules"] = serde_json::json!(rules);
    out["finding_counts"] = serde_json::json!({
        "total": findings.len(),
        "hard": hard,
        "non_hard": findings.len() - hard,
    });
    out["findings"] = serde_json::json!(findings);
    out
}

/// Semua skill karantina sebagai ringkasan (urut id, seperti list lama).
pub fn quarantine_summaries(ctx: &Ctx) -> Result<Vec<serde_json::Value>> {
    let skills = ctx.store.list_skills(Some("quarantined"), None)?;
    skills.iter().map(|s| skill_summary(ctx, s)).collect()
}

/// Laporan tergrup per rule: hitungan, skill terdampak, dan bukti
/// lokasi (file:line bila pemindai melaporkannya; tidak dikarang).
pub fn grouped_report(summaries: &[serde_json::Value]) -> serde_json::Value {
    #[derive(Default)]
    struct Group {
        categories: Vec<String>,
        count: usize,
        hard_count: usize,
        skills: Vec<String>,
        evidence: Vec<serde_json::Value>,
    }
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    for s in summaries {
        let skill_id = s["id"].as_str().unwrap_or_default().to_string();
        if let Some(findings) = s["findings"].as_array() {
            for f in findings {
                let rule = f["rule"].as_str().unwrap_or_default().to_string();
                let g = groups.entry(rule).or_default();
                g.count += 1;
                if f["hard"] == true {
                    g.hard_count += 1;
                }
                if let Some(cat) = f["category"].as_str() {
                    if !cat.is_empty() && !g.categories.contains(&cat.to_string()) {
                        g.categories.push(cat.to_string());
                    }
                }
                if !g.skills.contains(&skill_id) {
                    g.skills.push(skill_id.clone());
                }
                g.evidence.push(serde_json::json!({
                    "skill_id": skill_id,
                    "file": f["file"],
                    "line": f["line"],
                    "location": f["location"],
                    "severity": f["severity"],
                    "hard": f["hard"],
                    "source": f["source"],
                    "message": f["message"],
                }));
            }
        }
    }
    let mut by_rule: Vec<serde_json::Value> = groups
        .into_iter()
        .map(|(rule, g)| {
            serde_json::json!({
                "rule": rule,
                "categories": g.categories,
                "count": g.count,
                "hard_count": g.hard_count,
                "non_hard_count": g.count - g.hard_count,
                "skill_count": g.skills.len(),
                "skills": g.skills,
                "evidence": g.evidence,
            })
        })
        .collect();
    by_rule.sort_by(|a, b| {
        b["count"]
            .as_u64()
            .unwrap_or(0)
            .cmp(&a["count"].as_u64().unwrap_or(0))
            .then(a["rule"].as_str().cmp(&b["rule"].as_str()))
    });
    serde_json::json!({
        "schema": "quarantine-report/1",
        "generated_at": now_rfc3339(),
        "total_quarantined": summaries.len(),
        "overridden": summaries.iter().filter(|s| s["overridden"] == true).count(),
        "by_rule": by_rule,
        "skills": summaries,
        "note": "Read-only review report. No auto-override: a human override still requires `phantomskill override <skill_id> --reason \"...\"` and is audit-logged.",
    })
}

/// Tulis JSON ke file ekspor (parent dibuat bila perlu). Ekspor adalah
/// satu-satunya tulisan perintah ini, dan hanya ke path yang disebut user.
pub fn export_json(path: &Path, value: &serde_json::Value) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, serde_json::to_string_pretty(value)? + "\n")?;
    Ok(())
}

pub fn print_list_text(summaries: &[serde_json::Value]) {
    if summaries.is_empty() {
        println!("No quarantined skills.");
        return;
    }
    for s in summaries {
        let rules = s["rules"]
            .as_array()
            .map(|r| {
                r.iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        println!(
            "{}{} — findings {} ({} hard){}",
            s["id"].as_str().unwrap_or_default(),
            if s["overridden"] == true {
                " (override active)"
            } else {
                ""
            },
            s["finding_counts"]["total"],
            s["finding_counts"]["hard"],
            if rules.is_empty() {
                String::new()
            } else {
                format!("; rules: {rules}")
            },
        );
        if let Some(reasons) = s["reasons"].as_array() {
            for r in reasons.iter().filter_map(|r| r.as_str()) {
                println!("  - {r}");
            }
        }
        if s["scan_stale"] == true {
            println!("  - latest scan is for an old content hash (stale); re-run sync");
        }
    }
}

pub fn print_report_text(report: &serde_json::Value) {
    println!(
        "Quarantined: {} ({} with active human override)",
        report["total_quarantined"], report["overridden"]
    );
    if let Some(groups) = report["by_rule"].as_array() {
        if groups.is_empty() {
            println!("No findings recorded for quarantined skills.");
        }
        for g in groups {
            println!(
                "\n{} — {} finding(s), {} hard, {} skill(s){}",
                g["rule"].as_str().unwrap_or_default(),
                g["count"],
                g["hard_count"],
                g["skill_count"],
                g["categories"]
                    .as_array()
                    .filter(|c| !c.is_empty())
                    .map(|c| format!(
                        " [{}]",
                        c.iter()
                            .filter_map(|x| x.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                    .unwrap_or_default(),
            );
            if let Some(evidence) = g["evidence"].as_array() {
                for e in evidence {
                    println!(
                        "  {} {} {}",
                        e["skill_id"].as_str().unwrap_or_default(),
                        e["location"]
                            .as_str()
                            .unwrap_or("(location not reported by scanner)"),
                        e["message"].as_str().unwrap_or_default(),
                    );
                }
            }
        }
    }
    println!(
        "\nRead-only report; no auto-override. Human override: \
         phantomskill override <skill_id> --reason \"...\""
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(id: &str, hash: &str) -> Skill {
        Skill {
            id: id.into(),
            repo_id: 1,
            name: id.rsplit('/').next().unwrap().into(),
            description: "fixture".into(),
            rel_path: "skills/x".into(),
            content_hash: hash.into(),
            commit: "abc".into(),
            est_tokens: 10,
            has_scripts: false,
            metadata_incomplete: false,
            status: "quarantined".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
            overridden: false,
            baselined: false,
        }
    }

    fn record(hash: &str) -> ScanRecord {
        ScanRecord {
            skill_id: "r/x".into(),
            content_hash: hash.into(),
            scanner_version: "test".into(),
            gate_version: "gate-1.2.0".into(),
            risk_score: Some(100),
            severity: Some("CRITICAL".into()),
            recommendation: Some("DO_NOT_INSTALL".into()),
            max_issue_severity: Some("CRITICAL".into()),
            analysis_completeness: Some("complete".into()),
            osv_mode: "local-fallback".into(),
            baseline_id: None,
            baseline_hash: None,
            phantom_findings_json: serde_json::json!([{
                "rule": "PH-CONCEAL", "category": "Concealment", "severity": "HIGH",
                "file": "SKILL.md", "line": 4, "message": "hide from user"
            }])
            .to_string(),
            findings_json: serde_json::json!([{
                "rule_id": "P1", "severity": "CRITICAL", "category": "Prompt Injection",
                "message": "inject", "location": {"file": "SKILL.md", "start_line": 3}
            }])
            .to_string(),
            report_path: None,
            duration_ms: Some(1),
            scanned_at: "2026-01-01T00:00:00Z".into(),
            verdict: "quarantine".into(),
            verdict_reasons_json: serde_json::json!(["hard rule P1"]).to_string(),
        }
    }

    #[test]
    fn summary_and_grouped_report_carry_evidence_locations() {
        let cfg = phantomskill_core::SecurityConfig::default();
        let s = summarize(&skill("r/x", "h1"), Some(&record("h1")), &cfg);
        // Field skill lama tetap ada (aditif).
        assert_eq!(s["id"], "r/x");
        assert_eq!(s["status"], "quarantined");
        assert_eq!(s["reasons"][0], "hard rule P1");
        assert!(s["finding_counts"]["hard"].as_u64().unwrap() >= 2);
        let report = grouped_report(std::slice::from_ref(&s));
        assert_eq!(report["schema"], "quarantine-report/1");
        assert_eq!(report["total_quarantined"], 1);
        let p1 = report["by_rule"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["rule"] == "P1")
            .expect("grup P1");
        assert_eq!(p1["evidence"][0]["location"], "SKILL.md:3");
        assert_eq!(p1["skills"][0], "r/x");
        let ph = report["by_rule"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["rule"] == "PH-CONCEAL")
            .expect("grup PH-CONCEAL");
        assert_eq!(ph["evidence"][0]["location"], "SKILL.md:4");
    }

    #[test]
    fn stale_scan_findings_are_not_presented_as_current() {
        let cfg = phantomskill_core::SecurityConfig::default();
        let s = summarize(&skill("r/x", "new-hash"), Some(&record("old-hash")), &cfg);
        assert_eq!(s["scan_stale"], true);
        assert_eq!(s["finding_counts"]["total"], 0);
        assert!(s["reasons"].as_array().unwrap().is_empty());
    }
}
