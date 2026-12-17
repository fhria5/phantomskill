//! Integrasi sync PR2 v0.2.0: concurrency deterministik, progress
//! JSON/log/quiet, anggaran waktu, timeout, cache, fixture berbahaya
//! tetap karantina. Pemindai palsu skrip shell — Unix saja; Windows
//! tercakup unit test pool/progress.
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
        "phantomskill-sync-test-{}-{label}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

const SAFE: &str = r#"{"risk_assessment":{"score":0,"severity":"LOW","recommendation":"SAFE","max_issue_severity":"NONE"},"issues":[],"analysis_completeness":{"status":"complete"}}"#;
const JAHAT: &str = r#"{"risk_assessment":{"score":100,"severity":"CRITICAL","recommendation":"DO_NOT_INSTALL","max_issue_severity":"CRITICAL"},"issues":[{"rule_id":"P1","severity":"CRITICAL","category":"Prompt Injection","message":"fixture"}],"analysis_completeness":{"status":"complete"}}"#;

fn fake_scanner(dir: &Path) -> PathBuf {
    let path = dir.join("fake-skillspector");
    let script = format!(
        "#!/bin/sh\ncase \"$2\" in\n  *jahat*) echo '{JAHAT}' ;;\n  *lambat*) sleep 2; echo '{SAFE}' ;;\n  *) echo '{SAFE}' ;;\nesac\n"
    );
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn write_skill(repo: &Path, name: &str) {
    let dir = repo.join("skills").join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        format!(
            "---\nname: {name}\ndescription: Skill fixture {name} untuk uji sync\n---\n\n# {name}\n\nIsi fixture yang bersih.\n"
        ),
    )
    .unwrap();
}

fn fixture_repo(dir: &Path, skills: &[&str]) -> PathBuf {
    let repo = dir.join("fixture-repo");
    for name in skills {
        write_skill(&repo, name);
    }
    repo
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
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout bukan JSON murni ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

fn setup(label: &str, skills: &[&str]) -> (PathBuf, PathBuf, PathBuf) {
    let root = temp_dir(label);
    let scanner = fake_scanner(&root);
    let repo = fixture_repo(&root, skills);
    let data = root.join("data");
    let out = run(&data, &scanner, &["repo", "add", repo.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "repo add: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    (root, data, scanner)
}

fn statuses(data: &Path, scanner: &Path) -> Vec<(String, String)> {
    let out = run(data, scanner, &["--json", "list"]);
    let v = stdout_json(&out);
    let mut rows: Vec<(String, String)> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["id"].as_str().unwrap().to_string(),
                s["status"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    rows.sort();
    rows
}

#[test]
fn concurrency_1_2_8_hasil_identik_dan_jahat_karantina() {
    let skills = ["alpha", "beta", "gamma", "jahat"];
    let mut baseline: Option<Vec<(String, String)>> = None;
    for concurrency in ["1", "2", "8"] {
        let (root, data, scanner) = setup(&format!("conc{concurrency}"), &skills);
        let out = run(
            &data,
            &scanner,
            &["--json", "sync", "--concurrency", concurrency],
        );
        let summary = stdout_json(&out);
        let s = &summary[0];
        assert_eq!(s["skills"], 4);
        assert_eq!(s["approved"], 3, "concurrency {concurrency}");
        assert_eq!(s["quarantined"], 1, "concurrency {concurrency}");
        assert_eq!(s["scanned"], 4);
        assert_eq!(s["cached"], 0);
        assert_eq!(s["workers"].as_u64().unwrap().to_string(), concurrency);
        assert_eq!(s["budget_exceeded"], 0);
        assert_eq!(s["worker_panics"], 0);
        let rows = statuses(&data, &scanner);
        assert!(
            rows.iter()
                .any(|(id, st)| id.ends_with("/jahat") && st == "quarantined"),
            "fixture berbahaya harus karantina: {rows:?}"
        );
        match &baseline {
            None => baseline = Some(rows),
            Some(b) => assert_eq!(&rows, b, "hasil beda pada concurrency {concurrency}"),
        }
        // Sync kedua: semua cache hit, tidak masuk antrean scan.
        let out = run(
            &data,
            &scanner,
            &["--json", "sync", "--concurrency", concurrency],
        );
        let summary = stdout_json(&out);
        assert_eq!(summary[0]["scanned"], 0);
        assert_eq!(summary[0]["cached"], 4);
        assert_eq!(summary[0]["approved"], 3);
        assert_eq!(summary[0]["quarantined"], 1);
        let _ = fs::remove_dir_all(&root);
    }
}

#[test]
fn json_stdout_murni_progress_json_lines_di_stderr() {
    let (root, data, scanner) = setup("json", &["alpha", "beta", "jahat"]);
    let out = run(&data, &scanner, &["--json", "sync", "--concurrency", "2"]);
    let summary = stdout_json(&out);
    assert_eq!(summary[0]["approved"], 2);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let events: Vec<serde_json::Value> = stderr
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap_or_else(|_| panic!("baris stderr bukan JSON: {l}")))
        .collect();
    let progress: Vec<_> = events
        .iter()
        .filter(|e| e["event"] == "sync_progress")
        .collect();
    assert_eq!(progress.len(), 3, "satu event per job: {stderr}");
    assert_eq!(progress.last().unwrap()["done"], 3);
    assert_eq!(progress.last().unwrap()["total"], 3);
    assert_eq!(progress.last().unwrap()["approved"], 2);
    assert_eq!(progress.last().unwrap()["quarantined"], 1);
    let done: Vec<_> = events
        .iter()
        .filter(|e| e["event"] == "sync_repo_done")
        .collect();
    assert_eq!(done.len(), 1);
    assert_eq!(done[0]["skills"], 3);
    assert_eq!(done[0]["workers"], 2);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn progress_log_dan_quiet() {
    let (root, data, scanner) = setup("log", &["alpha", "beta"]);
    let out = run(&data, &scanner, &["sync", "--progress", "log"]);
    assert!(out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("sync repo=fixture-repo done="), "{stderr}");
    // Ringkasan permanen sekali saja (stdout), tidak diduplikasi progress.
    assert!(!stderr.contains("2 skills, 2 approved"), "{stderr}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        stdout
            .matches("2 skills, 2 approved, 0 quarantined")
            .count(),
        1,
        "{stdout}"
    );
    assert!(stdout.contains("worker"), "{stdout}");

    // --quiet: stderr bersih, ringkasan stdout tetap. Skill diubah agar
    // tidak semua cache (progress tetap tidak boleh muncul).
    let (root2, data2, scanner2) = setup("quiet", &["alpha", "beta"]);
    let out = run(&data2, &scanner2, &["sync", "--quiet"]);
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
    assert!(String::from_utf8_lossy(&out.stdout).contains("2 approved"));
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&root2);
}

#[test]
fn anggaran_waktu_karantina_beralasan() {
    let (root, data, scanner) = setup("budget", &["a-lambat", "b-cepat", "c-cepat"]);
    fs::create_dir_all(&data).unwrap();
    fs::write(
        data.join("config.toml"),
        "[security]\nscan_budget_secs = 1\n",
    )
    .unwrap();
    let out = run(&data, &scanner, &["--json", "sync", "--concurrency", "1"]);
    let summary = stdout_json(&out);
    let s = &summary[0];
    // a-lambat terpindai (2 dtk) dan lolos; dua berikutnya kena anggaran.
    assert_eq!(s["approved"], 1);
    assert_eq!(s["quarantined"], 2);
    assert_eq!(s["budget_exceeded"], 2);
    assert_eq!(s["timeouts"], 0);
    let rows = statuses(&data, &scanner);
    assert!(rows
        .iter()
        .any(|(id, st)| id.ends_with("/b-cepat") && st == "quarantined"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn timeout_pemindai_karantina_dan_terhitung() {
    let (root, data, scanner) = setup("timeout", &["a-lambat", "b-cepat"]);
    fs::create_dir_all(&data).unwrap();
    fs::write(
        data.join("config.toml"),
        "[security]\nscan_timeout_secs = 1\n",
    )
    .unwrap();
    let out = run(&data, &scanner, &["--json", "sync", "--concurrency", "2"]);
    let summary = stdout_json(&out);
    let s = &summary[0];
    assert_eq!(s["approved"], 1);
    assert_eq!(s["quarantined"], 1);
    assert_eq!(s["timeouts"], 1);
    assert_eq!(s["scanner_errors"], 0);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn concurrency_di_luar_rentang_galat_sebelum_sync() {
    let (root, data, scanner) = setup("range", &["alpha"]);
    for bad in ["0", "33"] {
        let out = run(&data, &scanner, &["sync", "--concurrency", bad]);
        assert!(!out.status.success(), "--concurrency {bad} harus galat");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("1..=32"),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn data_dir_symlink_sync_tetap_berhasil() {
    // Regresi audit: data-dir di balik symlink membuat pemindai menolak
    // semua input (0/35) tapi sync/doctor tampak sukses. Path yang
    // diberikan ke pemindai kini dikanonikalisasi.
    let root = temp_dir("symlink-data");
    let scanner_path = root.join("fake-skillspector");
    let script = format!(
        "#!/bin/sh\ncase \"$2\" in\n  *data-link*) echo 'symlink parent rejected' >&2; exit 2 ;;\n  *) echo '{SAFE}' ;;\nesac\n"
    );
    fs::write(&scanner_path, script).unwrap();
    fs::set_permissions(&scanner_path, fs::Permissions::from_mode(0o755)).unwrap();
    let repo = fixture_repo(&root, &["alpha", "beta"]);
    let real_data = root.join("data-real");
    fs::create_dir_all(&real_data).unwrap();
    let link_data = root.join("data-link");
    std::os::unix::fs::symlink(&real_data, &link_data).unwrap();
    let out = run(
        &link_data,
        &scanner_path,
        &["repo", "add", repo.to_str().unwrap()],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = run(&link_data, &scanner_path, &["--json", "sync"]);
    let summary = stdout_json(&out);
    assert_eq!(summary[0]["approved"], 2, "{summary}");
    assert_eq!(summary[0]["scanner_errors"], 0, "{summary}");
    let out = run(&link_data, &scanner_path, &["doctor"]);
    assert!(
        out.status.success(),
        "doctor: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn error_beruntun_dilewati_terlihat_tetap_karantina() {
    let (root, data, scanner) = setup("chronic", &["a-lambat", "b-cepat"]);
    fs::create_dir_all(&data).unwrap();
    fs::write(
        data.join("config.toml"),
        "[security]\nscan_timeout_secs = 1\nscan_error_skip_after = 2\n",
    )
    .unwrap();
    // Sync 1+2: a-lambat timeout (error, karantina, bukan cache pass).
    for round in 1..=2 {
        let out = run(&data, &scanner, &["--json", "sync", "--concurrency", "2"]);
        let summary = stdout_json(&out);
        assert_eq!(summary[0]["timeouts"], 1, "round {round}");
        assert_eq!(summary[0]["chronic_error_skips"], 0, "round {round}");
        assert_eq!(summary[0]["quarantined"], 1, "round {round}");
    }
    // Sync 3: dilewati terlihat, jauh lebih cepat dari timeout 1 dtk,
    // tetap karantina dan disebut namanya.
    let started = std::time::Instant::now();
    let out = run(&data, &scanner, &["--json", "sync", "--concurrency", "2"]);
    let elapsed = started.elapsed();
    let summary = stdout_json(&out);
    assert_eq!(summary[0]["timeouts"], 0);
    assert_eq!(summary[0]["chronic_error_skips"], 1);
    assert!(
        summary[0]["chronic_error_skill_ids"][0]
            .as_str()
            .unwrap()
            .ends_with("/a-lambat"),
        "{summary}"
    );
    assert_eq!(summary[0]["quarantined"], 1);
    assert_eq!(summary[0]["approved"], 1);
    assert!(
        elapsed < std::time::Duration::from_millis(900),
        "sync skip harus < timeout: {elapsed:?}"
    );
    let rows = statuses(&data, &scanner);
    assert!(rows
        .iter()
        .any(|(id, st)| id.ends_with("/a-lambat") && st == "quarantined"));
    let _ = fs::remove_dir_all(&root);
}
