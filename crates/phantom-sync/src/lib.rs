//! Ambil sumber skill: clone dangkal GitHub via gix, atau salin folder lokal.
use phantomskill_core::{hash_dir, walk_files, Result};
use std::fs;
use std::num::NonZeroU32;
use std::path::Path;

pub trait SkillSource {
    /// Ambil isi sumber ke `dest` (harus belum ada / kosong). Kembalikan id commit/versi.
    fn fetch(&self, dest: &Path) -> Result<String>;
}

pub struct GitHubSource {
    pub url: String,
}
impl SkillSource for GitHubSource {
    fn fetch(&self, dest: &Path) -> Result<String> {
        let interrupt = std::sync::atomic::AtomicBool::new(false);
        let mut prepare = gix::prepare_clone(self.url.as_str(), dest)
            .map_err(|e| format!("clone {} failed: {e}", self.url))?
            .with_shallow(gix::remote::fetch::Shallow::DepthAtRemote(
                NonZeroU32::new(1).unwrap(),
            ));
        let (mut checkout, _outcome) = prepare
            .fetch_then_checkout(gix::progress::Discard, &interrupt)
            .map_err(|e| format!("fetch {} failed: {e}", self.url))?;
        let (repo, _checkout_outcome) = checkout
            .main_worktree(gix::progress::Discard, &interrupt)
            .map_err(|e| format!("checkout {} failed: {e}", self.url))?;
        let head = repo
            .head_id()
            .map_err(|e| format!("HEAD is unreadable: {e}"))?;
        Ok(head.to_string())
    }
}

pub struct LocalDirSource {
    pub path: std::path::PathBuf,
}
impl SkillSource for LocalDirSource {
    fn fetch(&self, dest: &Path) -> Result<String> {
        if !self.path.is_dir() {
            return Err(format!("local folder not found: {}", self.path.display()).into());
        }
        copy_dir(&self.path, dest)?;
        let hash = hash_dir(dest)?;
        Ok(format!("local-{}", &hash[..12]))
    }
}

pub fn is_local_path(url: &str) -> bool {
    !url.contains("://") && !url.starts_with("git@")
}

pub fn fetch_source(url: &str, dest: &Path) -> Result<String> {
    fetch_source_pinned(url, dest, None)
}

/// Ambil sumber; bila `pin` berupa SHA commit 40-hex dan URL repo
/// github.com, unduh tarball commit persis itu (bukan branch bergerak)
/// sehingga hasil sync/pindai stabil dan baseline terikat commit sama.
pub fn fetch_source_pinned(url: &str, dest: &Path, pin: Option<&str>) -> Result<String> {
    if dest.exists() {
        fs::remove_dir_all(dest)?;
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if is_local_path(url) {
        return LocalDirSource { path: url.into() }.fetch(dest);
    }
    if let Some(pin) = pin {
        return fetch_github_tarball(url, dest, pin);
    }
    GitHubSource {
        url: url.to_string(),
    }
    .fetch(dest)
}

fn github_owner_repo(url: &str) -> Option<(String, String)> {
    let rest = url
        .trim_end_matches('/')
        .strip_suffix(".git")
        .unwrap_or(url.trim_end_matches('/'));
    let path = rest
        .strip_prefix("https://github.com/")
        .or_else(|| rest.strip_prefix("http://github.com/"))?;
    let mut parts = path.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    if parts.next().is_some() || owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

fn fetch_github_tarball(url: &str, dest: &Path, pin: &str) -> Result<String> {
    if pin.len() != 40 || !pin.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("pin is not a 40-hex commit SHA: {pin}").into());
    }
    let (owner, repo) = github_owner_repo(url)
        .ok_or_else(|| format!("pins are only supported for github.com repos: {url}"))?;
    let tarball = format!("https://codeload.github.com/{owner}/{repo}/tar.gz/{pin}");
    let client = reqwest::blocking::Client::builder()
        .user_agent("phantomskill")
        .build()
        .map_err(|e| format!("download client failed: {e}"))?;
    let resp = client
        .get(&tarball)
        .send()
        .map_err(|e| format!("downloading the pinned tarball failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "downloading the pinned tarball failed: HTTP {}",
            resp.status()
        )
        .into());
    }
    let bytes = resp
        .bytes()
        .map_err(|e| format!("reading the pinned tarball failed: {e}"))?;
    fs::create_dir_all(dest)?;
    let gz = flate2::read::GzDecoder::new(&bytes[..]);
    let mut archive = tar::Archive::new(gz);
    for entry in archive
        .entries()
        .map_err(|e| format!("pinned tarball is corrupt: {e}"))?
    {
        let mut entry = entry.map_err(|e| format!("pinned tarball is corrupt: {e}"))?;
        let path = entry
            .path()
            .map_err(|e| format!("invalid tarball path: {e}"))?
            .into_owned();
        // Buang komponen pertama "<repo>-<pin>/"; tolak path keluar dest.
        let mut comps = path.components();
        let _root = comps.next();
        let rel: std::path::PathBuf = comps.collect();
        if rel.as_os_str().is_empty() {
            continue;
        }
        if rel.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir | std::path::Component::RootDir
            )
        }) {
            return Err(format!("tarball path escapes the folder: {}", path.display()).into());
        }
        let target = dest.join(&rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        entry
            .unpack(&target)
            .map_err(|e| format!("extracting the pinned tarball failed: {e}"))?;
    }
    Ok(pin.to_string())
}

pub fn copy_dir(src: &Path, dest: &Path) -> Result<()> {
    fs::create_dir_all(dest)?;
    for (rel, abs) in walk_files(src) {
        let target = dest.join(&rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        if abs.is_symlink() {
            #[cfg(unix)]
            {
                let link = fs::read_link(&abs)?;
                let _ = fs::remove_file(&target);
                std::os::unix::fs::symlink(&link, &target)?;
            }
            #[cfg(not(unix))]
            {
                fs::copy(&abs, &target)?;
            }
        } else {
            fs::copy(&abs, &target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pin_validation_and_github_url() {
        assert_eq!(
            github_owner_repo("https://github.com/anthropics/skills"),
            Some(("anthropics".into(), "skills".into()))
        );
        assert_eq!(
            github_owner_repo("https://github.com/obra/superpowers.git"),
            Some(("obra".into(), "superpowers".into()))
        );
        assert!(github_owner_repo("https://example.com/a/b").is_none());
        let dest = std::env::temp_dir().join("phantom-sync-pin-bad");
        assert!(
            fetch_source_pinned("https://github.com/anthropics/skills", &dest, Some("main"))
                .is_err()
        );
    }
    #[test]
    fn local_source_copy_and_version() {
        let base = std::env::temp_dir().join(format!("phantom-sync-{}", std::process::id()));
        let src = base.join("src");
        let dest = base.join("dest");
        fs::create_dir_all(src.join("skills/demo")).unwrap();
        fs::write(src.join("skills/demo/SKILL.md"), "# Demo\n").unwrap();
        let v = fetch_source(src.to_str().unwrap(), &dest).unwrap();
        assert!(v.starts_with("local-"));
        assert!(dest.join("skills/demo/SKILL.md").is_file());
        fs::remove_dir_all(&base).ok();
    }
}
