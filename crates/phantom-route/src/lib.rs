//! Routing engine 3 lapis: trigger + embedding + keyword (blueprint §5).
//! Murni komputasi atas kandidat yang sudah lolos gerbang; crate ini tidak
//! tahu SQLite/MCP/CLI dan tidak pernah melihat skill karantina.
use phantomskill_core::RoutingConfig;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub description: String,
    pub tags: Vec<String>,
    pub triggers: Vec<String>,
    /// Negative triggers (frontmatter + override config): penalti skor
    /// bila tugas menyebutnya; bukan veto mutlak (spec v0.2.0 §4.1).
    #[serde(default)]
    pub negative_triggers: Vec<String>,
    /// Frasa kemampuan dari isi SKILL.md (judul bagian spesifik).
    pub capabilities: Vec<String>,
    pub est_tokens: usize,
    pub metadata_incomplete: bool,
    pub source_repo: String,
    pub overridden: bool,
    pub baselined: bool,
    pub risk_score: Option<i64>,
    pub severity: Option<String>,
    /// Vektor embedding skill (384 dim) bila sudah terindeks.
    #[serde(skip)]
    pub embedding: Option<Vec<f32>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectProfile {
    pub kind: String,
    pub languages: Vec<String>,
    pub frameworks: Vec<String>,
    pub markers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoredSkill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub score: f64,
    pub confidence: String,
    pub reason: String,
    pub est_tokens: usize,
    pub source_repo: String,
    pub overridden: bool,
    pub baselined: bool,
    pub risk_score: Option<i64>,
    pub severity: Option<String>,
    pub layers: LayerScores,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerScores {
    pub trigger: f64,
    pub embedding: Option<f64>,
    pub keyword: f64,
    /// Penalti negative triggers (<= 0; -0,12/kecocokan unik, cap -0,30).
    #[serde(default)]
    pub negative: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteOutcome {
    /// Korelasi route->load (diisi lapisan service, bukan matcher murni).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route_id: Option<String>,
    pub status: String, // selected | suggestions | no_match
    pub skills: Vec<ScoredSkill>,
    /// Aditif (P1-D): selalu 3 kandidat teratas (atau kurang bila
    /// kandidat memang kurang) dengan skor+alasan, apa pun statusnya.
    /// `skills`/`status` lama tidak berubah maknanya; pada no_match
    /// top_candidates hanya transparansi skor, bukan pilihan untuk dimuat.
    #[serde(default)]
    pub top_candidates: Vec<ScoredSkill>,
    pub withheld: Vec<serde_json::Value>,
    pub total_est_tokens: usize,
    pub token_budget: usize,
    pub embedding: String, // available | unavailable
    pub reason: String,
}

const STOPWORDS: &[&str] = &[
    // Inggris
    "the",
    "a",
    "an",
    "and",
    "or",
    "to",
    "of",
    "for",
    "in",
    "on",
    "with",
    "my",
    "me",
    "i",
    "you",
    "your",
    "this",
    "that",
    "it",
    "is",
    "are",
    "be",
    "please",
    "help",
    "make",
    "create",
    "build",
    "using",
    "use",
    "when",
    "before",
    "after",
    "into",
    "from",
    "our",
    "we",
    "need",
    "want",
    "can",
    "should",
    "will",
    "do",
    "does",
    "how",
    "what",
    "all",
    "any",
    // Indonesia
    "yang",
    "dan",
    "atau",
    "untuk",
    "dari",
    "dengan",
    "saya",
    "aku",
    "kamu",
    "ini",
    "itu",
    "di",
    "ke",
    "pada",
    "tolong",
    "bantu",
    "buatkan",
    "bikin",
    "buat",
    "pakai",
    "menggunakan",
    "agar",
    "supaya",
    "biar",
    "jangan",
    "tidak",
    "ada",
    "akan",
    "sudah",
    "lagi",
    "juga",
    "dalam",
    "secara",
    "sebelum",
    "sesudah",
    "setelah",
    "saat",
    "ketika",
    "bisa",
    "harus",
];

/// Kamus jembatan Bahasa Indonesia -> istilah Inggris teknis umum.
/// Lapis embedding AllMiniLML6V2Q berorientasi Inggris (Fase 0: top-1 ID
/// 41,7%); trigger/keyword memikul tugas Indonesia lewat padanan kata ini.
/// Ini kosakata teknis umum, bukan daftar jawaban korpus tertentu.
const ID_EN: &[(&str, &[&str])] = &[
    ("tampilan", &["frontend", "design", "ui", "visual"]),
    ("halaman", &["page", "landing", "web"]),
    ("utama", &["landing", "home"]),
    ("antarmuka", &["interface", "ui", "frontend"]),
    ("desain", &["design", "visual"]),
    ("gambar", &["image", "visual", "art", "canvas"]),
    ("seni", &["art", "artistic", "creative"]),
    ("poster", &["poster", "design", "canvas"]),
    ("tema", &["theme", "themes", "styling"]),
    ("warna", &["color", "theme", "palette"]),
    ("dokumen", &["document", "documents"]),
    ("surat", &["letter", "document", "writing"]),
    ("tulis", &["writing", "write", "authoring"]),
    ("menulis", &["writing", "write"]),
    ("presentasi", &["presentation", "slides", "pptx"]),
    ("slide", &["slides", "presentation"]),
    ("tabel", &["spreadsheet", "xlsx", "table"]),
    ("faktur", &["invoice", "billing"]),
    ("struk", &["receipt", "invoice"]),
    ("pajak", &["tax", "invoice"]),
    ("kasir", &["pos", "checkout", "retail"]),
    ("error", &["error", "debugging", "bug"]),
    ("gagal", &["failing", "failure", "debugging"]),
    ("perbaiki", &["fix", "debugging", "repair"]),
    ("perbaikan", &["fix", "debugging"]),
    ("akar", &["root", "cause", "debugging"]),
    ("masalah", &["problem", "debugging", "issue"]),
    ("tes", &["test", "testing", "tests"]),
    ("pengujian", &["testing", "test"]),
    ("rencana", &["plan", "planning"]),
    ("perencanaan", &["planning", "plan"]),
    ("rancang", &["design", "plan", "brainstorming"]),
    ("ide", &["idea", "brainstorming", "creative"]),
    ("tinjau", &["review", "reviewing"]),
    ("ulas", &["review"]),
    ("kode", &["code", "coding"]),
    ("fitur", &["feature", "implementation"]),
    ("selesai", &["completion", "complete", "finishing"]),
    ("klaim", &["claim", "verification"]),
    ("verifikasi", &["verification", "verify"]),
    ("bukti", &["evidence", "verification"]),
    ("cabang", &["branch", "git"]),
    ("gabung", &["merge", "branch", "finishing"]),
    ("kerja", &["work", "development"]),
    ("agen", &["agent", "subagent"]),
    ("paralel", &["parallel", "agents"]),
    ("bersamaan", &["parallel", "concurrent"]),
    ("tugas", &["task", "tasks"]),
    ("animasi", &["animation", "animated", "gif"]),
    ("bergerak", &["animated", "animation"]),
    ("video", &["video", "animation"]),
    ("musik", &["music", "audio", "sound"]),
    ("suara", &["audio", "sound"]),
    ("merek", &["brand", "branding", "guidelines"]),
    ("logo", &["logo", "brand"]),
    ("panduan", &["guidelines", "guide"]),
    ("komunikasi", &["communications", "internal"]),
    ("internal", &["internal", "communications"]),
    ("pengumuman", &["announcement", "communications"]),
    ("obrolan", &["chat", "slack", "messaging"]),
    ("pesan", &["message", "messaging", "chat"]),
    ("server", &["server", "mcp", "backend"]),
    ("alat", &["tool", "tools"]),
    ("peralatan", &["tool", "tools"]),
    ("keamanan", &["security", "secure"]),
    ("aman", &["security", "safe"]),
    ("data", &["data"]),
    ("berkas", &["file", "files", "document"]),
    ("arsip", &["archive", "file"]),
    ("laporan", &["report", "document"]),
    ("ringkasan", &["summary", "summarize"]),
    ("terjemah", &["translate", "translation"]),
    ("bahasa", &["language"]),
    ("belajar", &["learning", "learn"]),
    ("latihan", &["exercise", "practice"]),
    ("jadwal", &["schedule", "calendar"]),
    ("rapat", &["meeting", "calendar"]),
    ("sure", &["email"]),
    ("surel", &["email"]),
    ("lamaran", &["application", "resume", "cover"]),
    ("riwayat", &["resume", "history"]),
    ("pekerjaan", &["job", "work"]),
    ("toko", &["shop", "store", "retail"]),
    ("jualan", &["sales", "selling", "shop"]),
    ("pelanggan", &["customer", "customers"]),
    ("produk", &["product"]),
    ("situs", &["website", "web", "site"]),
    ("aplikasi", &["app", "application", "web"]),
    ("ponsel", &["mobile", "phone"]),
    ("seluler", &["mobile"]),
    ("basis", &["database"]),
    ("kirim", &["send", "sending"]),
    ("unduh", &["download"]),
    ("unggah", &["upload"]),
    ("cetak", &["print", "printing"]),
    ("rapikan", &["organize", "clean", "organizer"]),
    ("susun", &["organize", "create", "build"]),
    ("olah", &["process", "processing"]),
    ("ekstrak", &["extract", "extraction"]),
    ("isi", &["content", "fill"]),
    ("formulir", &["form", "forms"]),
    ("tanda", &["sign", "signature"]),
    ("tangan", &["signature"]),
    ("gabungkan", &["merge", "combine"]),
    ("pisah", &["split", "separate"]),
    ("putar", &["rotate", "rotation"]),
    ("perkecil", &["compress", "reduce"]),
    ("perbesar", &["enlarge", "scale"]),
    ("khas", &["distinctive", "unique"]),
    ("kuat", &["strong", "bold"]),
    ("generik", &["generic"]),
    ("tipografi", &["typography"]),
    ("berantakan", &["messy", "organize"]),
    ("persiapan", &["preparation", "prepare"]),
    ("pertama", &["first"]),
    ("dulu", &["first", "before"]),
    ("baru", &["new"]),
    ("lama", &["old", "existing"]),
    ("cepat", &["fast", "quick"]),
    ("lambat", &["slow", "performance"]),
    ("kinerja", &["performance"]),
    ("optimalkan", &["optimize", "performance"]),
    ("aksesibilitas", &["accessibility", "a11y"]),
    ("akses", &["access", "accessibility"]),
    ("pengguna", &["user", "users"]),
    ("pengalaman", &["experience", "ux"]),
    // Kosakata teknis/kerja umum (diagnosis eval kebutuhan murni 12 Des 2026:
    // miss ID didominasi kata umum yang belum ada di kamus, bukan nama layanan).
    ("pindaian", &["scanned", "scan", "pdf"]),
    ("teks", &["text"]),
    ("peramban", &["browser", "web"]),
    ("sungguhan", &["real", "actual"]),
    ("tangkapan", &["screenshot", "capture"]),
    ("layar", &["screen", "screenshot"]),
    ("pembayaran", &["payment", "checkout", "billing"]),
    ("proposal", &["proposal", "document"]),
    ("teknis", &["technical"]),
    ("bersama", &["together", "coauthoring", "collaborative"]),
    ("argumen", &["argument", "structure"]),
    ("bagian", &["section", "part"]),
    ("jalankan", &["execute", "run", "executing"]),
    ("pelaksanaan", &["execution", "implementation", "executing"]),
    ("tertulis", &["written", "plan"]),
    ("titik", &["checkpoint", "point"]),
    ("umpan", &["feedback"]),
    ("balik", &["feedback", "review"]),
    ("menilai", &["evaluate", "assess", "review"]),
    ("memutuskan", &["decide", "decision"]),
    ("diubah", &["change", "changes"]),
    ("mengklaim", &["claim", "claiming"]),
    ("pemeriksaan", &["check", "verification", "checks"]),
    ("tunjukkan", &["show", "evidence"]),
    ("ruang", &["workspace", "space"]),
    ("ruangan", &["room", "indoor"]),
    ("terpisah", &["isolated", "separate", "worktree"]),
    ("mengganggu", &["touching", "disturb"]),
    ("salinan", &["checkout", "copy"]),
    (
        "penyelidikan",
        &["investigation", "investigations", "debugging"],
    ),
    ("berdiri", &["independent"]),
    ("sendiri", &["independent", "own"]),
    ("pesaing", &["competitor", "competitors", "competitive"]),
    ("kampanye", &["campaign", "campaigns"]),
    ("iklan", &["ads", "advertising", "ad"]),
    ("kelola", &["manage", "management", "operations"]),
    ("repositori", &["repository", "repositories"]),
    ("citra", &["image", "images"]),
    ("kontainer", &["container", "docker"]),
    ("alur", &["pipeline", "workflow", "flow"]),
    ("rekrutmen", &["recruiting", "recruitment", "hiring"]),
    ("kandidat", &["candidate", "candidates"]),
    ("lowongan", &["job", "postings", "opportunities"]),
    ("pemasaran", &["marketing"]),
    ("segmen", &["segment", "segmentation"]),
    ("analisis", &["analytics", "analysis", "analyze"]),
    ("lacak", &["track", "tracking"]),
    ("transaksi", &["transactions", "transaction"]),
    ("kartu", &["card"]),
    ("perusahaan", &["corporate", "company"]),
    ("penggantian", &["reimbursements", "reimbursement"]),
    ("pengeluaran", &["expenses", "expense"]),
    ("karyawan", &["employee", "employees"]),
    ("stiker", &["gif", "sticker", "animated"]),
    ("rekan", &["coworkers", "team", "colleagues"]),
    ("bug", &["bug", "debugging"]),
    ("kumpulkan", &["collect", "scraping", "extract"]),
    ("daftar", &["listings", "list", "enroll"]),
    ("kumpulan", &["dataset", "collection"]),
    ("simpan", &["save", "store"]),
    ("tahap", &["stage", "stages", "pipeline"]),
    ("membersihkan", &["clean", "cleanup"]),
    ("menggabungkannya", &["merge", "integrate", "finishing"]),
    ("kebutuhannya", &["requirements"]),
    ("diterima", &["received", "receiving"]),
    ("buktinya", &["evidence"]),
    ("sekarang", &["current"]),
    ("spesifikasi", &["specification", "spec"]),
    ("rinci", &["detailed", "detail"]),
    ("mengkode", &["coding", "code"]),
    ("fiturnya", &["feature"]),
    ("pengujiannya", &["testing", "tests"]),
];

pub fn tokenize(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 2 && !STOPWORDS.contains(t))
        .map(|t| t.to_string())
        .collect()
}

/// Bentuk dasar kasar kata Indonesia: lepas akhiran -nya/-kan/-an/-i dan
/// awalan me-/meng-/mem-/men-/ber-/ter-/pe-/peng-/pem-/pen-/di-/ke-/se-.
/// Hanya untuk pencarian kamus jembatan, bukan stemming linguistik penuh.
fn id_stems(tok: &str) -> Vec<String> {
    let mut forms = vec![tok.to_string()];
    let base = tok;
    for suf in ["nya", "kan", "an", "i"] {
        if let Some(b) = base.strip_suffix(suf) {
            if b.len() >= 3 {
                forms.push(b.to_string());
                break;
            }
        }
    }
    for form in forms.clone() {
        for pre in [
            "meng", "peng", "mem", "pem", "men", "pen", "me", "ber", "ter", "pe", "di", "ke", "se",
        ] {
            if let Some(b) = form.strip_prefix(pre) {
                if b.len() >= 3 {
                    forms.push(b.to_string());
                    // meN- menelan konsonan awal: menulis->tulis, memakai->pakai.
                    for c in ["t", "p", "s", "k"] {
                        forms.push(format!("{c}{b}"));
                    }
                }
            }
        }
    }
    forms.sort();
    forms.dedup();
    forms
}

fn id_en_lookup(tok: &str) -> Vec<&'static str> {
    // Kecocokan persis menang atas stemming: ruangan (room) bukan
    // ruang (workspace), walau bentuk dasarnya sama.
    for (id, ens) in ID_EN {
        if tok == *id {
            return ens.to_vec();
        }
    }
    let stems = id_stems(tok);
    let mut out = Vec::new();
    for (id, ens) in ID_EN {
        if stems.iter().any(|f| f == id) {
            out.extend(ens.iter().copied());
        }
    }
    out
}

/// Sinonim Inggris umum (P1-D): ekspansi query ringan supaya kata tugas
/// yang berbeda dari kata tag/trigger/deskripsi skill tetap bertemu
/// (deck->slides, excel->spreadsheet, debug->debugging). Kosakata
/// teknis/kerja umum, bukan daftar jawaban korpus tertentu. Ekspansi
/// hanya menambah token tugas; skor lapis dan ambang tidak berubah.
const EN_SYN: &[(&str, &[&str])] = &[
    ("deck", &["slides", "presentation"]),
    ("slides", &["presentation", "deck"]),
    ("presentation", &["slides", "pptx"]),
    ("excel", &["spreadsheet"]),
    ("spreadsheet", &["excel"]),
    ("csv", &["spreadsheet"]),
    ("tables", &["spreadsheet"]),
    ("invoice", &["billing"]),
    ("billing", &["invoice"]),
    ("receipt", &["invoice"]),
    ("payment", &["checkout"]),
    ("checkout", &["payment", "pos"]),
    ("debug", &["debugging"]),
    ("debugging", &["debug"]),
    ("bug", &["debugging", "error"]),
    ("fix", &["debugging", "repair"]),
    ("troubleshoot", &["debugging"]),
    ("test", &["testing", "tests"]),
    ("testing", &["test", "tests"]),
    ("review", &["reviewing"]),
    ("audit", &["inspect"]),
    ("homepage", &["landing", "website"]),
    ("website", &["web", "site"]),
    ("site", &["website", "web"]),
    ("landing", &["homepage", "website"]),
    ("frontend", &["ui", "interface"]),
    ("backend", &["server", "api"]),
    ("api", &["integration"]),
    ("image", &["picture", "photo"]),
    ("picture", &["image", "photo"]),
    ("photo", &["image", "picture"]),
    ("poster", &["canvas"]),
    ("animation", &["animated", "gif"]),
    ("animated", &["animation", "gif"]),
    ("brand", &["branding", "guidelines"]),
    ("branding", &["brand", "logo"]),
    ("theme", &["themes", "styling"]),
    ("styling", &["theme", "css"]),
    ("email", &["mail", "inbox"]),
    ("mail", &["email", "inbox"]),
    ("inbox", &["email", "message"]),
    ("calendar", &["schedule", "agenda"]),
    ("schedule", &["calendar", "scheduling"]),
    ("meeting", &["calendar", "agenda"]),
    ("database", &["sql", "schema"]),
    ("sql", &["database", "query"]),
    ("security", &["secure"]),
    ("auth", &["authentication", "login"]),
    ("deploy", &["deployment", "release"]),
    ("deployment", &["deploy", "release"]),
    ("chart", &["graph", "visualization"]),
    ("graph", &["chart", "visualization"]),
    ("analytics", &["analysis", "metrics"]),
    ("extract", &["extraction", "parse"]),
    ("scrape", &["scraping", "extract"]),
    ("merge", &["combine", "join"]),
    ("split", &["separate", "divide"]),
    ("convert", &["conversion", "transform"]),
    ("compress", &["reduce", "shrink"]),
    ("translate", &["translation", "localize"]),
    ("translation", &["translate", "language"]),
    ("resume", &["cv"]),
    ("cv", &["resume"]),
    ("job", &["career", "hiring"]),
    ("marketing", &["advertising"]),
    ("campaign", &["marketing"]),
    ("sales", &["selling"]),
    ("customer", &["client", "customers"]),
    ("client", &["customer", "clients"]),
    ("shop", &["store", "retail"]),
    ("store", &["shop", "retail"]),
    ("mobile", &["phone"]),
    ("phone", &["mobile"]),
    ("automate", &["automation"]),
    ("automation", &["automate"]),
    ("plan", &["planning", "roadmap"]),
    ("planning", &["plan", "roadmap"]),
    ("roadmap", &["plan", "planning"]),
    ("write", &["writing", "authoring"]),
    ("writing", &["write", "draft"]),
    ("summarize", &["summary"]),
    ("summary", &["summarize"]),
    ("document", &["documents"]),
    ("search", &["lookup"]),
    ("browser", &["web"]),
    ("screenshot", &["capture", "screen"]),
];

fn en_synonyms(tok: &str) -> &'static [&'static str] {
    for (word, syns) in EN_SYN {
        if tok == *word {
            return syns;
        }
    }
    &[]
}

/// Token tugas + padanan Inggris untuk kata Indonesia yang dikenal +
/// sinonim Inggris umum. Token hasil ekspansi ID juga diperluas
/// sinonimnya (mis. tabel->spreadsheet->excel), dan sebaliknya token
/// sinonim adalah token tugas biasa untuk lapis trigger/tag/keyword:
/// inilah ekspansi trigger-tag-nya (tag "spreadsheet" bertemu tugas
/// "excel" tanpa mengubah data skill).
/// Token tugas + jembatan ID->EN saja, tanpa sinonim EN. Dipakai untuk
/// negative triggers: sinonim tidak boleh menciptakan hit negatif yang
/// tidak disebut user (tugas "invoice" saja bukan "invoice billing").
pub fn expand_task_tokens_base(task: &str) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = tokenize(task).into_iter().collect();
    for tok in tokenize(task) {
        for e in id_en_lookup(&tok) {
            out.insert(e.to_string());
        }
    }
    out
}

pub fn expand_task_tokens(task: &str) -> BTreeSet<String> {
    let mut out = expand_task_tokens_base(task);
    for tok in tokenize(task) {
        for e in en_synonyms(&tok) {
            out.insert(e.to_string());
        }
    }
    // Satu putaran lagi: sinonim dari token hasil jembatan ID->EN.
    let expanded: Vec<String> = out.iter().cloned().collect();
    for tok in expanded {
        for e in en_synonyms(&tok) {
            out.insert(e.to_string());
        }
    }
    out
}

/// Tugas diterjemahkan kata demi kata (urutan dipertahankan) untuk embedding:
/// daftar token alfabetis mengencerkan makna bagi model kecil.
fn translated_task(task: &str) -> String {
    task.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 2)
        .map(|t| {
            let ens = id_en_lookup(t);
            if ens.is_empty() {
                t.to_string()
            } else {
                ens.join(" ")
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Teks untuk embedding tugas: tugas asli + padanan Inggris (jembatan ID).
pub fn embedding_task_text(
    task: &str,
    hint: Option<&str>,
    profile: Option<&ProjectProfile>,
) -> String {
    let mut parts = vec![task.to_string()];
    let translated = translated_task(task);
    if translated != task.to_lowercase() {
        parts.push(translated);
    }
    if let Some(h) = hint {
        if !h.trim().is_empty() {
            parts.push(h.to_string());
        }
    }
    if let Some(p) = profile {
        let mut s = p.kind.clone();
        s.push(' ');
        s.push_str(&p.languages.join(" "));
        s.push(' ');
        s.push_str(&p.frameworks.join(" "));
        if !s.trim().is_empty() {
            parts.push(s);
        }
    }
    parts.join(". ")
}

pub fn cosine(a: &[f32], b: &[f32]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (mut dot, mut na, mut nb) = (0f64, 0f64, 0f64);
    for i in 0..a.len() {
        dot += a[i] as f64 * b[i] as f64;
        na += (a[i] as f64).powi(2);
        nb += (b[i] as f64).powi(2);
    }
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na.sqrt() * nb.sqrt())
    }
}

/// Kalibrasi cosine model kecil ke 0..1 (Fase 0: relevan ~0,3-0,6).
fn calibrate_cosine(cos: f64) -> f64 {
    ((cos - 0.02) / 0.55).clamp(0.0, 1.0)
}

fn name_tokens(name: &str) -> Vec<String> {
    name.split('-')
        .filter(|t| t.len() >= 2)
        .map(|t| t.to_string())
        .collect()
}

/// Turunkan trigger/tag indeks dari nama+deskripsi (indexer penuh Fase 2).
/// Trigger turunan = frasa nama + kata kunci deskripsi yang khas;
/// tag turunan hanya bila frontmatter tidak memberi tag.
pub fn derive_triggers(name: &str, description: &str, explicit: &[String]) -> Vec<String> {
    let mut out: Vec<String> = explicit.to_vec();
    let phrase = name.replace('-', " ");
    if !phrase.is_empty() && !out.contains(&phrase) {
        out.push(phrase);
    }
    // Frasa sesudah "use when/for/to" di deskripsi adalah pemicu alami penulis skill.
    let lower = description.to_lowercase();
    for marker in [
        "use when ",
        "use for ",
        "use to ",
        "when the user ",
        "when user ",
    ] {
        if let Some(pos) = lower.find(marker) {
            let rest = &description[pos + marker.len()..];
            let phrase: String = rest
                .chars()
                .take(80)
                .take_while(|c| *c != '.' && *c != '\n')
                .collect();
            let phrase = phrase.trim().trim_end_matches(',').to_lowercase();
            if phrase.len() >= 8 && !out.contains(&phrase) {
                out.push(phrase);
            }
        }
    }
    out
}

pub fn derive_tags(name: &str, description: &str, explicit: &[String]) -> Vec<String> {
    if !explicit.is_empty() {
        return explicit.to_vec();
    }
    let mut tags: Vec<String> = name_tokens(name);
    let desc_tokens = tokenize(description);
    let mut freq: BTreeMap<String, usize> = BTreeMap::new();
    for t in desc_tokens {
        if t.len() >= 4 {
            *freq.entry(t).or_default() += 1;
        }
    }
    let mut by_freq: Vec<(String, usize)> = freq.into_iter().collect();
    by_freq.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (t, _) in by_freq.into_iter().take(6) {
        if !tags.contains(&t) {
            tags.push(t);
        }
    }
    tags
}

struct LayerDetail {
    trigger: f64,
    keyword: f64,
    matched: Vec<String>,
}

fn layer_scores(
    task: &str,
    task_tokens: &BTreeSet<String>,
    base_tokens: &BTreeSet<String>,
    c: &Candidate,
) -> LayerDetail {
    let task_lower = task.to_lowercase();
    let mut matched: Vec<String> = Vec::new();
    // --- Trigger ---
    let mut trigger = 0f64;
    for trig in &c.triggers {
        let t = trig.to_lowercase();
        if t.len() >= 4 && task_lower.contains(&t) {
            trigger = trigger.max(1.0);
            matched.push(format!("pemicu \"{trig}\""));
        } else {
            // Kecocokan token frasa pemicu (termasuk padanan ID->EN).
            let trig_tokens: Vec<String> = tokenize(&t);
            if trig_tokens.len() >= 2 {
                let hit = trig_tokens
                    .iter()
                    .filter(|x| task_tokens.contains(*x))
                    .count();
                let ratio = hit as f64 / trig_tokens.len() as f64;
                if ratio >= 0.6 && hit >= 2 {
                    trigger = trigger.max(0.55 + 0.45 * ratio);
                    if matched.len() < 3 {
                        matched.push(format!("pemicu \"{trig}\""));
                    }
                }
            }
        }
    }
    for cap in &c.capabilities {
        let cap_tokens: Vec<String> = tokenize(cap);
        if cap_tokens.len() >= 2 {
            let hit = cap_tokens
                .iter()
                .filter(|x| task_tokens.contains(*x))
                .count();
            let ratio = hit as f64 / cap_tokens.len() as f64;
            if ratio >= 0.6 && hit >= 2 {
                trigger = trigger.max(0.45 + 0.40 * ratio);
                if matched.len() < 3 {
                    matched.push(format!("kemampuan \"{cap}\""));
                }
            }
        }
    }
    // Nama skill adalah identitas, bukan sinonim: tugas "excel" tidak
    // sama dengan menyebut skill bernama "spreadsheet". Name-match
    // hanya token base (jembatan ID tetap berlaku); tag/trigger/keyword
    // di bawah memakai token ter-ekspansi sinonim.
    let ntoks = name_tokens(&c.name);
    if !ntoks.is_empty() {
        let hit: Vec<&String> = ntoks.iter().filter(|x| base_tokens.contains(*x)).collect();
        if !hit.is_empty() {
            let ratio = hit.len() as f64 / ntoks.len() as f64;
            trigger = trigger.max(0.45 + 0.55 * ratio);
            matched.push(format!(
                "skill name match ({})",
                hit.iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    for tag in &c.tags {
        let tl = tag.to_lowercase();
        if task_tokens.contains(&tl) {
            trigger = trigger.max(0.6);
            if matched.len() < 3 {
                matched.push(format!("tag \"{tag}\""));
            }
        }
    }
    // --- Keyword: tumpang tindih token nama(3x)+tag(2x)+deskripsi(1x) ---
    let mut weights: BTreeMap<String, f64> = BTreeMap::new();
    for t in name_tokens(&c.name) {
        *weights.entry(t).or_default() += 3.0;
    }
    for tag in &c.tags {
        for t in tokenize(tag) {
            *weights.entry(t).or_default() += 2.0;
        }
    }
    for t in tokenize(&c.description) {
        *weights.entry(t).or_default() += 1.0;
    }
    for cap in &c.capabilities {
        for t in tokenize(cap) {
            *weights.entry(t).or_default() += 1.5;
        }
    }
    let total: f64 = weights.values().sum();
    let hit_weight: f64 = weights
        .iter()
        .filter(|(t, _)| task_tokens.contains(*t))
        .map(|(_, w)| *w)
        .sum();
    let keyword = if total > 0.0 {
        (hit_weight / total.sqrt() / 2.5).clamp(0.0, 1.0)
    } else {
        0.0
    };
    LayerDetail {
        trigger: trigger.clamp(0.0, 1.0),
        keyword,
        matched,
    }
}

/// Penalti negative triggers: -0,12 per kecocokan unik, cap total -0,30.
/// Kecocokan memakai token tugas terperluas (jembatan ID->EN): entri
/// satu kata cocok bila tokennya ada; entri multi-kata cocok bila frasa
/// persis ada di tugas ATAU semua tokennya ada di token terperluas
/// (mis. "invoice billing" vs tugas "faktur"). Bukan veto mutlak.
pub fn negative_penalty(
    task: &str,
    task_tokens: &BTreeSet<String>,
    negative_triggers: &[String],
) -> (f64, Vec<String>) {
    let task_lower = task.to_lowercase();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut matched: Vec<String> = Vec::new();
    for entry in negative_triggers {
        let norm = entry
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if norm.is_empty() || !seen.insert(norm.clone()) {
            continue;
        }
        let toks = tokenize(&norm);
        let hit = if toks.is_empty() {
            task_lower.contains(&norm)
        } else if toks.len() == 1 {
            task_tokens.contains(&toks[0])
        } else {
            task_lower.contains(&norm) || toks.iter().all(|x| task_tokens.contains(x))
        };
        if hit {
            matched.push(norm);
        }
    }
    let penalty = (-0.12 * matched.len() as f64).max(-0.30);
    (penalty, matched)
}

fn profile_bonus(profile: Option<&ProjectProfile>, c: &Candidate) -> (f64, Option<String>) {
    let Some(p) = profile else { return (0.0, None) };
    let hay: BTreeSet<String> = tokenize(&format!(
        "{} {} {}",
        c.name.replace('-', " "),
        c.description,
        c.tags.join(" ")
    ))
    .into_iter()
    .collect();
    let mut hits = Vec::new();
    for term in p
        .frameworks
        .iter()
        .chain(p.languages.iter())
        .chain(std::iter::once(&p.kind))
    {
        for t in tokenize(term) {
            if hay.contains(&t) && !hits.contains(&t) {
                hits.push(t);
            }
        }
    }
    if hits.is_empty() {
        (0.0, None)
    } else {
        (
            (0.04 * hits.len() as f64).min(0.10),
            Some(format!("project profile match ({})", hits.join(", "))),
        )
    }
}

/// Penyesuaian riwayat belajar lokal, dibatasi ±0,05, meluruh half-life.
pub fn learning_adjustment(
    events: &[(String, String, i64)],
    skill_id: &str,
    now_epoch: i64,
    half_life_days: u64,
) -> f64 {
    let mut adj = 0f64;
    for (event, sid, ts) in events {
        if sid != skill_id {
            continue;
        }
        let age_days = ((now_epoch - ts).max(0) as f64) / 86400.0;
        let decay = 0.5f64.powf(age_days / half_life_days.max(1) as f64);
        let w = match event.as_str() {
            // Atribusi route->load lebih kuat dari load manual (spec §4.2).
            "selected_accepted" | "suggestion_chosen" => 0.03,
            "manual_load" => 0.01,
            "suggestion_rejected" | "loaded_not_used" => -0.02,
            _ => 0.0,
        };
        adj += w * decay;
    }
    adj.clamp(-0.05, 0.05)
}

pub struct RouteRequest<'a> {
    pub task: &'a str,
    pub context_hint: Option<&'a str>,
    pub profile: Option<&'a ProjectProfile>,
    pub max_skills: usize,
    pub token_budget: usize,
    pub task_embedding: Option<&'a [f32]>,
    pub learning: &'a [(String, String, i64)],
    pub now_epoch: i64,
    pub half_life_days: u64,
}

/// Inti matcher. `candidates` hanya skill lolos gerbang (pemanggil menjamin).
pub fn route(candidates: &[Candidate], cfg: &RoutingConfig, req: &RouteRequest) -> RouteOutcome {
    let budget = req.token_budget.max(1);
    let effective = ((budget as f64) * (1.0 - cfg.budget_safety_margin.clamp(0.0, 0.5))) as usize;
    let task_text = match req.context_hint {
        Some(h) if !h.trim().is_empty() => format!("{} {}", req.task, h),
        _ => req.task.to_string(),
    };
    let task_tokens = expand_task_tokens(&task_text);
    let negative_tokens = expand_task_tokens_base(&task_text);
    let embedding_available =
        req.task_embedding.is_some() && candidates.iter().any(|c| c.embedding.is_some());

    let mut scored: Vec<(ScoredSkill, Vec<String>)> = candidates
        .iter()
        .map(|c| {
            let layers = layer_scores(&task_text, &task_tokens, &negative_tokens, c);
            let emb = match (req.task_embedding, &c.embedding) {
                (Some(t), Some(s)) => Some(calibrate_cosine(cosine(t, s))),
                _ => None,
            };
            // Kalibrasi Fase 2: rata-rata berbobot blueprint (0,45/0,40/0,15)
            // mengencerkan satu lapis kuat sampai di bawah ambang (tugas EN
            // landing page: embedding kuat, trigger 0 -> no_match). Dipakai
            // noisy-OR antar-lapis dengan bobot lapis yang sama urutannya:
            // satu lapis sangat kuat cukup, lapis lemah tetap tidak memaksa.
            let mut score = if embedding_available {
                // Skill tanpa vektor: skor embedding netral-rendah, bukan nol mutlak.
                let e = emb.unwrap_or(0.15);
                1.0 - (1.0 - 0.90 * layers.trigger)
                    * (1.0 - 0.85 * e)
                    * (1.0 - 0.50 * layers.keyword)
            } else {
                1.0 - (1.0 - 0.90 * layers.trigger) * (1.0 - 0.60 * layers.keyword)
            };
            // Penalti negative sesudah noisy-OR, sebelum ambang (§4.1).
            let (negative, negative_matched) =
                negative_penalty(&task_text, &negative_tokens, &c.negative_triggers);
            score += negative;
            let (bonus, bonus_reason) = profile_bonus(req.profile, c);
            score += bonus;
            score += learning_adjustment(req.learning, &c.id, req.now_epoch, req.half_life_days);
            if c.metadata_incomplete {
                score -= 0.05;
            }
            score = score.clamp(0.0, 1.0);
            let mut reasons = layers.matched.clone();
            for n in negative_matched.iter().take(3) {
                reasons.push(format!("penalized: negative trigger '{n}'"));
            }
            if let Some(r) = bonus_reason {
                reasons.push(r);
            }
            if reasons.is_empty() {
                if emb.map(|e| e >= 0.4).unwrap_or(false) {
                    reasons.push("semantic similarity with the skill description".into());
                } else if layers.keyword > 0.1 {
                    reasons.push("task keywords match the description".into());
                }
            }
            (
                ScoredSkill {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    description: c.description.clone(),
                    score,
                    confidence: String::new(),
                    reason: if reasons.is_empty() {
                        "low relevance".into()
                    } else {
                        reasons.join("; ")
                    },
                    est_tokens: c.est_tokens,
                    source_repo: c.source_repo.clone(),
                    overridden: c.overridden,
                    baselined: c.baselined,
                    risk_score: c.risk_score,
                    severity: c.severity.clone(),
                    layers: LayerScores {
                        trigger: layers.trigger,
                        embedding: emb,
                        keyword: layers.keyword,
                        negative,
                    },
                },
                c.tags.clone(),
            )
        })
        .collect();
    // Tie-breaking deterministik: skor -> trigger -> token kecil -> id.
    scored.sort_by(|a, b| {
        b.0.score
            .partial_cmp(&a.0.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(
                b.0.layers
                    .trigger
                    .partial_cmp(&a.0.layers.trigger)
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
            .then(a.0.est_tokens.cmp(&b.0.est_tokens))
            .then(a.0.id.cmp(&b.0.id))
    });

    // Aditif: 3 teratas selalu dilaporkan dengan skor+alasan.
    let top_candidates: Vec<ScoredSkill> = scored
        .iter()
        .take(3)
        .map(|(s, _)| {
            let mut s = s.clone();
            s.confidence = if s.score >= cfg.confidence_threshold {
                "high"
            } else if s.score >= cfg.suggestion_threshold {
                "medium"
            } else {
                "low"
            }
            .into();
            s
        })
        .collect();
    let max_skills = req.max_skills.clamp(1, 3).min(cfg.max_skills.max(1));
    let top = scored.first().map(|s| s.0.score).unwrap_or(0.0);
    let second = scored.get(1).map(|s| s.0.score).unwrap_or(0.0);
    let confident = top >= 0.75 || (top >= cfg.confidence_threshold && top - second >= 0.08);
    let mut withheld: Vec<serde_json::Value> = Vec::new();

    // P1-D: skor terbaik di bawah ambang kepercayaan DAN tanpa hit
    // keyword/trigger pada kandidat teratas (hanya embedding/riwayat/
    // profil yang mengangkatnya) = no_match, bukan pilihan lemah.
    // Saran lama 0,35-0,55 dengan hit keyword/trigger tetap suggestions.
    let top_has_hit = scored
        .first()
        .map(|s| s.0.layers.trigger > 0.0 || s.0.layers.keyword > 0.0)
        .unwrap_or(false);
    let weak_without_hit = top < cfg.confidence_threshold && !top_has_hit;
    if candidates.is_empty() || top < cfg.suggestion_threshold || weak_without_hit {
        return RouteOutcome {
            route_id: None,
            status: "no_match".into(),
            skills: Vec::new(),
            top_candidates,
            withheld,
            total_est_tokens: 0,
            token_budget: budget,
            embedding: if embedding_available {
                "available"
            } else {
                "unavailable"
            }
            .into(),
            reason: if candidates.is_empty() {
                "no scan-approved skills yet; run phantomskill sync".into()
            } else if weak_without_hit && top >= cfg.suggestion_threshold {
                "best candidate is below the confidence threshold with no keyword/trigger hit; work without a skill or search with phantom_search (top_candidates shows the closest scores)".into()
            } else {
                "no scan-approved skill is relevant enough; work without a skill or search with phantom_search".into()
            },
        };
    }

    if !confident {
        let mut skills: Vec<ScoredSkill> = scored
            .into_iter()
            .filter(|s| s.0.score >= cfg.suggestion_threshold)
            .take(3)
            .map(|s| s.0)
            .collect();
        for s in &mut skills {
            s.confidence = "medium".into();
        }
        let total: usize = skills.iter().map(|s| s.est_tokens).sum();
        return RouteOutcome {
            route_id: None,
            status: "suggestions".into(),
            skills,
            top_candidates,
            withheld,
            total_est_tokens: total,
            token_budget: budget,
            embedding: if embedding_available {
                "available"
            } else {
                "unavailable"
            }
            .into(),
            reason: "several close candidates; pick the best match, do not load them all".into(),
        };
    }

    // selected: teratas + pendamping >=0,60, tanpa konflik tag sama, muat budget.
    // Ambang pendamping dikalibrasi Fase 3 (korpus 239 skill): 8 pendamping
    // skor 0,50–0,60 semuanya bukan skill benar (10.824 token terbuang),
    // pendamping benar terendah 0,751.
    let mut chosen: Vec<ScoredSkill> = Vec::new();
    let mut chosen_tags: Vec<Vec<String>> = Vec::new();
    let mut total = 0usize;
    for (s, tags) in scored {
        if chosen.len() >= max_skills {
            break;
        }
        if !chosen.is_empty() && s.score < 0.60 {
            continue;
        }
        let conflict = chosen_tags
            .iter()
            .any(|ct| ct.iter().any(|t| tags.contains(t)) && !tags.is_empty());
        if conflict && !chosen.is_empty() {
            withheld.push(serde_json::json!({"id": s.id, "withheld": "conflict",
                "reason": "same category/tag as the selected skill"}));
            continue;
        }
        if total + s.est_tokens > effective && !chosen.is_empty() {
            withheld.push(serde_json::json!({"id": s.id, "withheld": "token_budget",
                "est_tokens": s.est_tokens}));
            continue;
        }
        total += s.est_tokens;
        chosen_tags.push(tags);
        chosen.push(s);
    }
    for s in &mut chosen {
        s.confidence = if s.score >= cfg.confidence_threshold {
            "high"
        } else {
            "medium"
        }
        .into();
    }
    RouteOutcome {
        route_id: None,
        status: "selected".into(),
        skills: chosen,
        top_candidates,
        withheld,
        total_est_tokens: total,
        token_budget: budget,
        embedding: if embedding_available {
            "available"
        } else {
            "unavailable"
        }
        .into(),
        reason: "selected skill is above the confidence threshold".into(),
    }
}

/// Pencarian kata kunci (phantom_search): hanya metadata, skor keyword+trigger.
pub fn search(candidates: &[Candidate], query: &str, limit: usize) -> Vec<ScoredSkill> {
    let tokens = expand_task_tokens(query);
    let negative_tokens = expand_task_tokens_base(query);
    let mut scored: Vec<ScoredSkill> = candidates
        .iter()
        .map(|c| {
            let layers = layer_scores(query, &tokens, &negative_tokens, c);
            let (negative, negative_matched) =
                negative_penalty(query, &negative_tokens, &c.negative_triggers);
            let score = (0.65 * layers.trigger + 0.35 * layers.keyword + negative).clamp(0.0, 1.0);
            let mut reasons = layers.matched.clone();
            for n in negative_matched.iter().take(3) {
                reasons.push(format!("penalized: negative trigger '{n}'"));
            }
            ScoredSkill {
                id: c.id.clone(),
                name: c.name.clone(),
                description: c.description.clone(),
                score,
                confidence: "medium".into(),
                reason: if reasons.is_empty() {
                    "keyword match".into()
                } else {
                    reasons.join("; ")
                },
                est_tokens: c.est_tokens,
                source_repo: c.source_repo.clone(),
                overridden: c.overridden,
                baselined: c.baselined,
                risk_score: c.risk_score,
                severity: c.severity.clone(),
                layers: LayerScores {
                    trigger: layers.trigger,
                    embedding: None,
                    keyword: layers.keyword,
                    negative,
                },
            }
        })
        .filter(|s| s.score > 0.05)
        .collect();
    scored.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.id.cmp(&b.id))
    });
    scored.truncate(limit.clamp(1, 20));
    scored
}

/// Deteksi profil proyek dari file penanda (blueprint §5.3).
pub fn detect_profile(project_path: &Path) -> ProjectProfile {
    let mut p = ProjectProfile {
        kind: "campuran".into(),
        ..Default::default()
    };
    let has = |name: &str| project_path.join(name).exists();
    let mut kinds: Vec<&str> = Vec::new();
    if has("package.json") {
        p.markers.push("package.json".into());
        p.languages.push("javascript".into());
        kinds.push("web");
        if let Ok(text) = std::fs::read_to_string(project_path.join("package.json")) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                for section in ["dependencies", "devDependencies"] {
                    if let Some(deps) = v.get(section).and_then(|d| d.as_object()) {
                        for name in deps.keys() {
                            let n = name.to_lowercase();
                            for fw in [
                                "react",
                                "vue",
                                "angular",
                                "next",
                                "svelte",
                                "express",
                                "tailwindcss",
                                "typescript",
                                "vite",
                            ] {
                                if n.contains(fw) && !p.frameworks.contains(&fw.to_string()) {
                                    p.frameworks.push(fw.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
        if p.frameworks.iter().any(|f| f == "typescript") {
            p.languages.push("typescript".into());
        }
    }
    if has("Cargo.toml") {
        p.markers.push("Cargo.toml".into());
        p.languages.push("rust".into());
        kinds.push("backend");
    }
    if has("pyproject.toml") || has("requirements.txt") {
        p.markers.push("pyproject.toml/requirements.txt".into());
        p.languages.push("python".into());
        kinds.push("backend");
    }
    if has("go.mod") {
        p.markers.push("go.mod".into());
        p.languages.push("go".into());
        kinds.push("backend");
    }
    if has("pubspec.yaml") {
        p.markers.push("pubspec.yaml".into());
        p.languages.push("dart".into());
        p.frameworks.push("flutter".into());
        kinds.push("mobile");
    }
    if has("composer.json") {
        p.markers.push("composer.json".into());
        p.languages.push("php".into());
        kinds.push("web");
    }
    if has("Gemfile") {
        p.markers.push("Gemfile".into());
        p.languages.push("ruby".into());
        kinds.push("backend");
    }
    if has("Dockerfile") {
        p.markers.push("Dockerfile".into());
    }
    if has("index.html") {
        p.markers.push("index.html".into());
        kinds.push("web");
    }
    // Override manual .phantomskill.toml menang atas deteksi.
    if let Ok(text) = std::fs::read_to_string(project_path.join(".phantomskill.toml")) {
        p.markers.push(".phantomskill.toml".into());
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                let val = v.trim().trim_matches('"').to_string();
                match k.trim() {
                    "kind" => p.kind = val,
                    "languages" => {
                        p.languages = val.split(',').map(|s| s.trim().to_string()).collect()
                    }
                    "frameworks" => {
                        p.frameworks = val.split(',').map(|s| s.trim().to_string()).collect()
                    }
                    _ => {}
                }
            }
        }
        return p;
    }
    kinds.sort();
    kinds.dedup();
    p.kind = match kinds.len() {
        0 => "campuran".into(),
        1 => kinds[0].to_string(),
        _ => "campuran".into(),
    };
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cand(id: &str, name: &str, desc: &str, tokens: usize) -> Candidate {
        Candidate {
            id: id.into(),
            name: name.into(),
            description: desc.into(),
            tags: derive_tags(name, desc, &[]),
            triggers: derive_triggers(name, desc, &[]),
            negative_triggers: Vec::new(),
            capabilities: Vec::new(),
            est_tokens: tokens,
            metadata_incomplete: false,
            source_repo: "test/repo".into(),
            overridden: false,
            baselined: false,
            risk_score: Some(0),
            severity: Some("LOW".into()),
            embedding: None,
        }
    }
    fn req<'a>(task: &'a str) -> RouteRequest<'a> {
        RouteRequest {
            task,
            context_hint: None,
            profile: None,
            max_skills: 3,
            token_budget: 6000,
            task_embedding: None,
            learning: &[],
            now_epoch: 0,
            half_life_days: 90,
        }
    }
    #[test]
    fn indonesia_task_matches_english_skill() {
        let cands = vec![
            cand(
                "r/frontend-design",
                "frontend-design",
                "Guidance for distinctive frontend visual design, typography and landing page UI",
                2000,
            ),
            cand(
                "r/pdf",
                "pdf",
                "Create and edit PDF documents, merge and split files",
                1500,
            ),
        ];
        let out = route(&cands, &RoutingConfig::default(),
            &req("Bikin tampilan halaman utama aplikasi kasir yang khas, tipografinya kuat, jangan generik"));
        assert_eq!(
            out.skills.first().map(|s| s.id.as_str()),
            Some("r/frontend-design")
        );
        assert_eq!(out.embedding, "unavailable");
    }
    #[test]
    fn indonesia_affixes_reach_bridge_dictionary() {
        // pemeriksaannya -> periksa/pemeriksaan; mengklaim -> klaim.
        let toks = expand_task_tokens("tunjukkan buktinya sebelum mengklaim pemeriksaannya");
        assert!(toks.contains("evidence"));
        assert!(toks.contains("claim"));
        assert!(toks.contains("verification"));
        let text = embedding_task_text("gabungkan dokumen pindaian", None, None);
        assert!(text.contains("merge"), "{text}");
        assert!(text.contains("scanned"), "{text}");
    }
    #[test]
    fn no_match_not_forced() {
        let cands = vec![cand("r/pdf", "pdf", "PDF documents", 1000)];
        let out = route(
            &cands,
            &RoutingConfig::default(),
            &req("resep rendang sapi yang empuk"),
        );
        assert_eq!(out.status, "no_match");
        assert!(out.skills.is_empty());
    }
    #[test]
    fn budget_withholds_companion() {
        let cands = vec![
            cand(
                "r/frontend-design",
                "frontend-design",
                "frontend design landing page ui typography",
                5000,
            ),
            cand(
                "r/theme-factory",
                "theme-factory",
                "theme factory frontend design color palette landing",
                5000,
            ),
        ];
        let out = route(
            &cands,
            &RoutingConfig::default(),
            &req("frontend design landing page theme"),
        );
        assert!(out.total_est_tokens <= 6000);
    }
    #[test]
    fn learning_bounded() {
        let events: Vec<(String, String, i64)> = (0..50)
            .map(|_| ("manual_load".into(), "r/pdf".into(), 0))
            .collect();
        assert!(learning_adjustment(&events, "r/pdf", 0, 90) <= 0.05);
    }
    #[test]
    fn profile_detects_react() {
        let dir = std::env::temp_dir().join(format!("phantom-profile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("package.json"),
            r#"{"dependencies":{"react":"1","typescript":"1"}}"#,
        )
        .unwrap();
        let p = detect_profile(&dir);
        assert_eq!(p.kind, "web");
        assert!(p.frameworks.contains(&"react".to_string()));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn negative_penalty_phrase_id_en_cap() {
        // Frasa multi-kata persis.
        let toks = expand_task_tokens_base("buat invoice billing untuk pelanggan");
        let (pen, matched) = negative_penalty(
            "buat invoice billing untuk pelanggan",
            &toks,
            &["invoice billing".into()],
        );
        assert_eq!(matched, vec!["invoice billing"]);
        assert!((pen + 0.12).abs() < 1e-9);
        // ID->EN: "tabel" memperluas ke spreadsheet; "faktur" ke invoice+billing.
        let toks = expand_task_tokens_base("olah tabel faktur");
        let (pen, matched) = negative_penalty(
            "olah tabel faktur",
            &toks,
            &[
                "spreadsheet".into(),
                "invoice billing".into(),
                "video".into(),
            ],
        );
        assert_eq!(matched.len(), 2);
        assert!((pen + 0.24).abs() < 1e-9);
        // Cap -0,30 walau 5 kecocokan unik; duplikat tidak dihitung ulang.
        let toks = expand_task_tokens_base("excel csv invoice billing video");
        let (pen, matched) = negative_penalty(
            "excel csv invoice billing video",
            &toks,
            &[
                "excel".into(),
                "Excel".into(),
                "csv".into(),
                "invoice".into(),
                "billing".into(),
                "video".into(),
            ],
        );
        assert_eq!(matched.len(), 5);
        assert!((pen + 0.30).abs() < 1e-9);
        // Sebagian frasa saja tidak cocok.
        let toks = expand_task_tokens_base("invoice saja");
        let (pen, matched) = negative_penalty("invoice saja", &toks, &["invoice billing".into()]);
        assert!(matched.is_empty() && pen == 0.0);
    }
    #[test]
    fn negative_penalty_route_not_veto_and_search() {
        let mut pdf = cand(
            "r/pdf",
            "pdf",
            "Create and edit PDF documents, merge and split pdf files",
            1000,
        );
        pdf.negative_triggers = vec!["spreadsheet".into(), "excel".into()];
        let sheet = cand(
            "r/spreadsheet",
            "spreadsheet",
            "Spreadsheet excel csv tables and formulas",
            1000,
        );
        let cands = vec![pdf, sheet];
        // Tugas spreadsheet: pdf kena penalti, spreadsheet menang.
        let out = route(
            &cands,
            &RoutingConfig::default(),
            &req("olah spreadsheet excel csv"),
        );
        assert_eq!(
            out.skills.first().map(|s| s.id.as_str()),
            Some("r/spreadsheet")
        );
        // Bukan veto: trigger pdf sangat kuat + menyebut excel tetap terpilih
        // (penalti -0,12 tidak menjatuhkan skor kuat di bawah ambang).
        let out = route(
            &cands,
            &RoutingConfig::default(),
            &req("merge split pdf documents files, lampirannya excel"),
        );
        let top = out.skills.first().expect("pdf tetap terpilih");
        assert_eq!(top.id, "r/pdf");
        assert!(
            top.layers.negative < 0.0,
            "layers.negative={}",
            top.layers.negative
        );
        assert!(top.reason.contains("negative trigger"), "{}", top.reason);
        // Search menerapkan penalti yang sama.
        let hits = search(&cands, "pdf spreadsheet excel", 5);
        let pdf_hit = hits.iter().find(|s| s.id == "r/pdf").unwrap();
        assert!((pdf_hit.layers.negative + 0.24).abs() < 1e-9);
        assert!(pdf_hit.reason.contains("negative trigger 'excel'"));
    }
    #[test]
    fn en_synonym_and_trigger_tag_expansion() {
        let toks = expand_task_tokens("make a deck and check the excel file");
        assert!(toks.contains("slides") && toks.contains("presentation"));
        assert!(toks.contains("spreadsheet"));
        // Jembatan ID lalu sinonim: tabel -> spreadsheet -> excel.
        let toks = expand_task_tokens("olah tabel faktur");
        assert!(toks.contains("excel") && toks.contains("billing"));
        // Tag skill bertemu kata sinonim di tugas (trigger-tag expansion).
        let mut sheet = cand("r/sheet", "data-tools", "tables and formulas", 1000);
        sheet.tags = vec!["spreadsheet".into()];
        sheet.triggers = vec!["data tools".into()];
        let out = route(
            &[sheet],
            &RoutingConfig::default(),
            &req("clean up this excel workbook"),
        );
        assert_eq!(out.top_candidates.len(), 1);
        assert!(out.top_candidates[0].layers.trigger >= 0.6);
        assert!(out.top_candidates[0].reason.contains("spreadsheet"));
    }
    #[test]
    fn top_candidates_always_returned_and_weak_embedding_only_is_no_match() {
        // Embedding saja (tanpa hit keyword/trigger) skor ~0,45:
        // dulu suggestions, sekarang no_match; top_candidates tetap ada.
        let mut c = cand("r/pdf", "pdf", "PDF documents merge split", 1000);
        c.embedding = Some(vec![1.0, 0.0]);
        let mut r = req("resep rendang sapi empuk");
        let task_vec = [0.30f32, 0.954];
        r.task_embedding = Some(&task_vec);
        let out = route(&[c.clone()], &RoutingConfig::default(), &r);
        assert!(
            out.top_candidates[0].score >= 0.35 && out.top_candidates[0].score < 0.55,
            "score={}",
            out.top_candidates[0].score
        );
        assert_eq!(out.status, "no_match");
        assert!(out.skills.is_empty());
        assert_eq!(out.top_candidates.len(), 1);
        assert!(!out.top_candidates[0].reason.is_empty());
        // Dengan hit keyword pada rentang yang sama: tetap suggestions.
        let mut r2 = req("pdf rendang sapi");
        r2.task_embedding = Some(&task_vec);
        let out2 = route(&[c], &RoutingConfig::default(), &r2);
        assert_ne!(
            out2.status, "no_match",
            "hit keyword harus tetap disarankan"
        );
        assert!(!out2.skills.is_empty());
        assert_eq!(out2.top_candidates.len(), 1);
    }
    #[test]
    fn learning_weights_attribution_and_half_life() {
        let ev = |kind: &str, ts: i64| vec![(kind.to_string(), "r/pdf".to_string(), ts)];
        assert!(
            (learning_adjustment(&ev("selected_accepted", 0), "r/pdf", 0, 90) - 0.03).abs() < 1e-9
        );
        assert!(
            (learning_adjustment(&ev("suggestion_chosen", 0), "r/pdf", 0, 90) - 0.03).abs() < 1e-9
        );
        assert!((learning_adjustment(&ev("manual_load", 0), "r/pdf", 0, 90) - 0.01).abs() < 1e-9);
        // Half-life 90 hari: bobot separuh.
        let adj = learning_adjustment(&ev("selected_accepted", 0), "r/pdf", 90 * 86400, 90);
        assert!((adj - 0.015).abs() < 1e-9, "{adj}");
        // Clamp +-0,05 tetap.
        let many: Vec<(String, String, i64)> = (0..50)
            .map(|_| ("selected_accepted".into(), "r/pdf".into(), 0))
            .collect();
        assert!((learning_adjustment(&many, "r/pdf", 0, 90) - 0.05).abs() < 1e-9);
        let neg: Vec<(String, String, i64)> = (0..50)
            .map(|_| ("suggestion_rejected".into(), "r/pdf".into(), 0))
            .collect();
        assert!((learning_adjustment(&neg, "r/pdf", 0, 90) + 0.05).abs() < 1e-9);
    }
}
