//! Parsing SKILL.md toleran + penemuan skill dalam repo.
use phantomskill_core::{dir_size, estimate_tokens, hash_dir, slugify, walk_files, Result};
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
    /// Negative triggers/exclude keywords frontmatter (maks 16, lowercase).
    pub negative_triggers: Vec<String>,
    /// Frasa kemampuan dari judul/bagian isi SKILL.md (indeks routing).
    pub capabilities: Vec<String>,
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
    // Block scalar YAML (`description: >`, `|-`, `>+`, ...): baris
    // terindentasi berikutnya adalah isi nilainya, bukan kunci baru.
    // Tanpa ini deskripsi tampil mentah ">" / "|-" di `list`.
    let mut block: Option<(String, bool)> = None; // (key, folded)
    for line in fm.lines() {
        let indented = line.starts_with(' ') || line.starts_with('\t');
        if let Some((key, folded)) = &block {
            if indented || line.trim().is_empty() {
                let part = line.trim();
                if !part.is_empty() {
                    let entry = map.entry(key.clone()).or_default();
                    if !entry.is_empty() {
                        entry.push(if *folded { ' ' } else { '\n' });
                    }
                    entry.push_str(part);
                }
                continue;
            }
            block = None;
        }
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
            let raw = v.trim();
            if is_block_scalar_header(raw) {
                current_key = Some(key.clone());
                map.insert(key.clone(), String::new());
                block = Some((key, raw.starts_with('>')));
                continue;
            }
            let val = raw.trim_matches(['"', '\'']).to_string();
            current_key = Some(key.clone());
            map.insert(key, val);
        } else if indented {
            // Kelanjutan nilai polos multi-baris.
            if let Some(k) = &current_key {
                let entry = map.entry(k.clone()).or_default();
                if !entry.is_empty() {
                    entry.push(' ');
                }
                entry.push_str(trimmed);
            }
        }
    }
    (map, body)
}

/// Header block scalar YAML: `>`, `|`, dengan chomping/indent opsional
/// (`>-`, `|+`, `>2`, `|-3`, ...).
fn is_block_scalar_header(v: &str) -> bool {
    let mut chars = v.chars();
    match chars.next() {
        Some('>') | Some('|') => {}
        _ => return false,
    }
    chars.all(|c| matches!(c, '+' | '-') || c.is_ascii_digit())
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

/// Negative triggers dari peta frontmatter: `negative_triggers` +
/// `exclude_keywords`, daftar koma/`[..]`/baris `- item`, lowercase,
/// dedup, maks 16 entri, entri >40 char dibuang (bukan dipotong).
pub fn negative_from_frontmatter(fm: &BTreeMap<String, String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for k in ["negative_triggers", "exclude_keywords"] {
        if let Some(v) = fm.get(k) {
            for entry in split_list(v) {
                let norm = entry
                    .to_lowercase()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if !norm.is_empty()
                    && norm.chars().count() <= 40
                    && !out.contains(&norm)
                    && out.len() < 16
                {
                    out.push(norm);
                }
            }
        }
    }
    out
}

/// Negative triggers langsung dari teks SKILL.md (backfill instalasi lama
/// tanpa pindai ulang; isi tidak berubah, hash tidak tersentuh).
pub fn parse_negative_triggers(skill_md_text: &str) -> Vec<String> {
    let (fm, _) = parse_frontmatter(skill_md_text);
    negative_from_frontmatter(&fm)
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
    let negative_triggers = negative_from_frontmatter(&fm);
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
        negative_triggers,
        capabilities: extract_capabilities(body),
        frontmatter: fm,
    })
}

const GENERIC_HEADINGS: &[&str] = &[
    "setup",
    "prerequisites",
    "overview",
    "installation",
    "install",
    "usage",
    "examples",
    "example",
    "notes",
    "note",
    "known pitfalls",
    "pitfalls",
    "quick reference",
    "reference",
    "tool discovery",
    "core workflow pattern",
    "core workflows",
    "workflows",
    "workflow",
    "introduction",
    "getting started",
    "configuration",
    "requirements",
    "features",
    "capabilities",
    "when to use",
    "how to use",
    "instructions",
    "guidelines",
    "best practices",
    "tips",
    "troubleshooting",
    "faq",
    "license",
    "contributing",
    "resources",
    "supporting files",
    "files",
    "scripts",
    "tools",
    "available tools",
    "step 1",
    "step 2",
    "step 3",
    "step 4",
    "step 5",
    "discover available tools",
    "check connection",
    "execute tools",
    "common patterns",
    "multi-step workflows",
    "search before action",
    "pagination",
    "error handling",
    "batch operations",
    "common rationalizations",
    "when to use this skill",
    "quick start",
    "red flags",
    "the process",
    "common tasks",
    "common mistakes",
    "common pitfall",
    "reference files",
];

/// Frasa kemampuan dari isi SKILL.md: judul bagian spesifik + baris
/// "Use when/for/to ..." di badan. Judul generik (Setup, Usage, dst)
/// dibuang karena tidak membedakan skill. Maks 12 frasa, deterministik.
/// Ini sinyal fungsi untuk skill bernama layanan yang deskripsinya generik.
pub fn extract_capabilities(body: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let push = |phrase: &str, out: &mut Vec<String>| {
        let clean = phrase
            .trim()
            .trim_matches(['#', '*', '`', ':', '-', ' '])
            .to_lowercase();
        let clean: String = clean.split_whitespace().collect::<Vec<_>>().join(" ");
        let clean = match clean.split_once(": ") {
            Some((head, rest))
                if head.starts_with("step ") && head[5..].chars().all(|c| c.is_ascii_digit()) =>
            {
                rest.to_string()
            }
            _ => clean,
        };
        if clean.len() >= 8
            && clean.len() <= 90
            && !GENERIC_HEADINGS.contains(&clean.as_str())
            && !out.contains(&clean)
        {
            out.push(clean);
        }
    };
    let mut in_code = false;
    for line in body.lines() {
        if out.len() >= 12 {
            break;
        }
        let t = line.trim();
        if t.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        if let Some(h) = t.strip_prefix("### ").or_else(|| t.strip_prefix("## ")) {
            // Buang penomoran awal "1. Run an Actor" -> "run an actor".
            let h = h.trim();
            let h = match h.split_once(". ") {
                Some((num, rest)) if num.chars().all(|c| c.is_ascii_digit()) => rest,
                _ => h,
            };
            push(h, &mut out);
        }
    }
    out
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
    fn description_block_scalar_diurai() {
        for (header, want) in [
            (">", "Baris pertama deskripsi dan kelanjutannya."),
            (">-", "Baris pertama deskripsi dan kelanjutannya."),
            ("|-", "Baris pertama deskripsi\n dan kelanjutannya."),
            ("|", "Baris pertama deskripsi\n dan kelanjutannya."),
        ] {
            let content = format!(
                "---\nname: demo\ndescription: {header}\n  Baris pertama deskripsi\n  dan kelanjutannya.\ntags: [ui]\n---\n# Demo\nIsi.\n"
            );
            // Literal mempertahankan newline; folded menggabung spasi.
            let want = want.replace("\n ", "\n");
            let (base, skill) = tmp_skill(&content);
            let meta = parse_skill(&base, &skill).unwrap();
            assert_eq!(meta.description, want, "header {header}");
            assert_eq!(meta.tags, vec!["ui"], "kunci sesudah block scalar");
            fs::remove_dir_all(&base).ok();
        }
    }
    #[test]
    fn capabilities_skip_generic_headings() {
        let body = "## Setup\n\nx\n\n## Extract Text from Scanned PDFs\n\ny\n\n### Step 1: Discover Available Tools\n\nz\n\n### 2. Run an Actor\n";
        let caps = extract_capabilities(body);
        assert_eq!(caps, vec!["extract text from scanned pdfs", "run an actor"]);
    }
    #[test]
    fn parse_without_frontmatter_toleran() {
        let (base, skill) = tmp_skill("# Tanpa Metadata\n\nParagraf pertama yang menjelaskan kegunaan skill ini dengan cukup rinci.\n");
        let meta = parse_skill(&base, &skill).unwrap();
        assert!(meta.metadata_incomplete);
        assert!(!meta.description.is_empty());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn parse_negative_triggers_frontmatter() {
        let (base, skill) = tmp_skill(
            "---\nname: pdf\ndescription: PDF docs.\nnegative_triggers: [Spreadsheet, excel, csv]\nexclude_keywords: invoice, billing\n---\n# PDF\nIsi cukup panjang untuk metadata.\n",
        );
        let meta = parse_skill(&base, &skill).unwrap();
        assert_eq!(
            meta.negative_triggers,
            vec!["spreadsheet", "excel", "csv", "invoice", "billing"]
        );
        fs::remove_dir_all(&base).ok();
        // Daftar baris "- item", dedup, cap 16, entri >40 char dibuang.
        let mut fm =
            String::from("---\nname: x\ndescription: y cukup panjang.\nnegative_triggers:\n");
        for i in 0..20 {
            fm.push_str(&format!("  - Item{i}\n"));
        }
        fm.push_str(&format!(
            "  - {}\n  - item0\n---\n# X\nIsi.\n",
            "z".repeat(41)
        ));
        let (base, skill) = tmp_skill(&fm);
        let meta = parse_skill(&base, &skill).unwrap();
        assert_eq!(meta.negative_triggers.len(), 16);
        assert_eq!(meta.negative_triggers[0], "item0");
        fs::remove_dir_all(&base).ok();
        // Tanpa deklarasi = kosong (perilaku lama).
        assert!(parse_negative_triggers("# Tanpa frontmatter\n").is_empty());
    }
}
