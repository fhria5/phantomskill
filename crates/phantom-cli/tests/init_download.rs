//! Integrasi init unduh (PR1): server HTTP lokal menyajikan manifest +
//! paket fixture; checksum salah / unduhan terputus tidak mengekstrak;
//! non-TTY tanpa --yes berhenti; offline + arsip lama tetap jalan.
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

fn target() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("macos", "aarch64") => "macos-arm64",
        ("windows", "x86_64") => "windows-x64",
        other => panic!("target tes tidak didukung: {other:?}"),
    }
}

fn scanner_exe() -> &'static str {
    if cfg!(windows) {
        "skillspector.exe"
    } else {
        "skillspector"
    }
}

fn tar_gz(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut tar_bytes = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_bytes);
        for (name, data) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder.append_data(&mut header, name, *data).unwrap();
        }
        builder.finish().unwrap();
    }
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    gz.write_all(&tar_bytes).unwrap();
    gz.finish().unwrap()
}

struct Fixture {
    routes: BTreeMap<String, Vec<u8>>,
}

fn fixture(bad_scanner_sha: bool, truncate_model: bool) -> Fixture {
    let scanner = tar_gz(&[
        (scanner_exe(), b"fixture-scanner"),
        ("_internal/x.txt", b"x"),
    ]);
    let model = tar_gz(&[
        ("model_quantized.onnx", b"onnx"),
        ("tokenizer.json", b"{}"),
        ("config.json", b"{}"),
        ("special_tokens_map.json", b"{}"),
        ("tokenizer_config.json", b"{}"),
        (
            if cfg!(windows) {
                "onnxruntime.dll"
            } else if cfg!(target_os = "macos") {
                "libonnxruntime.dylib"
            } else {
                "libonnxruntime.so"
            },
            b"ort",
        ),
    ]);
    let baselines = tar_gz(&[
        ("manifest.toml", b"# fixture\n"),
        ("anthropics-skills/pdf.yaml", b"rules: []\n"),
    ]);
    let entry = |name: &str, version: &str, tgt: &str, file: &str, body: &[u8], bad: bool| {
        serde_json::json!({
            "name": name, "version": version, "target": tgt, "file": file,
            "sha256": if bad { "0".repeat(64) } else { phantomskill_core::sha256_hex(body) },
            "size_bytes": body.len(),
        })
    };
    let manifest = serde_json::json!({
        "schema": "phantomskill-manifest/2",
        "release_tag": "v0.2.0",
        "packages": [
            entry("scanner", "2.13.9", target(), "scanner.tar.gz", &scanner, bad_scanner_sha),
            entry("model", "all-MiniLM-L6-v2-quantized", target(), "model.tar.gz", &model, false),
            entry("baselines", "0.2.0", "any", "baselines.tar.gz", &baselines, false),
        ],
    })
    .to_string();
    let mut routes = BTreeMap::new();
    routes.insert("/manifest.json".to_string(), manifest.clone().into_bytes());
    routes.insert("/scanner.tar.gz".to_string(), scanner);
    routes.insert("/baselines.tar.gz".to_string(), baselines);
    if truncate_model {
        // Header menjanjikan ukuran penuh, badan dipotong separuh.
        let mut resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            model.len()
        )
        .into_bytes();
        resp.extend_from_slice(&model[..model.len() / 2]);
        routes.insert("/model.tar.gz".to_string(), resp);
        return Fixture { routes };
    }
    routes.insert("/model.tar.gz".to_string(), model);
    Fixture { routes }
}

/// Server lokal: catat path yang diminta, balas dari peta fixture.
/// Nilai route yang diawali "HTTP/" dikirim mentah (kasus terputus).
fn serve(fx: Fixture) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let req = Arc::clone(&requests);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            loop {
                let mut h = String::new();
                match reader.read_line(&mut h) {
                    Ok(0) => break,
                    Ok(_) if h == "\r\n" => break,
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
            req.lock().unwrap().push(path.clone());
            match fx.routes.get(&path) {
                Some(body) if body.starts_with(b"HTTP/") => {
                    let _ = stream.write_all(body);
                }
                Some(body) => {
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(body);
                }
                None => {
                    let _ = stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
            }
            let _ = stream.flush();
        }
    });
    (format!("http://{addr}"), requests)
}

fn tmpdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("phantom-init-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run_init(data_dir: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_phantomskill"))
        .arg("--data-dir")
        .arg(data_dir)
        .arg("init")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

#[test]
fn init_unduh_e2e_dan_idempoten() {
    let fx = fixture(false, false);
    let (base, requests) = serve(fx);
    let dir = tmpdir("e2e");
    let data = dir.join("data");
    let url = format!("{base}/manifest.json");
    let (code, _out, err) = run_init(
        &data,
        &["--yes", "--profile", "developer", "--manifest-url", &url],
    );
    assert_eq!(code, 0, "stderr: {err}");
    assert!(data
        .join("scanner/skillspector")
        .join(scanner_exe())
        .is_file());
    assert!(data
        .join("models/all-MiniLM-L6-v2-quantized/model_quantized.onnx")
        .is_file());
    assert!(data.join("baselines/curated/manifest.toml").is_file());
    assert!(data
        .join("baselines/curated/anthropics-skills/pdf.yaml")
        .is_file());
    let first = requests.lock().unwrap().clone();
    assert_eq!(first.iter().filter(|p| p.ends_with(".tar.gz")).count(), 3);

    // Kedua: checksum cocok -> tidak ada unduhan paket lagi.
    let (code, _out, err) = run_init(&data, &["--yes", "--manifest-url", &url]);
    assert_eq!(code, 0, "stderr: {err}");
    let second = requests.lock().unwrap().clone();
    assert_eq!(
        second.iter().filter(|p| p.ends_with(".tar.gz")).count(),
        3,
        "idempoten: paket tidak diunduh ulang: {second:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn checksum_salah_exit1_tanpa_ekstrak_instalasi_lama_utuh() {
    let fx = fixture(true, false);
    let (base, _requests) = serve(fx);
    let dir = tmpdir("checksum");
    let data = dir.join("data");
    let old = data.join("scanner/skillspector");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("old.txt"), "lama").unwrap();
    let url = format!("{base}/manifest.json");
    let (code, _out, err) = run_init(&data, &["--yes", "--manifest-url", &url]);
    assert_eq!(code, 1, "stderr: {err}");
    assert!(err.contains("checksum"), "{err}");
    assert_eq!(
        std::fs::read_to_string(old.join("old.txt")).unwrap(),
        "lama"
    );
    assert!(!data.join("models/all-MiniLM-L6-v2-quantized").exists());
    assert!(!data.join("baselines/curated/manifest.toml").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unduhan_terputus_tanpa_parsial() {
    let fx = fixture(false, true);
    let (base, _requests) = serve(fx);
    let dir = tmpdir("terputus");
    let data = dir.join("data");
    let url = format!("{base}/manifest.json");
    let (code, _out, err) = run_init(&data, &["--yes", "--manifest-url", &url]);
    assert_eq!(code, 1, "stderr: {err}");
    assert!(!data
        .join("scanner/skillspector")
        .join(scanner_exe())
        .exists());
    let downloads = data.join("staging/downloads");
    if downloads.exists() {
        for e in std::fs::read_dir(&downloads).unwrap().flatten() {
            assert!(
                !e.file_name().to_string_lossy().ends_with(".part"),
                "sisa .part: {:?}",
                e.path()
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn non_tty_tanpa_yes_berhenti_dengan_petunjuk() {
    let fx = fixture(false, false);
    let (base, requests) = serve(fx);
    let dir = tmpdir("nontty");
    let data = dir.join("data");
    let url = format!("{base}/manifest.json");
    let (code, _out, err) = run_init(&data, &["--manifest-url", &url]);
    assert_eq!(code, 1, "stderr: {err}");
    assert!(err.contains("--yes"), "{err}");
    let req = requests.lock().unwrap().clone();
    assert!(
        req.iter().all(|p| p == "/manifest.json"),
        "paket tidak boleh diunduh: {req:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn offline_tanpa_arsip_galat_petunjuk() {
    let dir = tmpdir("offline");
    let (code, _out, err) = run_init(&dir.join("data"), &["--offline"]);
    assert_eq!(code, 1);
    assert!(err.contains("--scanner-archive"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn jalur_arsip_lama_tar_gz_dan_tar_xz() {
    let dir = tmpdir("legacy");
    // Scanner .tar.xz format v0.1.3 (fixture xz kecil, skillspector+_internal).
    let scanner_xz: &[u8] = &[
        253, 55, 122, 88, 90, 0, 0, 4, 230, 214, 180, 70, 2, 0, 33, 1, 22, 0, 0, 0, 116, 47, 229,
        163, 224, 39, 255, 0, 154, 93, 0, 23, 11, 202, 231, 25, 198, 184, 135, 125, 37, 239, 184,
        89, 215, 132, 133, 191, 159, 188, 206, 228, 202, 40, 167, 115, 81, 157, 107, 137, 34, 9,
        100, 251, 238, 84, 90, 233, 182, 111, 254, 146, 30, 11, 1, 103, 135, 203, 5, 228, 238, 127,
        126, 93, 46, 70, 227, 28, 195, 98, 126, 207, 224, 133, 251, 31, 217, 135, 90, 197, 250, 11,
        242, 114, 233, 24, 204, 159, 228, 53, 104, 146, 124, 103, 28, 196, 202, 141, 115, 102, 85,
        103, 161, 129, 25, 135, 78, 131, 167, 73, 196, 173, 4, 147, 215, 208, 14, 251, 125, 177,
        182, 35, 127, 170, 225, 237, 47, 86, 237, 118, 108, 92, 132, 210, 129, 254, 51, 60, 34,
        126, 218, 27, 158, 79, 198, 76, 154, 70, 241, 67, 67, 103, 185, 49, 182, 225, 86, 44, 52,
        53, 117, 12, 229, 201, 83, 0, 0, 0, 243, 118, 83, 125, 65, 239, 229, 158, 0, 1, 182, 1,
        128, 80, 0, 0, 142, 149, 67, 179, 177, 196, 103, 251, 2, 0, 0, 0, 0, 4, 89, 90,
    ];
    let scanner_path = dir.join("scanner.tar.xz");
    std::fs::write(&scanner_path, scanner_xz).unwrap();
    let model = tar_gz(&[
        ("model_quantized.onnx", b"onnx"),
        ("tokenizer.json", b"{}"),
        ("config.json", b"{}"),
        ("special_tokens_map.json", b"{}"),
        ("tokenizer_config.json", b"{}"),
    ]);
    let model_path = dir.join("model.tar.gz");
    std::fs::write(&model_path, &model).unwrap();
    let data = dir.join("data");
    let (code, _out, err) = run_init(
        &data,
        &[
            "--offline",
            "--scanner-archive",
            scanner_path.to_str().unwrap(),
            "--scanner-sha256",
            &phantomskill_core::sha256_hex(scanner_xz),
            "--model-archive",
            model_path.to_str().unwrap(),
            "--model-sha256",
            &phantomskill_core::sha256_hex(&model),
        ],
    );
    assert_eq!(code, 0, "stderr: {err}");
    assert!(data.join("scanner/skillspector/skillspector").is_file());
    assert!(data
        .join("models/all-MiniLM-L6-v2-quantized/model_quantized.onnx")
        .is_file());
    let _ = std::fs::remove_dir_all(&dir);
}
