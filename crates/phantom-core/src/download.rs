//! Unduhan rilis terverifikasi (spec v0.2.0 §1.1): HTTPS rustls lewat
//! reqwest blocking yang sama dengan phantom-sync, allowlist host,
//! redirect maks 5, batas ukuran streaming, tulis ke `.part` lalu rename.
//! Checksum diverifikasi SEBELUM file tujuan diganti; unduhan terputus
//! atau checksum salah tidak meninggalkan file parsial di tujuan.
//!
//! Pengecualian sempit untuk uji/mirror lokal: `file://` dan HTTP(S) ke
//! loopback (127.0.0.1, ::1, localhost). HTTP ke host lain selalu ditolak.
use crate::{sha256_file, Result};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Host yang boleh melayani manifest/paket rilis resmi.
pub const ALLOWED_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    // Host redirect aset rilis GitHub saat ini (terbukti 13 Des 2026;
    // tanpa ini init online gagal di semua target).
    "release-assets.githubusercontent.com",
    "api.github.com",
];
pub const MAX_REDIRECTS: usize = 5;

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

pub fn is_allowed_host(host: &str) -> bool {
    ALLOWED_HOSTS.contains(&host) || is_loopback_host(host)
}

/// Validasi URL unduhan. Mengembalikan URL terparse.
pub fn validate_url(url: &str) -> Result<reqwest::Url> {
    let parsed = reqwest::Url::parse(url).map_err(|e| format!("invalid URL {url:?}: {e}"))?;
    match parsed.scheme() {
        "file" => Ok(parsed),
        "https" => {
            let host = parsed.host_str().unwrap_or_default();
            if is_allowed_host(host) {
                Ok(parsed)
            } else {
                Err(format!(
                    "host {host} is not in the release download allowlist ({}); stopping",
                    ALLOWED_HOSTS.join(", ")
                )
                .into())
            }
        }
        "http" => {
            let host = parsed.host_str().unwrap_or_default();
            if is_loopback_host(host) {
                Ok(parsed)
            } else {
                Err(format!(
                    "plain HTTP to {host} is rejected; release downloads require HTTPS \
                     (HTTP only for local test loopback)"
                )
                .into())
            }
        }
        other => Err(format!("URL scheme {other}:// is rejected; use HTTPS").into()),
    }
}

fn client() -> Result<reqwest::blocking::Client> {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_REDIRECTS {
            return attempt.error(format!("redirects exceed {MAX_REDIRECTS}; stopping"));
        }
        match validate_url(attempt.url().as_str()) {
            Ok(_) => attempt.follow(),
            Err(e) => attempt.error(e.to_string()),
        }
    });
    Ok(reqwest::blocking::Client::builder()
        .redirect(policy)
        .connect_timeout(Duration::from_secs(15))
        .user_agent(concat!("phantomskill/", env!("CARGO_PKG_VERSION")))
        .build()?)
}

/// Baca isi URL dengan batas ukuran streaming (manifest kecil).
pub fn fetch_bytes(url: &str, max_bytes: u64) -> Result<Vec<u8>> {
    let parsed = validate_url(url)?;
    if parsed.scheme() == "file" {
        let path = file_url_path(&parsed)?;
        let mut f =
            fs::File::open(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        return read_capped(&mut f, max_bytes, url);
    }
    let resp = client()?
        .get(parsed)
        .timeout(Duration::from_secs(60))
        .send()
        .map_err(|e| format!("download {url} failed: {e}"))?;
    let mut resp = resp
        .error_for_status()
        .map_err(|e| format!("download {url} failed: {e}"))?;
    read_capped(&mut resp, max_bytes, url)
}

fn read_capped<R: Read>(reader: &mut R, max_bytes: u64, url: &str) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("reading {url} was interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        if out.len() as u64 + n as u64 > max_bytes {
            return Err(
                format!("content of {url} exceeds the {max_bytes} byte limit; stopping").into(),
            );
        }
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

fn file_url_path(url: &reqwest::Url) -> Result<PathBuf> {
    url.to_file_path()
        .map_err(|_| format!("invalid file URL: {url}").into())
}

/// Unduh ke `dest` lewat `<dest>.part`, verifikasi ukuran + SHA-256
/// terhadap manifest SEBELUM rename. Gagal apa pun: `.part` dihapus,
/// `dest` lama (bila ada) utuh.
pub fn download_verified(
    url: &str,
    dest: &Path,
    expected_size: u64,
    expected_sha256: &str,
    max_bytes: u64,
) -> Result<u64> {
    if expected_size > max_bytes {
        return Err(format!(
            "package {} ({expected_size} bytes) exceeds the download limit of {max_bytes} bytes \
             (update.max_package_mb); stopping before download",
            dest.display()
        )
        .into());
    }
    let parsed = validate_url(url)?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let part = dest.with_extension(format!(
        "{}.part",
        dest.extension()
            .map(|e| e.to_string_lossy())
            .unwrap_or_default()
    ));
    let result = (|| -> Result<u64> {
        let mut out = fs::File::create(&part)?;
        let mut written: u64 = 0;
        let mut sink = |chunk: &[u8], written: &mut u64| -> Result<()> {
            *written += chunk.len() as u64;
            if *written > expected_size || *written > max_bytes {
                return Err(format!(
                    "download {url} exceeds the manifest size of {expected_size} bytes; stopping"
                )
                .into());
            }
            out.write_all(chunk)?;
            Ok(())
        };
        if parsed.scheme() == "file" {
            let path = file_url_path(&parsed)?;
            let mut f = fs::File::open(&path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                sink(&buf[..n], &mut written)?;
            }
        } else {
            let mut resp = client()?
                .get(parsed)
                .timeout(Duration::from_secs(1800))
                .send()
                .map_err(|e| format!("download {url} failed: {e}"))?
                .error_for_status()
                .map_err(|e| format!("download {url} failed: {e}"))?;
            if let Some(len) = resp.content_length() {
                if len != expected_size {
                    return Err(format!(
                        "size of {url} from server is {len} bytes, manifest says {expected_size} bytes; stopping"
                    )
                    .into());
                }
            }
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = resp
                    .read(&mut buf)
                    .map_err(|e| format!("download {url} was interrupted: {e}"))?;
                if n == 0 {
                    break;
                }
                sink(&buf[..n], &mut written)?;
            }
        }
        out.flush()?;
        drop(out);
        if written != expected_size {
            return Err(format!(
                "download {url} is incomplete: {written} of {expected_size} bytes; \
                 not installed"
            )
            .into());
        }
        let actual = sha256_file(&part)?;
        if !actual.eq_ignore_ascii_case(expected_sha256.trim()) {
            return Err(format!(
                "package checksum mismatch for {}: manifest {}, file {} — \
                 stopping, not extracted, existing installation intact",
                dest.display(),
                expected_sha256,
                actual
            )
            .into());
        }
        fs::rename(&part, dest)?;
        Ok(written)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

/// URL paket: file manifest sibling (`.../download/manifest.json` ->
/// `.../download/<file>`). Nama file sudah divalidasi tanpa separator.
pub fn sibling_url(manifest_url: &str, file: &str) -> Result<String> {
    let mut url = validate_url(manifest_url)?;
    url.path_segments_mut()
        .map_err(|_| "manifest URL cannot be derived into a package URL")?
        .pop()
        .push(file);
    url.set_query(None);
    url.set_fragment(None);
    Ok(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sha256_hex;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// Server HTTP lokal sekali pakai: balas sesuai peta path -> respons mentah.
    fn serve(routes: Vec<(&'static str, Vec<u8>)>) -> (String, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                // Habiskan header.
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
                let body = routes
                    .iter()
                    .find(|(p, _)| *p == path)
                    .map(|(_, b)| b.clone())
                    .unwrap_or_else(|| {
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            .to_vec()
                    });
                let _ = stream.write_all(&body);
                let _ = stream.flush();
            }
        });
        (format!("http://{addr}"), handle)
    }

    fn ok(body: &[u8]) -> Vec<u8> {
        let mut v = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        v.extend_from_slice(body);
        v
    }

    fn tmpdir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "phantom-download-test-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn allowlist_dan_skema() {
        assert!(validate_url(
            "https://github.com/fhria5/phantomskill/releases/latest/download/manifest.json"
        )
        .is_ok());
        assert!(validate_url("https://objects.githubusercontent.com/x").is_ok());
        assert!(validate_url("https://release-assets.githubusercontent.com/x").is_ok());
        assert!(validate_url("https://api.github.com/x").is_ok());
        assert!(validate_url("https://evil.example.com/x").is_err());
        assert!(validate_url("http://github.com/x").is_err());
        assert!(validate_url("http://127.0.0.1:9/x").is_ok());
        assert!(validate_url("file:///tmp/manifest.json").is_ok());
        assert!(validate_url("ftp://github.com/x").is_err());
    }

    #[test]
    fn sibling_url_turun_dari_manifest() {
        assert_eq!(
            sibling_url(
                "https://github.com/fhria5/phantomskill/releases/download/v0.2.0/manifest.json",
                "phantomskill-scanner-2.13.9-linux-x64.tar.gz"
            )
            .unwrap(),
            "https://github.com/fhria5/phantomskill/releases/download/v0.2.0/phantomskill-scanner-2.13.9-linux-x64.tar.gz"
        );
    }

    #[test]
    fn unduh_lokal_verifikasi_dan_batas() {
        let body = b"isi-paket-fixture".to_vec();
        let (base, _h) = serve(vec![("/pkg.tar.gz", ok(&body))]);
        let dir = tmpdir("ok");
        let dest = dir.join("pkg.tar.gz");
        let sha = sha256_hex(&body);
        let n = download_verified(
            &format!("{base}/pkg.tar.gz"),
            &dest,
            body.len() as u64,
            &sha,
            1024,
        )
        .unwrap();
        assert_eq!(n, body.len() as u64);
        assert_eq!(fs::read(&dest).unwrap(), body);
        assert!(!dir.join("pkg.tar.gz.part").exists());
        // Batas absolut lebih kecil dari ukuran manifest: tolak sebelum unduh.
        assert!(download_verified(
            &format!("{base}/pkg.tar.gz"),
            &dest,
            body.len() as u64,
            &sha,
            4
        )
        .is_err());
        // fetch_bytes menghormati batas streaming.
        assert!(fetch_bytes(&format!("{base}/pkg.tar.gz"), 4).is_err());
        assert_eq!(
            fetch_bytes(&format!("{base}/pkg.tar.gz"), 1024).unwrap(),
            body
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn checksum_salah_tujuan_lama_utuh() {
        let body = b"paket-baru".to_vec();
        let (base, _h) = serve(vec![("/pkg.tar.gz", ok(&body))]);
        let dir = tmpdir("checksum");
        let dest = dir.join("pkg.tar.gz");
        fs::write(&dest, b"paket-lama").unwrap();
        let err = download_verified(
            &format!("{base}/pkg.tar.gz"),
            &dest,
            body.len() as u64,
            &"0".repeat(64),
            1024,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("checksum"), "{err}");
        assert_eq!(fs::read(&dest).unwrap(), b"paket-lama");
        assert!(!dir.join("pkg.tar.gz.part").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unduhan_terputus_tanpa_parsial() {
        // Content-Length menjanjikan 100, badan hanya 5 lalu tutup.
        let mut resp =
            b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n".to_vec();
        resp.extend_from_slice(b"12345");
        let (base, _h) = serve(vec![("/pkg.tar.gz", resp)]);
        let dir = tmpdir("terputus");
        let dest = dir.join("pkg.tar.gz");
        // Ukuran manifest 100 cocok dengan header, badan terputus di tengah.
        assert!(download_verified(
            &format!("{base}/pkg.tar.gz"),
            &dest,
            100,
            &"0".repeat(64),
            1024
        )
        .is_err());
        assert!(!dest.exists());
        assert!(!dir.join("pkg.tar.gz.part").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn redirect_ke_host_lain_berhenti() {
        let resp =
            b"HTTP/1.1 302 Found\r\nLocation: https://evil.example.com/pkg\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_vec();
        let (base, _h) = serve(vec![("/pkg.tar.gz", resp)]);
        assert!(fetch_bytes(&format!("{base}/pkg.tar.gz"), 1024).is_err());
    }

    #[test]
    fn redirect_melebihi_batas_berhenti() {
        let resp =
            b"HTTP/1.1 302 Found\r\nLocation: /loop\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_vec();
        let (base, _h) = serve(vec![("/loop", resp)]);
        assert!(fetch_bytes(&format!("{base}/loop"), 1024).is_err());
    }
}
