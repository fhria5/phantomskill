//! P1-F: `update` lokal tanpa jaringan, `update --check` eksplisit,
//! kegagalan = unknown (bukan up-to-date), tidak pernah auto-update.
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "phantomskill-p1f-test-{}-{label}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(data: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_phantomskill"))
        .arg("--data-dir")
        .arg(data)
        .args(args)
        .output()
        .unwrap()
}

fn manifest_json() -> String {
    let sha = "a".repeat(64);
    let mut packages = Vec::new();
    for target in ["linux-x64", "linux-arm64", "macos-arm64", "windows-x64"] {
        for (name, version) in [
            ("phantomskill", "99.0.0"),
            ("scanner", "99.0.0"),
            ("model", "99.0.0"),
        ] {
            packages.push(serde_json::json!({
                "name": name, "version": version, "target": target,
                "file": format!("{name}-{target}.tar.gz"),
                "sha256": sha, "size_bytes": 123,
            }));
        }
    }
    packages.push(serde_json::json!({
        "name": "baselines", "version": "99.0.0", "target": "any",
        "file": "baselines.tar.gz", "sha256": sha, "size_bytes": 123,
    }));
    serde_json::json!({
        "schema": "phantomskill-manifest/2",
        "release_tag": "v99.0.0",
        "packages": packages,
    })
    .to_string()
}

#[test]
fn update_local_unknown_check_file_manifest_and_failure() {
    let root = temp_dir("update");
    let data = root.join("data");

    // Tanpa --check: lokal saja, status unknown, tidak klaim up-to-date.
    let out = run(&data, &["--json", "update"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["checked_release"], false);
    assert_eq!(v["auto_update"], false);
    assert_eq!(v["signature"]["status"], "absent");
    for c in v["components"].as_array().unwrap() {
        assert_eq!(c["status"], "unknown", "{c}");
        assert!(c["latest_version"].is_null());
    }
    assert!(v["corpus"]["repos"].is_array());

    // --check dengan manifest file:// lokal: update tersedia, tidak diunduh.
    let manifest = root.join("manifest.json");
    fs::write(&manifest, manifest_json()).unwrap();
    let url = format!("file://{}", manifest.display());
    let out = run(
        &data,
        &["--json", "update", "--check", "--manifest-url", &url],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["checked_release"], true);
    assert_eq!(v["release_tag"], "v99.0.0");
    let binary = v["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "binary")
        .unwrap();
    assert_eq!(binary["status"], "update_available");
    assert_eq!(binary["latest_version"], "99.0.0");

    // --check gagal (file hilang): exit 2, unknown, bukan up-to-date.
    let out = run(
        &data,
        &[
            "--json",
            "update",
            "--check",
            "--manifest-url",
            "file:///nonexistent-phantomskill-manifest.json",
        ],
    );
    assert_eq!(out.status.code(), Some(2));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["checked_release"], false);
    assert!(v["release_error"].is_string());
    for c in v["components"].as_array().unwrap() {
        assert_eq!(c["status"], "unknown", "{c}");
    }

    let _ = fs::remove_dir_all(&root);
}
