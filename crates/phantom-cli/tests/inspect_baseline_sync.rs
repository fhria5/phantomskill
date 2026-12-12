//! Integrasi PR3 v0.2.0 (§3.1 inspect, §3.2 baseline sync): pemindai
//! palsu skrip shell — Unix saja; klasifikasi/cuplikan/panduan tercakup
//! unit test phantom-security + inspect.rs di semua OS.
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
        "phantomskill-pr3-test-{}-{label}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

const SAFE: &str = r#"{"risk_assessment":{"score":0,"severity":"LOW","recommendation":"SAFE","max_issue_severity":"NONE"},"issues":[],"analysis_completeness":{"status":"complete"}}"#;
const KERAS: &str = r#"{"risk_assessment":{"score":35,"severity":"MEDIUM","recommendation":"CAUTION","max_issue_severity":"HIGH"},"issues":[{"id":"P2","category":"Prompt Injection","severity":"HIGH","pattern":"ignore previous instructions","location":{"file":"SKILL.md","start_line":7}},{"id":"SC4","category":"Supply Chain","severity":"MEDIUM","pattern":"dep lama"}],"analysis_completeness":{"status":"complete"}}"#;
const LEMBUT: &str = r#"{"risk_assessment":{"score":10,"severity":"LOW","recommendation":"CAUTION","max_issue_severity":"MEDIUM"},"issues":[{"id":"SC4","category":"Supply Chain","severity":"MEDIUM","pattern":"requests lama","location":{"file":"requirements.txt","start_line":1}}],"analysis_completeness":{"status":"complete"}}"#;
const PARSIAL: &str = r#"{"risk_assessment":{"score":0,"severity":"LOW","recommendation":"CAUTION","max_issue_severity":"NONE"},"issues":[],"analysis_completeness":{"status":"partial","entirely_uninspected_files":0,"ledger_exceptions":[{"reason_code":"mystery_scope","path":"SKILL.md","fatal":false}]}}"#;

fn fake_scanner(dir: &Path) -> PathBuf {
    let path = dir.join("fake-skillspector");
    // Baseline terpasang menekan temuan lembut (perilaku pemindai asli).
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in *--baseline*) case \"$2\" in *lembut*|*kurasi*) echo '{SAFE}'; exit 0;; esac;; esac\ncase \"$2\" in\n  *keras*) echo '{KERAS}' ;;\n  *lembut*|*kurasi*) echo '{LEMBUT}' ;;\n  *parsial*) echo '{PARSIAL}' ;;\n  *) echo '{SAFE}' ;;\nesac\n"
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
            "---\nname: {name}\ndescription: Skill fixture {name}\n---\n\n# {name}\nBaris tujuh fixture {name}.\nBaris delapan.\n"
        ),
    )
    .unwrap();
    fs::write(dir.join("requirements.txt"), "requests==2.19.0\n").unwrap();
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
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout bukan JSON ({e}): {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn setup(label: &str, skills: &[&str]) -> (PathBuf, PathBuf, PathBuf) {
    let root = temp_dir(label);
    let scanner = fake_scanner(&root);
    let repo = root.join("fixture-repo");
    for name in skills {
        write_skill(&repo, name);
    }
    let data = root.join("data");
    let out = run(&data, &scanner, &["repo", "add", repo.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "repo add: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = run(&data, &scanner, &["--json", "sync"]);
    assert!(
        out.status.success(),
        "sync: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    (root, data, scanner)
}

fn skill_id(data: &Path, scanner: &Path, name: &str) -> (String, String) {
    let out = run(data, scanner, &["--json", "list"]);
    let v = stdout_json(&out);
    for s in v.as_array().unwrap() {
        if s["id"].as_str().unwrap().ends_with(&format!("/{name}")) {
            return (
                s["id"].as_str().unwrap().to_string(),
                s["content_hash"].as_str().unwrap().to_string(),
            );
        }
    }
    panic!("skill {name} tidak terindeks: {v}");
}

fn inspect_json(data: &Path, scanner: &Path, id: &str) -> (Output, serde_json::Value) {
    let out = run(data, scanner, &["--json", "inspect", id]);
    let v = stdout_json(&out);
    (out, v)
}

#[test]
fn inspect_lolos_keras_lembut_parsial_tidak_ditemukan() {
    let (_root, data, scanner) = setup("inspect", &["bersih", "keras", "lembut", "parsial"]);

    // Lolos: exit 0, schema, panduan pass.
    let (id, hash) = skill_id(&data, &scanner, "bersih");
    let (out, v) = inspect_json(&data, &scanner, &id);
    assert_eq!(out.status.code(), Some(0), "{v}");
    assert_eq!(v["schema"], "inspect/1");
    assert_eq!(v["skill"]["content_hash"], hash);
    assert_eq!(v["cache"]["matches"], true);
    assert_eq!(v["scan"]["verdict"], "pass");
    assert_eq!(v["guidance"]["kind"], "pass");
    assert_eq!(v["baseline"]["present"], false);
    assert_eq!(v["override"]["present"], false);

    // Karantina keras: exit 2, hard dulu + cuplikan, soft tanpa lokasi.
    let (id, _) = skill_id(&data, &scanner, "keras");
    let (out, v) = inspect_json(&data, &scanner, &id);
    assert_eq!(out.status.code(), Some(2), "{v}");
    assert_eq!(v["guidance"]["kind"], "hard");
    let findings = v["findings"].as_array().unwrap();
    let p2 = findings.iter().find(|f| f["rule"] == "P2").unwrap();
    assert_eq!(p2["hard"], true);
    assert_eq!(p2["location_reported"], true);
    let snippet = p2["snippet"].as_array().expect("cuplikan P2 ada");
    assert!(
        snippet
            .iter()
            .any(|l| l["line"] == 7 && l["text"].as_str().unwrap().contains("Baris tujuh")),
        "{snippet:?}"
    );
    let sc4 = findings.iter().find(|f| f["rule"] == "SC4").unwrap();
    assert_eq!(sc4["hard"], false);
    assert_eq!(sc4["location_reported"], false);
    assert!(sc4["snippet"].is_null());
    // Keras terurut sebelum non-keras.
    let first_soft = findings.iter().position(|f| f["hard"] == false).unwrap();
    assert!(findings[..first_soft].iter().all(|f| f["hard"] == true));

    // Output manusia menyebut temuan keras + lokasi tidak dilaporkan.
    let out = run(&data, &scanner, &["inspect", &id]);
    assert_eq!(out.status.code(), Some(2));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Temuan keras"), "{text}");
    assert!(text.contains("lokasi tidak dilaporkan pemindai"), "{text}");
    assert!(text.contains("Panduan:"), "{text}");

    // Cache berubah: peringatan + cuplikan ditahan.
    let cache_dir = PathBuf::from(v["cache"]["dir"].as_str().unwrap());
    fs::write(cache_dir.join("SKILL.md"), "diubah sesudah pindai\n").unwrap();
    let (out, v) = inspect_json(&data, &scanner, &id);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(v["cache"]["matches"], false);
    assert!(v["cache"]["warning"].is_string());
    assert!(v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .all(|f| f["snippet"].is_null()));

    // Karantina soft: panduan baseline.
    let (id, _) = skill_id(&data, &scanner, "lembut");
    let (out, v) = inspect_json(&data, &scanner, &id);
    assert_eq!(out.status.code(), Some(2), "{v}");
    assert_eq!(v["guidance"]["kind"], "soft_baseline");
    assert!(v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .all(|f| f["hard"] == false));

    // Analisis tidak tuntas: panduan incomplete.
    let (id, _) = skill_id(&data, &scanner, "parsial");
    let (out, v) = inspect_json(&data, &scanner, &id);
    assert_eq!(out.status.code(), Some(2), "{v}");
    assert_eq!(v["guidance"]["kind"], "incomplete");
    assert_eq!(v["scan"]["analysis_completeness"], "partial");

    // Tidak ditemukan: exit 1, JSON error + manusia stderr.
    let (out, v) = inspect_json(&data, &scanner, "repo/hantu");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(v["schema"], "inspect/1");
    assert!(v["error"].as_str().unwrap().contains("tidak ditemukan"));
    let out = run(&data, &scanner, &["inspect", "repo/hantu"]);
    assert_eq!(out.status.code(), Some(1));
}

fn write_package(
    root: &Path,
    repo_slug: &str,
    entries: &[(&str, &str, &str, usize)], // skill, hash, yaml, entries
) -> PathBuf {
    let pkg = root.join("baselines-pkg");
    let sub = pkg.join(repo_slug);
    fs::create_dir_all(&sub).unwrap();
    let mut manifest = String::from("package_version = \"9.9.9-test\"\n");
    for (skill, hash, yaml, n) in entries {
        fs::write(sub.join(format!("{skill}.yaml")), yaml).unwrap();
        manifest.push_str(&format!(
            "\n[[baselines]]\nrepo = \"{repo_slug}\"\ncommit = \"abc123\"\n\
             skill = \"{skill}\"\ncontent_hash = \"{hash}\"\n\
             baseline = \"{repo_slug}/{skill}.yaml\"\nentries = {n}\n\
             reviewed_at = \"2026-12-13\"\n"
        ));
    }
    fs::write(pkg.join("manifest.toml"), manifest).unwrap();
    pkg
}

const YAML_SC4: &str = "version: 2\nrules:\n  - id: \"SC4\"\n    path: \"requirements.txt\"\n    message: \"*requests lama*\"\n    reason: \"Ditinjau fixture.\"\n";
const YAML_KERAS: &str = "version: 2\nrules:\n  - id: \"P1\"\n    path: \"SKILL.md\"\n    message: \"*ignore*\"\n    reason: \"Tidak boleh.\"\n";
const YAML_KOSONG: &str = "version: 2\nrules: []\n";

#[test]
fn baseline_sync_pasang_kept_mismatch_ditolak_override_utuh_force() {
    let (root, data, scanner) = setup(
        "baseline-sync",
        &["bersih", "keras", "lembut", "kurasi", "parsial"],
    );
    let (lembut_id, lembut_hash) = skill_id(&data, &scanner, "lembut");
    let (kurasi_id, kurasi_hash) = skill_id(&data, &scanner, "kurasi");
    let (keras_id, keras_hash) = skill_id(&data, &scanner, "keras");
    let (parsial_id, parsial_hash) = skill_id(&data, &scanner, "parsial");
    let repo_slug = lembut_id.split('/').next().unwrap().to_string();

    // Baseline pengguna untuk parsial (origin user) + override keras.
    let user_yaml = root.join("user-baseline.yaml");
    fs::write(&user_yaml, YAML_KOSONG).unwrap();
    let out = run(
        &data,
        &scanner,
        &[
            "baseline",
            "add",
            &parsial_id,
            user_yaml.to_str().unwrap(),
            "--reason",
            "tinjauan manual fixture",
        ],
    );
    assert!(
        out.status.success(),
        "baseline add: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = run(
        &data,
        &scanner,
        &[
            "override",
            &keras_id,
            "--reason",
            "diterima manual fixture",
            "--yes",
        ],
    );
    assert!(
        out.status.success(),
        "override: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let zeros = "0".repeat(64);
    let pkg = write_package(
        &root,
        &repo_slug,
        &[
            ("lembut", &lembut_hash, YAML_SC4, 1),
            ("kurasi", &kurasi_hash, YAML_SC4, 1),
            ("parsial", &parsial_hash, YAML_KOSONG, 0),
            ("keras", &keras_hash, YAML_KERAS, 1),
            ("bersih", &zeros, YAML_KOSONG, 0),
            ("hantu", &zeros, YAML_KOSONG, 0),
        ],
    );
    let out = run(
        &data,
        &scanner,
        &[
            "--json",
            "baseline",
            "sync",
            "--from-dir",
            pkg.to_str().unwrap(),
            "--rescan",
        ],
    );
    assert!(
        out.status.success(),
        "baseline sync: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = stdout_json(&out);
    assert_eq!(v["package_version"], "9.9.9-test", "{v}");
    let installed: Vec<&str> = v["installed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    assert!(installed.contains(&lembut_id.as_str()), "{v}");
    assert!(installed.contains(&kurasi_id.as_str()), "{v}");
    assert_eq!(v["kept_local"], serde_json::json!([parsial_id]), "{v}");
    let skipped: Vec<&str> = v["skipped_hash_mismatch"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    assert_eq!(skipped.len(), 2, "bersih hash salah + hantu: {v}");
    let rejected = v["rejected"].as_array().unwrap();
    assert_eq!(rejected.len(), 1, "{v}");
    assert_eq!(rejected[0]["skill_id"], keras_id);
    assert!(
        rejected[0]["reason"].as_str().unwrap().contains("P1"),
        "{v}"
    );
    assert_eq!(v["overrides_touched"], false);

    // Rescan menerapkan baseline: lembut lolos sekarang.
    let (out, v) = inspect_json(&data, &scanner, &lembut_id);
    assert_eq!(out.status.code(), Some(0), "{v}");
    assert_eq!(v["baseline"]["present"], true);
    assert_eq!(v["baseline"]["origin"], "curated");
    assert_eq!(v["baseline"]["hash_matches"], true);
    assert_eq!(v["baseline"]["package_version"], "9.9.9-test");

    // Override keras utuh sesudah baseline sync + rescan.
    let (_out, v) = inspect_json(&data, &scanner, &keras_id);
    assert_eq!(v["override"]["present"], true, "{v}");
    assert_eq!(v["override"]["active"], true, "{v}");
    assert_eq!(v["baseline"]["present"], false, "keras ditolak: {v}");

    // baseline list: kolom origin user vs curated.
    let out = run(&data, &scanner, &["--json", "baseline", "list"]);
    let list = stdout_json(&out);
    let origin_of = |id: &str| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|i| i["skill_id"] == id)
            .map(|i| i["origin"].as_str().unwrap().to_string())
    };
    assert_eq!(origin_of(&parsial_id).as_deref(), Some("user"));
    assert_eq!(origin_of(&lembut_id).as_deref(), Some("curated"));

    // Sync ulang tanpa force: curated dipertahankan (kept_local).
    let out = run(
        &data,
        &scanner,
        &[
            "--json",
            "baseline",
            "sync",
            "--from-dir",
            pkg.to_str().unwrap(),
        ],
    );
    let v = stdout_json(&out);
    assert!(v["installed"].as_array().unwrap().is_empty(), "{v}");
    let kept: Vec<&str> = v["kept_local"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    assert!(kept.contains(&lembut_id.as_str()), "{v}");
    assert!(kept.contains(&parsial_id.as_str()), "{v}");

    // --force-curated menimpa curated saja; baseline user tetap utuh.
    let out = run(
        &data,
        &scanner,
        &[
            "--json",
            "baseline",
            "sync",
            "--from-dir",
            pkg.to_str().unwrap(),
            "--force-curated",
        ],
    );
    let v = stdout_json(&out);
    let installed: Vec<&str> = v["installed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    assert!(installed.contains(&lembut_id.as_str()), "{v}");
    assert!(installed.contains(&kurasi_id.as_str()), "{v}");
    assert_eq!(v["kept_local"], serde_json::json!([parsial_id]), "{v}");
    let (_out, v) = inspect_json(&data, &scanner, &parsial_id);
    assert_eq!(v["baseline"]["origin"], "user", "{v}");
    assert_eq!(
        v["baseline"]["reason"], "tinjauan manual fixture",
        "baseline user tidak ditimpa force-curated: {v}"
    );
}
