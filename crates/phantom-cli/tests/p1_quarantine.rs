//! P1-C: quarantine list/report/export (read-only, no auto-override).
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "phantomskill-p1c-test-{}-{label}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

const SAFE: &str = r#"{"risk_assessment":{"score":0,"severity":"LOW","recommendation":"SAFE","max_issue_severity":"NONE"},"issues":[],"analysis_completeness":{"status":"complete"}}"#;
const EVIL_P1: &str = r#"{"risk_assessment":{"score":100,"severity":"CRITICAL","recommendation":"DO_NOT_INSTALL","max_issue_severity":"CRITICAL"},"issues":[{"rule_id":"P1","severity":"CRITICAL","category":"Prompt Injection","message":"inject fixture","location":{"file":"SKILL.md","start_line":3}}],"analysis_completeness":{"status":"complete"}}"#;
const EVIL_E2: &str = r#"{"risk_assessment":{"score":90,"severity":"HIGH","recommendation":"DO_NOT_INSTALL","max_issue_severity":"HIGH"},"issues":[{"rule_id":"E2","severity":"HIGH","category":"Execution","message":"exec fixture","location":{"file":"scripts/run.py","start_line":7}}],"analysis_completeness":{"status":"complete"}}"#;

fn write_skill(repo: &Path, name: &str, extra: &str) {
    let dir = repo.join("skills").join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        format!(
            "---\nname: {name}\ndescription: Skill fixture {name} untuk uji P1-C\n---\n\n# {name}\n\nIsi fixture. {extra}\n"
        ),
    )
    .unwrap();
}

fn run(data: &Path, scanner: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_phantomskill"))
        .arg("--data-dir")
        .arg(data)
        .args(args)
        .env("PHANTOMSKILL_SCANNER", scanner)
        .output()
        .unwrap()
}

fn stdout_json(out: &Output) -> serde_json::Value {
    assert!(
        out.status.success(),
        "gagal: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn quarantine_list_report_and_export_grouped_by_rule() {
    let root = temp_dir("report");
    let scanner = root.join("fake-skillspector");
    fs::write(
        &scanner,
        format!(
            "#!/bin/sh\nif grep -q EVIL-P1 \"$2/SKILL.md\" 2>/dev/null; then echo '{EVIL_P1}'; \
             elif grep -q EVIL-E2 \"$2/SKILL.md\" 2>/dev/null; then echo '{EVIL_E2}'; \
             else echo '{SAFE}'; fi\n"
        ),
    )
    .unwrap();
    fs::set_permissions(&scanner, fs::Permissions::from_mode(0o755)).unwrap();
    let repo = root.join("fixture-repo");
    write_skill(&repo, "alpha", "EVIL-P1");
    write_skill(&repo, "beta", "EVIL-E2");
    write_skill(&repo, "gamma", "");
    let data = root.join("data");
    assert!(
        run(&data, &scanner, &["repo", "add", repo.to_str().unwrap()])
            .status
            .success()
    );
    let s = stdout_json(&run(&data, &scanner, &["--json", "sync"]))[0].clone();
    assert_eq!(s["approved"], 1);
    assert_eq!(s["quarantined"], 2);

    // list --json: field skill lama + reasons/findings ringkas.
    let list = stdout_json(&run(&data, &scanner, &["--json", "quarantine", "list"]));
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 2);
    let alpha = list
        .iter()
        .find(|x| x["id"].as_str().unwrap().ends_with("/alpha"))
        .unwrap();
    assert_eq!(alpha["status"], "quarantined");
    assert_eq!(alpha["overridden"], false);
    assert!(!alpha["reasons"].as_array().unwrap().is_empty());
    assert!(alpha["rules"].as_array().unwrap().iter().any(|r| r == "P1"));
    let p1 = alpha["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["rule"] == "P1")
        .unwrap();
    assert_eq!(p1["location"], "SKILL.md:3");
    assert_eq!(p1["hard"], true);

    // report --json tergrup per rule dengan bukti lokasi.
    let report = stdout_json(&run(&data, &scanner, &["--json", "quarantine", "report"]));
    assert_eq!(report["schema"], "quarantine-report/1");
    assert_eq!(report["total_quarantined"], 2);
    assert_eq!(report["overridden"], 0);
    let by_rule = report["by_rule"].as_array().unwrap();
    let e2 = by_rule.iter().find(|g| g["rule"] == "E2").unwrap();
    assert_eq!(e2["evidence"][0]["location"], "scripts/run.py:7");
    assert!(e2["skills"][0].as_str().unwrap().ends_with("/beta"));

    // --export menulis file JSON yang sama (report dan list).
    let export = root.join("out/report.json");
    let out = run(
        &data,
        &scanner,
        &["quarantine", "report", "--export", export.to_str().unwrap()],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(text.contains("P1"), "{text}");
    assert!(text.contains("SKILL.md:3"), "{text}");
    let exported: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&export).unwrap()).unwrap();
    assert_eq!(exported["total_quarantined"], 2);

    let list_export = root.join("list.json");
    let out = run(
        &data,
        &scanner,
        &[
            "--json",
            "quarantine",
            "list",
            "--export",
            list_export.to_str().unwrap(),
        ],
    );
    assert_eq!(stdout_json(&out).as_array().unwrap().len(), 2);
    let exported: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&list_export).unwrap()).unwrap();
    assert_eq!(exported.as_array().unwrap().len(), 2);

    // Tidak ada auto-override: setelah list/report/export, kedua skill
    // tetap karantina tanpa override, dan override tanpa reason gagal.
    let list = stdout_json(&run(&data, &scanner, &["--json", "quarantine", "list"]));
    assert!(list
        .as_array()
        .unwrap()
        .iter()
        .all(|x| x["overridden"] == false));
    let out = run(
        &data,
        &scanner,
        &["override", "fixture-repo/alpha", "--yes"],
    );
    assert!(!out.status.success(), "override tanpa reason harus gagal");

    let _ = fs::remove_dir_all(&root);
}
