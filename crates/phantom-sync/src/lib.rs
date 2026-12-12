//! Ambil sumber skill: clone dangkal GitHub via gix, atau salin folder lokal.
use phantom_core::{hash_dir, walk_files, Result};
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
            .map_err(|e| format!("clone {} gagal: {e}", self.url))?
            .with_shallow(gix::remote::fetch::Shallow::DepthAtRemote(
                NonZeroU32::new(1).unwrap(),
            ));
        let (mut checkout, _outcome) = prepare
            .fetch_then_checkout(gix::progress::Discard, &interrupt)
            .map_err(|e| format!("fetch {} gagal: {e}", self.url))?;
        let (repo, _checkout_outcome) = checkout
            .main_worktree(gix::progress::Discard, &interrupt)
            .map_err(|e| format!("checkout {} gagal: {e}", self.url))?;
        let head = repo
            .head_id()
            .map_err(|e| format!("HEAD tidak terbaca: {e}"))?;
        Ok(head.to_string())
    }
}

pub struct LocalDirSource {
    pub path: std::path::PathBuf,
}
impl SkillSource for LocalDirSource {
    fn fetch(&self, dest: &Path) -> Result<String> {
        if !self.path.is_dir() {
            return Err(format!("folder lokal tidak ditemukan: {}", self.path.display()).into());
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
    if dest.exists() {
        fs::remove_dir_all(dest)?;
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if is_local_path(url) {
        LocalDirSource { path: url.into() }.fetch(dest)
    } else {
        GitHubSource {
            url: url.to_string(),
        }
        .fetch(dest)
    }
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
