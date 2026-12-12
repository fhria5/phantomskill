//! Parsing SKILL.md toleran + penemuan skill dalam repo.
use phantom_core::{dir_size, estimate_tokens, hash_dir, slugify, walk_files, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_SKILL_MD_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillMeta {
    pub name: String,
    pub description: String,
    pub rel_path: String,
    pub content_hash: String,
    pub est_tokens: usize,
    pub has_scripts: bool,
    pub metadata_incomplete: bool,
    pub oversized: bool,
    pub symlink_escape: bool,
    pub tags: Vec<String>,
    pub triggers: Vec<String>,
    pub frontmatter: BTreeMap<String, String>,
}

/// Temukan folder skill: SKILL.md sampai kedalaman 3, abaikan .git/node_modules/hidden.
pub fn discover_skills(repo_root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    fn rec(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if dir.join("SKILL.md").is_file() {
            out.push(dir.to_path_buf());
            return; // subfolder = file pendukung, bukan skill bersarang
        }
        if depth >= 3 {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut items: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        items.sort();
        for p in items {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            if p.is_dir() && !p.is_symlink() {
                rec(&p, depth + 1, out);
            }
        }
    }
    rec(repo_root, 0, &mut out);
    out.sort();
    out
}

fn parse_frontmatter(text: &str) -> (BTreeMap<String, String>, &str) {
    let mut map = BTreeMap::new();
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return (map, text);
    };
    let Some(end) = rest.find("\n---") else {
        return (map, text);
    };
    let (fm, body) = rest.split_at(end);
    let body = body
        .trim_start_matches(['\n', '-'])
        .trim_start_matches('\n');
    let mut current_key: Option<String> = None;
    for line in fm.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(item) = trimmed.strip_prefix("- ") {
            if let Some(k) = &current_key {
                let entry = map.entry(k.clone()).or_default();
                if !entry.is_empty() {
                    entry.push(',');
                }
                entry.push_str(item.trim().trim_matches(['"', '\'']));
            }
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim().to_lowercase();
            let val = v.trim().trim_matches(['"', '\'']).to_string();
            current_key = Some(key.clone());
            map.insert(key, val);
        }
    }
    (map, body)
}

fn split_list(v: &str) -> Vec<String> {
    v.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|s| s.trim().trim_matches(['"', '\'']).to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn parse_skill(repo_root: &Path, skill_dir: &Path) -> Result<SkillMeta> {
    let skill_md = skill_dir.join("SKILL.md");
    let md_size = fs::metadata(&skill_md).map(|m| m.len()).unwrap_or(0);
    let oversized = md_size > MAX_SKILL_MD_BYTES;
    let raw = fs::read(&skill_md)?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let utf8_ok = std::str::from_utf8(&raw).is_ok();
    let (fm, body) = parse_frontmatter(&text);
    let folder_name = skill_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "skill".into());
    let name = fm
        .get("name")
        .filter(|v| !v.is_empty())
        .cloned()
        .unwrap_or_else(|| folder_name.clone());
    let mut description = fm.get("description").cloned().unwrap_or_default();
    let mut metadata_incomplete = description.is_empty() || !fm.contains_key("name") || !utf8_ok;
    if description.is_empty() {
        // Turunkan dari paragraf pertama body.
        for para in body.split("\n\n") {
            let p = para.trim().trim_start_matches('#').trim();
            if p.len() > 20 {
                description = p.chars().take(300).collect();
                break;
            }
        }
        if description.is_empty() {
            metadata_incomplete = true;
        }
    }
    let mut tags = Vec::new();
    for k in ["tags", "keywords", "categories"] {
        if let Some(v) = fm.get(k) {
            tags.extend(split_list(v));
        }
    }
    let mut triggers = Vec::new();
    if let Some(v) = fm.get("triggers") {
        triggers.extend(split_list(v));
    }
    let files = walk_files(skill_dir);
    let has_scripts = files.iter().any(|(rel, _)| {
        let s = rel.to_string_lossy().to_lowercase();
        s.starts_with("scripts/")
            || [".py", ".sh", ".js", ".ts", ".rb", ".ps1", ".bat"]
                .iter()
                .any(|e| s.ends_with(e))
    });
    let canon_root = skill_dir
        .canonicalize()
        .unwrap_or_else(|_| skill_dir.to_path_buf());
    let mut symlink_escape = false;
    for (_, abs) in &files {
        if abs.is_symlink() {
            match abs.canonicalize() {
                Ok(target) if target.starts_with(&canon_root) => {}
                _ => symlink_escape = true,
            }
        }
    }
    let rel_path = skill_dir
        .strip_prefix(repo_root)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| folder_name.clone());
    let _ = dir_size(skill_dir);
    Ok(SkillMeta {
        name: slugify(&name),
        description,
        rel_path: if rel_path.is_empty() {
            ".".into()
        } else {
            rel_path
        },
        content_hash: hash_dir(skill_dir)?,
        est_tokens: estimate_tokens(body),
        has_scripts,
        metadata_incomplete,
        oversized,
        symlink_escape,
        tags,
        triggers,
        frontmatter: fm,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tmp_skill(content: &str) -> (PathBuf, PathBuf) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let base = std::env::temp_dir().join(format!(
            "phantom-index-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let skill = base.join("skills/demo");
        fs::create_dir_all(&skill).unwrap();
        fs::write(skill.join("SKILL.md"), content).unwrap();
        (base, skill)
    }
    #[test]
    fn parse_frontmatter_and_discover() {
        let (base, skill) = tmp_skill("---\nname: Demo Skill\ndescription: Membantu demo.\ntags: [ui, web]\n---\n# Demo\nIsi skill yang cukup panjang untuk diuji.\n");
        let found = discover_skills(&base);
        assert_eq!(found, vec![skill.clone()]);
        let meta = parse_skill(&base, &skill).unwrap();
        assert_eq!(meta.name, "demo-skill");
        assert_eq!(meta.tags, vec!["ui", "web"]);
        assert!(!meta.metadata_incomplete);
        fs::remove_dir_all(&base).ok();
    }
    #[test]
    fn parse_without_frontmatter_toleran() {
        let (base, skill) = tmp_skill("# Tanpa Metadata\n\nParagraf pertama yang menjelaskan kegunaan skill ini dengan cukup rinci.\n");
        let meta = parse_skill(&base, &skill).unwrap();
        assert!(meta.metadata_incomplete);
        assert!(!meta.description.is_empty());
        fs::remove_dir_all(&base).ok();
    }
}
