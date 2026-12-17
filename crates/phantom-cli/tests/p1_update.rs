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

fn check_with_manifest(
    root: &Path,
    data: &Path,
    name: &str,
    body: &str,
) -> (Output, serde_json::Value) {
    let manifest = root.join(name);
    fs::write(&manifest, body).unwrap();
    let url = format!("file://{}", manifest.display());
    let out = run(
        data,
        &["--json", "update", "--check", "--manifest-url", &url],
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout bukan JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    });
    (out, v)
}

#[test]
fn update_check_malformed_offline_mirror_and_missing_component() {
    let root = temp_dir("robust");
    let data = root.join("data");

    // Manifest rusak: exit 2, unknown, schema stabil.
    let (out, v) = check_with_manifest(&root, &data, "bad.json", "{not json");
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(v["schema"], "update-check/1");
    assert_eq!(v["release_status"], "unknown");
    assert_eq!(v["checked_release"], false);
    assert!(v["release_error"].is_string());

    // Manifest valid tapi komponen hilang: status unknown/not_installed,
    // release_status tidak pernah up_to_date.
    let empty = serde_json::json!({
        "schema": "phantomskill-manifest/2", "release_tag": "v1", "packages": []
    })
    .to_string();
    let (out, v) = check_with_manifest(&root, &data, "empty.json", &empty);
    assert!(out.status.success());
    assert_eq!(v["release_status"], "unknown");
    for c in v["components"].as_array().unwrap() {
        assert_eq!(c["status"], "unknown", "{c}");
    }

    // Host mirror di luar allowlist ditolak sebelum jaringan: exit 2.
    let out = run(
        &data,
        &[
            "--json",
            "update",
            "--check",
            "--manifest-url",
            "https://example.com/manifest.json",
        ],
    );
    assert_eq!(out.status.code(), Some(2));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["release_status"], "unknown");
    assert!(v["release_error"].as_str().unwrap().contains("allowlist"));

    // HTTP loopback mirror (uji lokal) diterima; paket tidak diunduh.
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let body = manifest_json();
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body.as_bytes());
        }
    });
    let url = format!("http://{addr}/manifest.json");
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
    assert_eq!(v["auto_update"], false);
    // Tidak ada paket yang terunduh ke data dir.
    assert!(!data.join("phantomskill-linux-x64.tar.gz").exists());

    let _ = fs::remove_dir_all(&root);
}
