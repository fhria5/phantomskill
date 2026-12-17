//! P0: incremental sync, change report, honest vuln_check.
//! Fake scanner: SAFE unless SKILL.md contains EVIL-MARKER.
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
        "phantomskill-p0-test-{}-{label}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

const SAFE: &str = r#"{"risk_assessment":{"score":0,"severity":"LOW","recommendation":"SAFE","max_issue_severity":"NONE"},"issues":[],"analysis_completeness":{"status":"complete"}}"#;
const EVIL: &str = r#"{"risk_assessment":{"score":100,"severity":"CRITICAL","recommendation":"DO_NOT_INSTALL","max_issue_severity":"CRITICAL"},"issues":[{"rule_id":"P1","severity":"CRITICAL","category":"Prompt Injection","message":"fixture"}],"analysis_completeness":{"status":"complete"}}"#;

fn write_skill(repo: &Path, name: &str, extra: &str) {
    let dir = repo.join("skills").join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        format!(
            "---\nname: {name}\ndescription: Skill fixture {name} untuk uji P0\n---\n\n# {name}\n\nIsi fixture. {extra}\n"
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
fn incremental_sync_change_report_and_honest_vuln_check() {
    let root = temp_dir("incr");
    let scanner = root.join("fake-skillspector");
    fs::write(
        &scanner,
        format!(
            "#!/bin/sh\nif grep -q EVIL-MARKER \"$2/SKILL.md\" 2>/dev/null; then echo '{EVIL}'; else echo '{SAFE}'; fi\n"
        ),
    )
    .unwrap();
    fs::set_permissions(&scanner, fs::Permissions::from_mode(0o755)).unwrap();
    let repo = root.join("fixture-repo");
    write_skill(&repo, "alpha", "");
    write_skill(&repo, "beta", "");
    let data = root.join("data");
    let out = run(&data, &scanner, &["repo", "add", repo.to_str().unwrap()]);
    assert!(out.status.success());

    // Sync pertama: semua dipindai, vuln_check jujur not_run (tanpa snapshot).
    let s = stdout_json(&run(&data, &scanner, &["--json", "sync"]))[0].clone();
    assert_eq!(s["scanned"], 2);
    assert_eq!(s["skipped"], 0);
    assert_eq!(s["approved"], 2);
    assert_eq!(s["vuln_check"], "not_run");
    assert_eq!(s["changes"]["added"].as_array().unwrap().len(), 2);

    // Scan manual: lolos gerbang tapi TIDAK fully_verified tanpa OSV.
    let scan = stdout_json(&run(
        &data,
        &scanner,
        &["--json", "scan", "fixture-repo/alpha"],
    ));
    assert_eq!(scan["verdict"], "pass");
    assert_eq!(scan["vuln_check"], "not_run");
    assert_eq!(scan["fully_verified"], false);

    // Sync kedua tanpa perubahan: 0 scans, semua skipped/cached.
    let s = stdout_json(&run(&data, &scanner, &["--json", "sync"]))[0].clone();
    assert_eq!(s["scanned"], 0, "sync kedua harus 0 scans: {s}");
    assert_eq!(s["skipped"], 2);
    assert_eq!(s["cached"], 2);
    assert!(s["changes"]["modified"].as_array().unwrap().is_empty());
    assert!(s["changes"]["transitions"].as_array().unwrap().is_empty());

    // Ubah satu SKILL.md jadi berbahaya: tepat 1 re-scan, change report
    // menyebut skill itu + verdict barunya, transisi approved->quarantined.
    write_skill(&repo, "alpha", "EVIL-MARKER");
    let s = stdout_json(&run(&data, &scanner, &["--json", "sync"]))[0].clone();
    assert_eq!(s["scanned"], 1, "tepat satu re-scan: {s}");
    assert_eq!(s["skipped"], 1);
    assert_eq!(s["approved"], 1);
    assert_eq!(s["quarantined"], 1);
    let modified = s["changes"]["modified"].as_array().unwrap();
    assert_eq!(modified.len(), 1);
    assert!(modified[0]["skill_id"]
        .as_str()
        .unwrap()
        .ends_with("/alpha"));
    assert_eq!(modified[0]["status"], "quarantined");
    let transitions = s["changes"]["transitions"].as_array().unwrap();
    assert_eq!(transitions.len(), 1);
    assert_eq!(transitions[0]["from"], "approved");
    assert_eq!(transitions[0]["to"], "quarantined");

    // `phantomskill changes` membaca laporan yang sama.
    let c = stdout_json(&run(&data, &scanner, &["--json", "changes"]))[0].clone();
    assert_eq!(c["modified"].as_array().unwrap().len(), 1);
    assert!(c["commit"].as_str().is_some());

    // Skill yang baru karantina tidak routable/terdaftar approved.
    let list = stdout_json(&run(
        &data,
        &scanner,
        &["--json", "list", "--status", "approved"],
    ));
    let ids: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 1);
    assert!(ids[0].ends_with("/beta"), "{ids:?}");

    // Doctor: sumber + umur data kerentanan jujur.
    let d = stdout_json(&run(&data, &scanner, &["--json", "doctor"]));
    assert_eq!(d["vuln_check"], "not_run");
    assert!(d["osv_source"].is_string());
    assert!(d.get("scanner_age_days").is_some());
    assert!(d.get("model_age_days").is_some());

    let _ = fs::remove_dir_all(&root);
}
