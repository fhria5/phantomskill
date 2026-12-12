# PhantomSkill — Technical Architecture & Implementation Blueprint

Status: blueprint teknis, **direvisi 12 Desember 2026 sesudah Fase 0** (verdict CONDITIONAL GO, `FASE0-REPORT.md`); revisi gerbang keamanan §3.1, §7, §8.3, §10, §11, §13–14 adalah syarat sebelum Fase 1 dan sudah diterapkan di dokumen ini. Tanggal awal: 12 Desember 2026.
Sumber kebenaran produk: `PHANTOMSKILL-SPEC-v1.0.md` (spec final), `DESIGN.md` (cara kerja + pengukuran), `PRD.md` (kebutuhan FR/NFR). Dokumen ini tidak mengubah keputusan produk; ia mengunci cara membangunnya. Bila ada konflik, spec menang dan blueprint direvisi.

Keputusan terkunci yang tidak dilanggar blueprint ini: open source Apache 2.0, tidak dijual; skill murni dari GitHub, produk tidak membundel skill siapa pun (starter = daftar alamat repo kurasi); NVIDIA SkillSpector wajib mode `--no-llm`, gagal = karantina fail-closed, override manual tercatat audit; Rust single binary, MCP STDIO prioritas MVP (HTTP menyusul); routing 3 lapis (triggers, embedding lokal, keyword), maks 3 skill, token budget adaptif default ±6.000; SQLite + file system, TOML; offline setelah sync; tanpa telemetry, akun, Docker; Windows/Linux/macOS; nilai utama hemat token + konteks bersih.

Konvensi dokumen: **Keputusan** = pilihan yang diambil blueprint ini. **Alternatif** = pilihan lain yang ditolak beserta alasannya. Angka berlabel *(target)* adalah ambang yang ditetapkan sebelum pengujian, bukan hasil ukur. Angka berlabel *(belum terverifikasi)* wajib dibuktikan di Fase 0 sebelum dipakai di klaim publik.

---

## 1. Keputusan arsitektur terbesar: SkillSpector Python vs single binary Rust

### 1.1 Fakta terverifikasi (12 Desember 2026)

- NVIDIA SkillSpector berlisensi **Apache-2.0**, ditulis **Python 3.12+**, repo `github.com/NVIDIA/SkillSpector`. Instalasi resmi lewat `uv tool install git+https://github.com/NVIDIA/skillspector.git` atau pip dari git; ada juga wheel di GitHub Releases (mis. v2.11.2) dan Dockerfile berbasis `python:3.12-slim-bookworm`. Tidak diterbitkan ke PyPI menurut dokumentasi pihak ketiga *(belum terverifikasi langsung ke PyPI)*.
- Perintah pindai: `skillspector scan <path> --no-llm --format json --output report.json`. Input: direktori, satu file `SKILL.md`, zip, URL Git. Output: terminal/JSON/Markdown/SARIF. Exit code 0/1/2 dipakai sebagai kontrak gate CI.
- Skor risiko 0–100, pita: **LOW 0–20 (SAFE), MEDIUM 21–50 (CAUTION), HIGH 51–80 (DO NOT INSTALL), CRITICAL 81–100 (DO NOT INSTALL)**. Skor aditif berbobot per temuan, pengali 1,3× bila ada script executable.
- Cakupan pola dilaporkan 64–71 pola di 16–17 kategori (angka bergerak antar versi; jangan kutip angka pasti di README tanpa menyebut versi SkillSpector yang dipin).
- **Penting: `--no-llm` bukan isolasi jaringan.** Aturan supply-chain (SC4) tetap mengirim *nama dependensi* ke OSV.dev untuk lookup CVE. Jadi pindai statis bawaan masih punya satu akses jaringan. Blueprint menangani ini di §10.4: lookup OSV dimatikan/dibatasi secara eksplisit atau dinyatakan jujur di dokumentasi dan laporan.
- SkillSpector tidak mengeksekusi skill; analisis statis (regex + AST Python + YARA) plus LLM opsional. Ia defense-in-depth, bukan sandbox.

### 1.2 Empat opsi

| Opsi | Cara kerja | Ukuran unduhan pengguna | Klaim "tanpa runtime tambahan" | Maintenance | Risiko utama |
|---|---|---|---|---|---|
| (a) Sidecar ter-bundle di dalam binary | Interpreter Python + dependensi SkillSpector dibekukan (PyInstaller/uv-managed) per OS/arch, ditanam/di-extract dari binary Rust | Binary membengkak besar *(estimasi 60–150 MB per platform, belum terverifikasi)* | Jujur secara pengalaman (satu file), tidak jujur secara harfiah (isinya dua runtime) | Matriks build 4 target × Python; false positive antivirus Windows; notarization macOS untuk binary hasil extract | Ukuran, AV, signing |
| (b) Unduh komponen pemindai saat first-run/setup | Binary Rust kecil; saat `init`/`sync` pertama, unduh bundle pemindai terpin (dibangun CI proyek dari versi SkillSpector terpin) dari GitHub Release proyek, verifikasi SHA-256, simpan di direktori data | Binary kecil *(target < 30 MB)* + unduhan sekali bundle pemindai | Jujur bila dirumuskan ulang (lihat 1.3) | CI membangun bundle per platform sekali per rilis; versi pemindai terpisah dari binary | Butuh internet saat setup (sudah dibutuhkan untuk sync pertama) |
| (c) Porting aturan SkillSpector ke Rust | Tulis ulang 64+ pola + AST + YARA di Rust | Paling kecil, benar-benar satu binary | Paling jujur | Terbesar: mengejar upstream selamanya, paritas cakupan tidak pernah terbukti | Melanggar semangat "SkillSpector wajib"; klaim keamanan melemah |
| (d) Pakai SkillSpector bila terpasang + fallback | Deteksi `skillspector` di PATH; bila tidak ada, fail-closed (tidak ada skill lolos) | Kecil | Jujur tapi produk rusak untuk mayoritas pengguna | Kecil | Pengalaman install hancur; melanggar janji install lewat link ke agen |

### 1.3 Keputusan

**Keputusan: opsi (b) untuk MVP, dengan jalur (a) sebagai varian offline sesudah MVP.**

Mekanismenya:

1. Binary PhantomSkill adalah satu executable Rust. Ia tidak menanam Python.
2. Bundle pemindai adalah artefak rilis terpisah per platform (mis. `phantomskill-scanner-<versi>-<target>.tar.zst`), dibangun CI proyek dari **versi SkillSpector yang dipin persis** (tag + commit dicatat di manifest rilis), berisi interpreter Python terisolasi + SkillSpector + dependensinya. **Pin dependensi bundle wajib dari lockfile upstream (`uv.lock` pada commit terpin), bukan resolve pip terbaru** — spike Fase 0 memakai resolve terbaru sehingga reproduksibilitas bundle belum terbukti; CI rilis gagal bila lockfile tidak dipakai atau hash lockfile berubah tanpa pin baru. Manifest rilis mencatat: versi + commit SkillSpector, hash `uv.lock`, versi Python, dan SHA-256 bundle per target. Cara membekukan diputuskan Fase 0: **PyInstaller onedir** (terbukti Linux x64, 80,2 MiB tar.gz; onefile ditolak karena mengekstrak ±173 MiB tiap run). Target lain wajib dibangun CI per target (PyInstaller tidak cross-compile) dan belum terverifikasi sampai CI itu ada.
3. Saat `phantomskill init` (atau sync pertama), binary mengunduh bundle yang cocok dari GitHub Release proyek, **memverifikasi SHA-256 terhadap manifest yang ditandatangani/dipublikasikan bersama rilis**, lalu mengekstrak ke `<data_dir>/scanner/<versi>/`. Tanpa checksum cocok = berhenti, fail-closed.
4. Pindai dijalankan sebagai subproses: `<data_dir>/scanner/<versi>/skillspector scan <staging_dir> --no-llm --format json --output <report.json>` dengan timeout, environment dibersihkan (tanpa kunci API pengguna diteruskan), dan jaringan dibatasi sesuai §10.4.
5. Versi bundle dicatat di SQLite pada setiap laporan pindai. Naik versi pemindai = skill yang sudah lolos **tidak** otomatis gugur, tetapi `doctor` menandai laporan dari versi lama dan menawarkan pindai ulang; kebijakan ini ditulis di dokumentasi.
6. Varian offline (sesudah MVP): arsip rilis "full" yang berisi binary + bundle pemindai, untuk mesin tanpa internet saat setup. Ini opsi (a) dalam bentuk paket, bukan ditanam ke binary.

Dampak:

- **Ukuran:** terukur Fase 0: bundle 80,2 MiB + model Q 23,69 MB + binary ±5 MB *(estimasi)* = **total unduhan pertama ±113 MB** (binary Fase 1 kemudian terukur 18 MB rilis / 14 MB stripped, jadi total realistis ±118–122 MB sebelum kompresi artefak). **Pemadatan selesai 12 Des 2026 (docs/PADAT-UNDUHAN-REPORT.md): paket `.tar.xz` terpin + verifikasi SHA-256 terpasang, bundle pemindai dirampingkan tanpa jalur LLM (181,0 → 97,5 MB mentah, terbukti scan identik + E2E starter 27/8), binary strip+LTO; total unduhan pertama final 74,6 MB.** Penerimaan pemilik atas angka ini **diberikan 12 Des 2026 16:29 WITA** ("Terima 74,6 MB, gas Fase 3"); klaim publik tetap menyebut angka apa adanya, tanpa kata "ringan" berlebihan.
- **Lisensi:** Apache-2.0 SkillSpector mengizinkan penyebaran ulang bundle; wajib menyertakan teks lisensi + NOTICE upstream di dalam bundle dan di repo. Dependensi Python di dalam bundle punya lisensinya sendiri; CI menghasilkan daftar lisensi bundle (SBOM sederhana) tiap rilis.
- **Maintenance:** satu pipeline CI tambahan (build bundle 4 target). Naik versi SkillSpector = pin baru + uji regresi gerbang (§12), tanpa mengubah binary Rust kecuali format JSON berubah.
- **Kejujuran klaim:** kalimat "tanpa runtime tambahan" **tidak dipakai apa adanya**. Rumusan jujur pengganti: *"Satu binary. Komponen pemindai keamanan dan model embedding diunduh sekali saat setup pertama (butuh internet, sama seperti sinkronisasi skill pertama), sesudah itu semua jalan offline. Tidak perlu memasang Python, Node, atau Docker sendiri."* Itu benar dan tetap menjual kesederhanaan yang sama.

Alternatif yang ditolak: (c) porting ditolak karena membatalkan pembeda produk dan mustahil membuktikan paritas; (d) ditolak karena fail-closed tanpa pemindai berarti produk tidak berfungsi bagi pengguna awam; (a) ditanam ditolak untuk MVP karena ukuran + AV + signing, tetapi diterima sebagai varian paket offline nanti.

---

## 2. Embedding lokal: model, unduhan, klaim offline

Fakta: crate `fastembed` (fastembed-rs, Apache-2.0) menjalankan model ONNX lokal via `ort` (ONNX Runtime) + `tokenizers`. Model diunduh dari Hugging Face Hub saat pertama dipakai dan di-cache; sesudah itu offline. `AllMiniLML6V2` menghasilkan vektor 384 dimensi; ada varian terkuantisasi `AllMiniLML6V2Q`. Laporan ukuran unduhan model ini tidak konsisten antar sumber (±22 MB terkuantisasi sampai ±86 MB penuh) *(belum terverifikasi; ukur di Fase 0)*.

**Keputusan:**

- Model default MVP: **`AllMiniLML6V2Q`** (terkuantisasi, 384 dim) bila kualitas routing di Fase 0 tidak turun melewati ambang; bila turun, naik ke `AllMiniLML6V2` penuh. Keputusan final dari data Fase 0, bukan selera.
- Model **tidak ditanam di binary**. Diunduh saat `init` bersama bundle pemindai, dari sumber terpin dengan verifikasi SHA-256, disimpan di `<data_dir>/models/`. Cache dir fastembed diarahkan eksplisit ke sana (default fastembed adalah `.fastembed_cache` di CWD — itu mengotori folder proyek pengguna, dilarang).
- **Klaim offline berlaku sesudah setup pertama selesai** (bundle pemindai + model + sync skill pertama). Rumusan publik mengikuti §1.3.
- Fallback berlapis, tidak pernah crash: model belum ada / unduhan gagal / embedding dimatikan di config → routing jalan dengan lapis trigger + keyword saja, respons MCP/CLI menandai `embedding: unavailable` dan alasan pilihan tidak mengklaim kemiripan makna. Indeks yang sudah punya vektor tetap dipakai; skill baru tanpa vektor diberi skor embedding netral-rendah, bukan nol mutlak, sampai `phantomskill index --embed` dijalankan.
- Vektor disimpan sebagai BLOB f32 little-endian di SQLite (384 × 4 = 1.536 byte/skill; 1.000 skill ≈ 1,5 MB). Cosine similarity dihitung di Rust di memori; tanpa ekstensi vektor SQLite. Pada skala ribuan skill ini trivial; jangan tambah dependensi ANN sebelum ada bukti kebutuhan.
- Teks yang di-embed: `name + description + tags` (bukan isi penuh skill). Batas panjang input model dihormati dengan pemotongan di batas kata.
- Alternatif yang ditolak: menanam model di binary (ukuran, dan model tidak bisa diperbarui terpisah); embedding via API (melanggar offline/privasi); model multilingual besar di MVP (ukuran; bahasa tugas pengguna global dicatat sebagai risiko §13 dan kandidat sesudah MVP).

---

## 3. Kontrak MCP

### 3.1 Prinsip

- Transport MVP: **STDIO** (newline-delimited JSON-RPC), server tidak menulis apa pun ke stdout selain protokol; log ke stderr/file.
- Deskripsi tool harus kecil: biaya konteks tetap router adalah deskripsi 4 tool ini. **Anggaran token MCP didefinisikan eksplisit (revisi Fase 0):** (a) teks deskripsi 4 tool saja < 400 token *(target)* — terukur Fase 0 ±86 token; (b) definisi penuh `tools/list` termasuk skema input < 600 token *(target)* — terukur Fase 0 ±493 token, skema adalah ±80% biayanya. Keduanya diukur di Fase 2 dengan tokenizer yang disebut namanya; klaim hemat token memakai angka (b), bukan (a) saja.
- **Aturan skema MCP portabel (revisi Fase 0):** hindari `"type":["integer","null"]` hasil `Option<T>` schemars (memicu warning MCP Inspector) — field opsional dinyatakan dengan tidak masuk `required`, bukan type-array null; strip kunci verbose (`$schema`, `title` berulang, `additionalProperties` yang tidak perlu); jangan pakai `outputSchema` di MVP; nama field snake_case stabil; skema harus lolos MCP Inspector `--strict` 0 error/0 warning sebelum rilis.
- Semua respons tool adalah JSON terstruktur (structured content) + ringkasan teks pendek untuk klien yang hanya menampilkan teks.
- Router tidak pernah mengembalikan skill karantina, skill belum terpindai, atau isi file di luar skill terpilih.

### 3.2 Tool yang diekspos (MVP: 4 tool)

| Tool | Fungsi | Kapan agen memanggil |
|---|---|---|
| `phantom_route` | Beri tugas, terima pilihan/usul skill (metadata + alasan, tanpa isi penuh) | Awal tugas |
| `phantom_load` | Muat isi penuh 1–3 skill terpilih dalam token budget | Setelah route, saat mulai bekerja |
| `phantom_search` | Cari skill berdasarkan kata kunci/nama (untuk permintaan eksplisit pengguna) | Pengguna menyebut nama/topik skill |
| `phantom_status` | Kesehatan router: jumlah skill lolos/karantina, sync terakhir, versi pemindai/model | Diagnostik, awal sesi bila perlu |

Sengaja tidak ada tool `sync`, `override`, atau `config` di MCP MVP: tindakan yang mengubah state dan keamanan hanya lewat CLI oleh manusia. Agen tidak boleh meng-override karantina.

### 3.3 Skema `phantom_route`

Input:

```json
{
  "task": "buatkan landing page untuk produk kopi",
  "project_path": "/home/user/proyek-web",
  "context_hint": "frontend, React",
  "max_skills": 3,
  "token_budget": 6000
}
```

`task` wajib (maks 4.000 karakter, dipotong dengan tanda). `project_path` opsional; bila ada, profil proyek dibaca/dibuat ringan. `max_skills` dan `token_budget` opsional, dibatasi plafon config pengguna (agen tidak bisa menaikkan melewati batas pengguna).

Output (kasus yakin):

```json
{
  "status": "selected",
  "skills": [
    {
      "id": "anthropics-skills/frontend-design",
      "name": "frontend-design",
      "description": "Guidance for distinctive visual design...",
      "reason": "tugas menyebut landing page; profil proyek frontend web",
      "score": 0.87,
      "confidence": "high",
      "est_tokens": 2340,
      "source_repo": "anthropics/skills",
      "security": { "risk_score": 0, "severity": "LOW", "overridden": false }
    }
  ],
  "total_est_tokens": 2340,
  "token_budget": 6000,
  "embedding": "available",
  "next": "Panggil phantom_load dengan id skill untuk memuat isinya."
}
```

Output (kasus ragu): `status: "suggestions"`, 2–3 kandidat dengan `reason` masing-masing, tanpa anjuran memuat semuanya; agen/pengguna memilih, lalu `phantom_load` hanya untuk yang dipilih.
Output (tidak ada yang cocok): `status: "no_match"`, `skills: []`, `reason` jujur (mis. "tidak ada skill lolos pindai yang cukup relevan; kerjakan tanpa skill atau cari dengan phantom_search"). **Tidak ada skill yang dipaksakan.**
Output (belum setup): `status: "not_initialized"`, petunjuk menjalankan `phantomskill init` di terminal. Router tidak mengunduh apa pun diam-diam dari panggilan MCP.

### 3.4 Skema `phantom_load`

Input: `{ "skill_ids": ["..."], "token_budget": 6000 }` (1–3 id; id di luar indeks lolos = error per id, bukan kegagalan total).

Output per skill: `id`, `name`, `content` (isi `SKILL.md` tanpa frontmatter, apa adanya), `est_tokens`, `supporting_files` (daftar path relatif file pendukung di cache lokal, lihat §4.3), `source` (repo, commit, lisensi). Total token dihitung sebelum respons; bila melewati budget, skill berprioritas terendah ditahan dan ditandai `withheld: "token_budget"` dengan tawaran eksplisit, bukan dipotong diam-diam di tengah isi. Pemotongan isi skill hanya bila satu skill saja melewati budget dan pengguna mengizinkan di config (`allow_truncate = false` default); bila dipotong, tanda pemotongan eksplisit di akhir konten.

Batas ukuran respons: plafon keras respons `phantom_load` = token budget pengguna (default 6.000) dan plafon byte absolut 256 KB *(target)*, mana yang lebih kecil. `phantom_route`/`search` dibatasi 32 KB *(target)*.

### 3.5 `phantom_search` dan `phantom_status`

`phantom_search` input `{ "query": "aksesibilitas", "limit": 5 }`, output daftar metadata seperti route (tanpa isi), hanya skill lolos pindai, ditandai `match: "keyword"`. Skill karantina tidak muncul; jumlahnya boleh disebut agregat di status, bukan namanya, supaya agen tidak tergoda memintanya.
`phantom_status` output: versi PhantomSkill, versi pemindai + model, jumlah skill lolos/karantina/belum terpindai, sync terakhir per repo, embedding tersedia atau tidak, token budget aktif.

### 3.6 Progressive loading

Dua tahap persis seperti desain: route = metadata + alasan (murah), load = isi penuh (mahal, hanya yang dipilih). Agen yang ternyata tidak butuh skill tidak membayar token isi. Deskripsi tool mengajarkan urutan ini ke agen dalam kalimat sesingkat mungkin.

---

## 4. Format skill dan parsing

### 4.1 Struktur yang didukung

- Repo satu skill: `SKILL.md` di akar repo.
- Repo banyak skill: `skills/<nama-skill>/SKILL.md` (satu level). Deteksi rekursif terbatas: cari `SKILL.md` sampai kedalaman 3 dari akar repo, abaikan `node_modules`, `.git`, folder tersembunyi. Folder berisi `SKILL.md` = satu skill; subfolder di dalamnya adalah file pendukung, bukan skill bersarang.
- Skill lokal pengguna: folder yang ditunjuk CLI, aturan sama, tetap dipindai.

### 4.2 Frontmatter tidak seragam

Parser toleran, tidak pernah menolak skill hanya karena metadata jelek:

- Frontmatter YAML di antara `---` di awal file. Field yang dibaca: `name`, `description`, `allowed-tools`/`allowed_tools`, `license`, `version`, `tags`/`keywords`/`triggers` bila ada. Field tak dikenal disimpan mentah di indeks (JSON), tidak dibuang.
- YAML rusak/tidak ada: skill tetap diindeks dari nama folder, judul H1 pertama, dan paragraf pertama sebagai deskripsi turunan; ditandai `metadata_incomplete: true` dan menerima penalti skor kecil (§5). Alasan: pengukuran DESIGN.md menunjukkan repo contoh rapi, tetapi repo GitHub lain tidak seragam; menolak skill tanpa deskripsi akan mengosongkan perpustakaan pengguna.
- `name` bentrok antar repo: id skill selalu `<repo-slug>/<nama-skill>`; nama tampilan boleh sama, id tidak.
- Encoding: UTF-8 wajib; file bukan UTF-8 ditandai dan tidak dimuat isinya (fail-closed untuk konten, tetap tercatat di daftar dengan alasan).
- Ukuran: `SKILL.md` di atas plafon (default 512 KB *(target)*) tidak dimuat penuh; ditandai oversized dan hanya metadata yang diindeks. Ini juga mitigasi zip bomb di lapis file (§10).

### 4.3 File pendukung (scripts/references/assets)

- Yang masuk konteks agen hanya isi `SKILL.md`. File pendukung **tidak** dimuat otomatis; `phantom_load` mengembalikan daftar path absolutnya di cache lokal, dan agen membaca sendiri bila skill menginstruksikannya. Alasan: hemat token dan batas keamanan yang jelas.
- Script di dalam skill tidak pernah dieksekusi PhantomSkill. Eksekusi adalah keputusan agen/pengguna di luar router. Keberadaan script menaikkan perhatian pindai (pengali skor SkillSpector) dan ditandai di metadata (`has_scripts: true`).
- Symlink di dalam folder skill: tidak diikuti saat pengindeksan dan pemuatan; symlink yang menunjuk keluar folder skill membuat skill ditahan untuk ditinjau (karantina kategori path, §10).

---

## 5. Algoritma routing

### 5.1 Tiga lapis dan skor gabungan

Setiap skill lolos pindai menerima tiga skor ternormalisasi 0–1:

1. **Trigger** — kecocokan kata/frasa pemicu (dari `triggers` eksplisit, kata kunci deskripsi, nama skill) terhadap teks tugas + hint konteks. Frasa persis berbobot lebih tinggi dari kata tunggal; kecocokan di nama skill tertinggi.
2. **Embedding** — cosine similarity vektor tugas (tugas + ringkasan profil proyek) vs vektor skill. Cosine mentah dipetakan ke 0–1 dengan kalibrasi dari data Fase 0 (cosine model kecil jarang mendekati 1; jangan pakai mentah sebagai probabilitas).
3. **Keyword** — tumpang tindih token nama/deskripsi/tag (TF sederhana, tanpa stemming berat di MVP; tokenisasi unicode + lowercase + stopword Inggris/Indonesia minimal).

Skor akhir awal *(bobot awal, wajib dikalibrasi di Fase 0/3 dan ditulis di dokumentasi internal)*:

```
score = 0.45*trigger + 0.40*embedding + 0.15*keyword
      + bonus_profil_proyek (maks +0.10)
      + penyesuaian_riwayat (maks ±0.05)
      - penalti_metadata_tidak_lengkap (0.05)
```

Bila embedding tidak tersedia, bobotnya didistribusikan ulang ke trigger/keyword (0.65/0.35) dan status ditandai; bukan diisi nol yang menghukum semua skill merata tetapi merusak threshold.

### 5.2 Threshold, keyakinan, tie-breaking

- `selected`: skor teratas ≥ ambang yakin (awal 0.55 *(target kalibrasi)*) **dan** selisih dari peringkat dua ≥ margin (awal 0.08), atau teratas ≥ 0.75 tanpa syarat margin. Skill tambahan (ke-2, ke-3) hanya ikut bila skornya ≥ ambang ikut (awal 0.50, **dikalibrasi Fase 3 menjadi 0.60**: 8 pendamping skor 0,50–0,60 di korpus 239 skill semuanya bukan skill benar dan membuang 10.824 token; pendamping benar terendah 0,751; sesudah kalibrasi top-1/top-3 tidak berubah, rata-rata token termuat turun 9,4%), tidak konflik (§5.4), dan total token muat budget.
- `suggestions`: ada kandidat ≥ ambang usul (awal 0.35) tetapi syarat yakin tidak terpenuhi → usul 2–3 teratas beralasan.
- `no_match`: semua di bawah ambang usul.
- Tie-breaking deterministik, berurutan: skor akhir → skor trigger → estimasi token lebih kecil → id skill leksikografis. Deterministik wajib supaya pengujian dan laporan bug bisa direproduksi.
- Alasan pilihan dibangun dari komponen yang benar-benar menyumbang (pemicu yang kena, tag profil yang cocok), bukan teks generik. Bila embedding penyumbang terbesar tanpa pemicu kata, alasan menyebut kemiripan makna dengan deskripsi skill.

### 5.3 Profil proyek

- Deteksi dari file penanda di akar `project_path`: `package.json` (framework dari dependensi kunci), `Cargo.toml`, `pubspec.yaml`, `pyproject.toml`/`requirements.txt`, `go.mod`, `composer.json`, `Gemfile`, `*.csproj`, `Dockerfile`, folder `docs/` dominan, dsb. Hasil: `{jenis: web|mobile|backend|data|dokumen|campuran, bahasa: [...], framework: [...], penanda: [...]}`.
- Profil disimpan di SQLite per path proyek (hash path sebagai kunci, path asli disimpan lokal), bisa dilihat/diedit/dihapus lewat CLI (`profile show/edit/clear`). File override manual opsional: `.phantomskill.toml` di akar proyek, dibaca bila ada, menang atas deteksi.
- Yang disimpan hanya ringkasan jenis proyek. Isi file proyek tidak dibaca selain nama file penanda dan, untuk `package.json`, nama dependensi tingkat atas. Tidak ada yang dikirim keluar.
- Profil kedaluwarsa bila file penanda berubah (mtime/hash daftar penanda); deteksi ulang ringan saat route berikutnya.

### 5.4 Konflik antar skill

MVP tidak mencoba memahami pertentangan semantik. Aturan mekanis: skill dengan tag kategori sama persis (mis. dua skill `design-system`) dan skor berdekatan (< margin) tidak dimuat bersama; yang tertinggi dipilih, yang lain disebut di `withheld` beserta alasan. Skill kategori berbeda boleh bersama dalam budget. Aturan ini jujur sebagai heuristik, bukan klaim paham isi.

### 5.5 Local learning

- Dicatat lokal: peristiwa `selected_accepted`, `suggestion_chosen`, `suggestion_rejected`, `manual_load`, `loaded_not_used` (bila agen melapor lewat load berikutnya — opsional), dikaitkan dengan hash tugas ternormalisasi + jenis proyek + id skill. Teks tugas mentah **tidak** disimpan default; yang disimpan hash + kata kunci tugas teratas agar bisa diaudit pengguna.
- Pengaruh: penyesuaian skor per (jenis proyek, skill) dibatasi ±0.05, meluruh seiring waktu (half-life 90 hari *(target)*). Satu pilihan aneh tidak bisa mendominasi.
- Kendali pengguna: `phantomskill learning show|clear|off`. Mati = tidak mencatat dan tidak memakai riwayat. Data tidak pernah keluar mesin.

### 5.6 Hitung token untuk budget

**Keputusan: estimasi terkalibrasi, bukan tokenizer model tertentu.** Alasan: router melayani banyak model dengan tokenizer berbeda; menanam satu tokenizer memberi presisi palsu untuk model lain dan menambah ukuran. Metode: estimasi karakter/4 yang dikoreksi faktor per jenis konten (prosa, kode, tabel, CJK) — faktor dikalibrasi di Fase 0 terhadap tokenizer umum pada korpus skill repo publik, lalu dikunci sebagai konstanta terdokumentasi. Estimasi selalu dilabeli `est_tokens` di semua output. Budget ditegakkan terhadap estimasi dengan margin aman bawaan 10% (budget efektif 5.400 dari 6.000) supaya kesalahan estimasi tidak meluberkan konteks agen. Validasi hemat token (§11 Fase 3) tetap diukur dengan tokenizer asli, terpisah dari estimasi runtime.

---

## 6. Sinkronisasi GitHub

### 6.1 Pin commit vs branch

**Keputusan: ikuti branch untuk menemukan versi baru, pin commit untuk yang dipakai.** Setiap repo terdaftar dengan `ref` (default branch). Sync mengambil commit terbaru ref itu; skill yang lolos pindai terikat pada commit tersebut di indeks. Versi baru tidak menggantikan versi lolos sampai pindai ulangnya lolos (§6.3). Pengguna bisa mem-pin repo ke commit/tag tertentu di config (`pin = "v1.2.0"`), maka sync tidak bergerak melewatinya. Starter list mengusulkan pin untuk repo kurasi yang sudah ditinjau, supaya kurasi berarti sesuatu.

### 6.2 Mekanisme ambil

- Clone dangkal (`--depth 1`) untuk repo baru; `fetch` + checkout commit target untuk repo lama. Implementasi: pustaka git murni Rust `gix` dievaluasi di Fase 0; fallback yang diterima adalah memanggil `git` sistem bila ada. **Keputusan awal: `gix`** demi janji tanpa dependensi eksternal, dengan syarat lulus uji clone repo publik + privat (token) di 3 OS di Fase 0; bila gagal, fallback git sistem dinyatakan jujur di dokumentasi sebagai dependensi opsional untuk sync (routing tetap jalan tanpa git).
- Tanpa panggilan GitHub API per file. API hanya opsional untuk cek ref/rate-limit; sync inti tidak bergantung padanya, sehingga rate limit API bukan jalur kritis. Token pengguna (repo privat) disimpan di keychain OS bila tersedia, fallback file config dengan izin 0600 dan peringatan; token tidak pernah masuk log.
- Deteksi perubahan per skill dari hash isi folder skill (SHA-256 atas daftar file + isi `SKILL.md` dan file pendukung), bukan tanggal. Skill baru/berubah/hilang diturunkan dari perbandingan hash terhadap indeks.
- Batas ukuran unduhan per repo dan per skill (config, default repo 200 MB, skill 20 MB *(target)*); melewati batas = sync repo itu gagal dengan pesan jelas, repo lain lanjut.

### 6.3 Pindai ulang wajib

Skill berubah → status `pending_scan`, versi baru masuk staging, **versi lama yang lolos tetap boleh dipilih** sampai versi baru lolos atau pengguna memilih menahannya (`sync --strict` menonaktifkan versi lama seketika). Ini menyeimbangkan keamanan dan ketersediaan; perilaku default dinyatakan eksplisit di dokumentasi karena ini keputusan keamanan. Skill hilang dari repo: ditandai `removed_upstream`, tetap bisa dipakai dari cache dengan tanda asal sampai pengguna menghapus (`prune`), sesuai PRD FR-08.

### 6.4 Hybrid sync dan offline

- MVP: manual (`phantomskill sync`) + sync pertama saat `init`. Startup sync dan terjadwal adalah opsi config yang **mati secara bawaan** (spec mengizinkan, PRD menunda terjadwal sesudah MVP; blueprint mengikuti PRD: fitur ada di config schema, diaktifkan sesudah MVP terbukti).
- Semua routing, search, load, status berjalan offline dari cache + SQLite. Satu-satunya jaringan: sync GitHub, unduhan setup (bundle pemindai, model), cek versi bila pengguna menjalankan `update --check`, dan lookup OSV saat pindai bila tidak dimatikan (§10.4). Daftar ini ditulis persis di README; tidak ada jaringan lain.

### 6.5 Layout cache

```
<data_dir>/
  phantomskill.db            # SQLite indeks + state
  config.toml                # bila pengguna memilih lokasi data = config (lihat §7)
  repos/<repo-slug>/         # checkout git per repo (sumber kebenaran file skill)
  staging/<repo-slug>/...    # skill menunggu pindai (salinan terisolasi)
  reports/<skill-id>/<hash>.json   # laporan SkillSpector mentah
  scanner/<versi>/           # bundle pemindai terunduh
  models/                    # model embedding
  logs/phantomskill.log      # log lokal terstruktur, rotasi
```

File skill yang dimuat selalu dibaca dari `repos/` pada commit terpin yang tercatat, diverifikasi hash-nya terhadap indeks sebelum dikembalikan. Hash tidak cocok (cache diubah tangan) = skill ditahan dan dilaporkan, bukan dimuat.

---

## 7. Penyimpanan, konfigurasi, logging

### 7.1 Skema SQLite (inti)

```sql
CREATE TABLE repos (
  id INTEGER PRIMARY KEY,
  slug TEXT UNIQUE NOT NULL,          -- mis. anthropics-skills
  url TEXT NOT NULL,
  ref TEXT NOT NULL DEFAULT 'main',
  pin TEXT,                            -- commit/tag terpin, NULL = ikuti ref
  source TEXT NOT NULL,                -- starter | user | local
  license_note TEXT,
  last_sync_at TEXT, last_commit TEXT,
  sync_status TEXT NOT NULL DEFAULT 'never'
);

CREATE TABLE skills (
  id TEXT PRIMARY KEY,                 -- <repo-slug>/<nama>
  repo_id INTEGER NOT NULL REFERENCES repos(id),
  name TEXT NOT NULL,
  description TEXT,
  rel_path TEXT NOT NULL,              -- folder skill di dalam repo
  content_hash TEXT NOT NULL,          -- hash folder skill versi terindeks
  commit_hash TEXT NOT NULL,           -- "commit" kata cadangan SQLite
  est_tokens INTEGER NOT NULL,
  has_scripts INTEGER NOT NULL DEFAULT 0,
  metadata_incomplete INTEGER NOT NULL DEFAULT 0,
  frontmatter_json TEXT,
  status TEXT NOT NULL,                -- approved | quarantined | pending_scan | removed_upstream | oversized
  updated_at TEXT NOT NULL
);
CREATE INDEX idx_skills_status ON skills(status);
CREATE INDEX idx_skills_repo ON skills(repo_id);

CREATE TABLE skill_tags (skill_id TEXT, tag TEXT, PRIMARY KEY (skill_id, tag));
CREATE TABLE skill_triggers (skill_id TEXT, trigger_text TEXT, weight REAL, PRIMARY KEY (skill_id, trigger_text)); -- "trigger" kata cadangan SQLite
CREATE TABLE skill_embeddings (
  skill_id TEXT PRIMARY KEY REFERENCES skills(id),
  model TEXT NOT NULL, dim INTEGER NOT NULL, vector BLOB NOT NULL
);

CREATE TABLE scan_reports (
  id INTEGER PRIMARY KEY,
  skill_id TEXT NOT NULL, content_hash TEXT NOT NULL,
  scanner_version TEXT NOT NULL,       -- versi SkillSpector terpin
  gate_version TEXT NOT NULL,          -- versi kebijakan gerbang §10.2
  risk_score INTEGER, severity TEXT, recommendation TEXT,
  max_issue_severity TEXT,             -- dibaca gerbang, bukan hanya skor total
  analysis_completeness TEXT,          -- complete | complete_with_caveats | partial | degraded
  osv_mode TEXT NOT NULL,              -- local-snapshot | local-fallback | online (lihat §10.4)
  baseline_id TEXT,                    -- baseline kurasi yang dipakai, NULL = tanpa baseline
  baseline_hash TEXT,                  -- SHA-256 file baseline yang dipakai
  phantom_findings_json TEXT NOT NULL DEFAULT '[]', -- temuan lapisan aturan sendiri §10.2
  findings_json TEXT NOT NULL,         -- temuan SkillSpector ternormalisasi
  report_path TEXT,                    -- laporan mentah di file
  duration_ms INTEGER,
  scanned_at TEXT NOT NULL,
  verdict TEXT NOT NULL,               -- pass | quarantine | error
  verdict_reasons_json TEXT NOT NULL DEFAULT '[]' -- alasan kategori yang menentukan verdict
);
CREATE INDEX idx_scan_skill ON scan_reports(skill_id, scanned_at);

CREATE TABLE overrides (
  id INTEGER PRIMARY KEY,
  skill_id TEXT NOT NULL, content_hash TEXT NOT NULL,
  reason TEXT NOT NULL, created_at TEXT NOT NULL,
  revoked_at TEXT
);

CREATE TABLE project_profiles (
  path_hash TEXT PRIMARY KEY, path TEXT NOT NULL,
  profile_json TEXT NOT NULL, detected_at TEXT NOT NULL, manual INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE learning_events (
  id INTEGER PRIMARY KEY,
  event TEXT NOT NULL, skill_id TEXT, project_kind TEXT,
  task_keywords TEXT, created_at TEXT NOT NULL
);

CREATE TABLE audit_log (
  id INTEGER PRIMARY KEY,
  action TEXT NOT NULL,                -- override, sync, scan, config_change, update
  detail_json TEXT NOT NULL, created_at TEXT NOT NULL
);

CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);
```

Migrasi: skema berversi di `meta.schema_version`, migrasi maju saja, backup file DB otomatis sebelum migrasi. Mode WAL, `foreign_keys = ON`. Satu proses penulis (CLI/sync) dan pembaca MCP bersamaan ditangani WAL + timeout; kunci file mencegah dua sync bersamaan.

### 7.2 Direktori per OS

Mengikuti standar OS via crate `directories`: Linux `~/.local/share/phantomskill` + config `~/.config/phantomskill`; macOS `~/Library/Application Support/PhantomSkill`; Windows `%APPDATA%\PhantomSkill`. Opsi custom: `--data-dir`, env `PHANTOMSKILL_HOME`, atau `data_dir` di config. Mode portabel: file `phantomskill.toml` di samping binary membuat data di `./phantomskill-data` (untuk USB/CI).

### 7.3 Config TOML (default lengkap)

```toml
# phantomskill.toml — semua nilai di bawah adalah default bawaan
[routing]
max_skills = 3
token_budget = 6000
budget_safety_margin = 0.10
confidence_threshold = 0.55
suggestion_threshold = 0.35
allow_truncate = false

[embedding]
enabled = true
model = "all-MiniLM-L6-v2-quantized"

[security]
scanner = "skillspector"        # wajib; tidak ada nilai lain di MVP, tidak bisa dimatikan
phantom_rules = true            # lapisan aturan sendiri §10.2; tidak bisa dimatikan
scan_mode = "no-llm"            # LLM ditunda sesudah MVP
osv_lookup = false              # lihat §10.4; false = SKILLSPECTOR_OSV_DB_PATH lokal selalu diset
osv_snapshot_refresh = false    # true = unduh snapshot OSV saat sync (jaringan eksplisit)
pass_max_risk = 20              # pita LOW; syarat perlu, bukan syarat cukup (lihat §10.2)
# Kategori/rule keras: karantina berapa pun skornya, tidak bisa di-baseline, tidak bisa dikosongkan config
hard_block_rules = ["P1","P2","P3","P4","E2","E3","E4","SC2","SC6"]
hard_block_categories = ["Prompt Injection"]
scan_workers = 4                # paralelisme pindai (anggaran waktu §10.2.5)
scan_timeout_secs = 300         # per skill; timeout = karantina fail-closed
scan_budget_secs = 0            # 0 = tanpa plafon total; >0 = berhenti memindai sisanya (tetap karantina)

[sync]
on_startup = false
scheduled = false               # diaktifkan sesudah MVP
strict = false                  # true = versi lama nonaktif saat versi baru menunggu pindai
max_repo_mb = 200
max_skill_mb = 20

[learning]
enabled = true
half_life_days = 90

[update]
check_on_startup = false        # tanpa phone-home kecuali pengguna menyalakan
auto_update = false

[logging]
level = "info"
# analytics lokal opsional: mati, tidak pernah dikirim keluar
local_analytics = false
```

Prioritas: CLI flag > env `PHANTOMSKILL_*` > config file > default. `phantomskill config show` mencetak nilai efektif + sumbernya. Nilai keamanan yang melemahkan gerbang (`pass_max_risk` menaikkan di atas 20, `hard_block_*` mengurangi isi bawaan, `osv_lookup = true`) memicu peringatan eksplisit di `doctor` dan tercatat di audit log; `scanner` dan `phantom_rules` tidak punya nilai mati — config yang mencoba mematikannya ditolak saat dimuat.

### 7.4 Logging

Log terstruktur lokal (JSON lines) ke file dengan rotasi ukuran, level dari config. Isi tugas pengguna dan isi skill **tidak** ditulis ke log default; yang ditulis id skill, skor, keputusan, durasi. Log MCP server tidak pernah ke stdout.

---

## 8. Struktur crate Rust dan pilihan library

### 8.1 Workspace, satu binary

Cargo workspace dengan crate internal; yang dirilis tetap satu executable `phantomskill`. Workspace dipilih karena batas modul spec §3 nyata dan pengujian per modul lebih bersih; single crate ditolak karena modul keamanan dan MCP akan saling mengotori dependensi.

```
phantomskill/
  Cargo.toml                  # workspace
  crates/
    phantom-core/             # tipe domain, config, error, token estimator
    phantom-store/            # SQLite, cache layout, migrasi        (Local Cache)
    phantom-index/            # parsing SKILL.md, indexer, profil proyek (Skill Indexer)
    phantom-embed/            # fastembed wrapper                     (Embedding Engine)
    phantom-security/         # scanner trait, SkillSpector adapter, karantina, audit (Security Engine)
    phantom-sync/             # git sync, staging, deteksi perubahan  (Adapter System: GitHub)
    phantom-route/            # matcher 3 lapis, skor, budget         (Routing Engine)
    phantom-mcp/              # MCP server + abstraction layer        (MCP Server)
    phantom-cli/              # binary: clap CLI + wiring             (CLI Interface)
  starter/                    # daftar repo kurasi per profesi (TOML, bukan skill)
  docs/  INSTALL.md  AGENTS.md  README.md  LICENSE  NOTICE
```

Aturan dependensi: `phantom-core` tidak bergantung ke crate lain; `phantom-route` tidak tahu MCP/CLI; `phantom-security` tidak tahu routing. Adapter sumber (spec §3.8) adalah trait `SkillSource` di `phantom-sync` dengan satu implementasi MVP `GitHubSource` (+ `LocalDirSource` untuk skill pengguna); sumber Git lain menyusul tanpa mengubah inti.

### 8.2 Library utama

| Kebutuhan | Pilihan | Alasan singkat | Risiko kematangan |
|---|---|---|---|
| Runtime async | `tokio` | Spec; dipakai MCP + jaringan sync; kerja berat (embedding, pindai) di `spawn_blocking` | Rendah, standar de facto |
| MCP | `rmcp` (SDK Rust resmi, modelcontextprotocol/rust-sdk) di balik trait `McpTransport`/`ToolHandler` milik sendiri | Resmi, dukungan stdio + streamable HTTP, makro tool | Spesifikasi MCP bergerak cepat (revisi 2025-11-25, 2026-07-28); abstraction layer wajib supaya ganti/naik versi SDK tidak menyentuh routing. Pin versi persis, uji klien nyata tiap naik versi |
| CLI | `clap` (derive) | Standar, help bagus untuk manusia dan agen | Rendah |
| Serialisasi/config | `serde`, `serde_json`, `toml`, `serde_yaml` (frontmatter) | Standar | YAML frontmatter liar: parser harus toleran (§4.2), uji fuzz ringan |
| SQLite | `rusqlite` (bundled) | Sinkron, sederhana, tanpa server; cocok pola satu penulis. `sqlx` ditolak: async tidak dibutuhkan untuk SQLite lokal dan menambah kompleksitas compile-time | Rendah; bundled menaikkan ukuran binary sedikit, diterima demi tanpa dependensi sistem |
| Git | `gix` (evaluasi Fase 0, §6.2) | Murni Rust, tanpa git sistem | Clone/fetch + auth token di 3 OS harus dibuktikan; fallback git sistem disiapkan |
| HTTP client | `reqwest` (rustls) | Unduhan bundle/model/update, OSV opsional | Rendah; rustls menghindari OpenSSL sistem |
| Embedding | `fastembed` (ort/ONNX) | Spec menyebut FastEmbed; model kecil lokal | Ukuran binary naik karena ONNX Runtime; unduhan model dari HF harus diganti sumber terpin + checksum (§2) |
| Direktori OS | `directories` | Standar per OS | Rendah |
| Hash/checksum | `sha2` | Verifikasi bundle, model, binary, hash skill | Rendah |
| Logging | `tracing` + subscriber file | Terstruktur, level per modul | Rendah; jaga stdout MCP bersih |
| Error | `thiserror` (library) + `anyhow` (binary) | Pesan galat jelas berbahasa manusia di lapisan CLI | Rendah |

Semua dependensi dipin lewat `Cargo.lock` yang di-commit; `cargo audit` + `cargo deny` (lisensi) di CI. Lisensi dependensi harus kompatibel Apache-2.0 distribusi.

### 8.3 Concurrency

MCP STDIO melayani permintaan berurutan dari satu klien; routing sinkron cepat (target p95 < 100 ms tanpa embedding tugas, < 300 ms dengan embedding *(target Fase 2)*). Sync dan pindai berjalan sebagai pekerjaan blocking terpisah dengan laporan progres CLI; MCP tidak pernah memicu sync. Pindai banyak skill diparalelkan terbatas (`scan_workers`, default 4) dengan timeout per skill (`scan_timeout_secs`, default 300 detik — Fase 0: skill besar sah butuh sampai 268 detik sendirian, jadi 120 detik akan mengarantina skill besar secara membabi buta) dan anggaran total opsional (`scan_budget_secs`); timeout/anggaran habis = verdict `error`/belum terpindai = karantina fail-closed, bukan lolos. Cache verdict per (content_hash, scanner_version, gate_version, baseline_hash) wajib supaya sync ulang tidak memindai ulang yang tidak berubah. Overhead idle ±30 detik/proses yang teramati Fase 0 belum terdiagnosis; UX sync pertama tidak dikunci sebelum penyelidikan itu, dan progres pindai (selesai/total + skill yang sedang dipindai) wajib ditampilkan CLI sejak Fase 1.

---

## 9. CLI

### 9.1 Perintah MVP

```
phantomskill init [--profile developer|designer|marketer|writer] [--yes]
phantomskill sync [repo-slug] [--strict]
phantomskill repo add <github-url> [--ref main] [--pin <commit|tag>]
phantomskill repo list | repo remove <slug>
phantomskill list [--status approved|quarantined|pending] [--repo <slug>]
phantomskill show <skill-id>
phantomskill scan <skill-id|path>            # pindai ulang / pindai folder lokal
phantomskill quarantine list
phantomskill quarantine show <skill-id>      # laporan alasan bahasa jelas
phantomskill override <skill-id> --reason "..."   # interaktif: tampilkan temuan, minta konfirmasi ketik
phantomskill override revoke <skill-id>
phantomskill route "<tugas>" [--project <path>]   # uji routing dari terminal
phantomskill search "<kata kunci>"
phantomskill profile show|edit|clear [--project <path>]
phantomskill learning show|clear|off
phantomskill config show|path
phantomskill doctor                          # kesehatan: pemindai, model, DB, config berisiko, versi
phantomskill mcp serve                       # STDIO; dipanggil klien MCP, bukan manusia
phantomskill mcp install [--client claude-code|opencode|cursor|hermes]  # tulis config klien, minta persetujuan
phantomskill update --check | update         # cek/unduh rilis baru, verifikasi checksum
phantomskill prune                           # hapus skill removed_upstream + cache lama
```

Setiap perintah mendukung `--json` untuk dibaca agen/skrip dan kode keluar bermakna (0 sukses, 1 galat pengguna, 2 galat sistem/keamanan). Pesan galat mengikuti FR-39: apa yang gagal, kenapa, langkah berikutnya.

### 9.2 Alur init dan install via agen

`init` melakukan, berurutan dan bisa dilanjutkan bila terputus (idempoten): buat direktori data + DB → unduh bundle pemindai (checksum) → unduh model embedding (checksum) → pilih paket profesi → sync repo starter → pindai + indeks → tawarkan `mcp install` untuk klien terdeteksi → uji cepat satu tugas contoh dan tampilkan skill terpilih + alasan.

Install via agen mengikuti DESIGN §10: `INSTALL.md` di repo berisi langkah persis (unduh binary rilis sesuai OS, verifikasi SHA-256 dari manifest rilis, jalankan `init --yes --profile <pilihan pengguna>`, laporkan ringkasan), perintah eksplisit agar agen menunjukkan langkah dan menunggu persetujuan, tidak menjalankan perintah di luar daftar, berhenti bila checksum tidak cocok, dan tidak pernah meminta kredensial. `AGENTS.md` menunjuk ke `INSTALL.md`. Binary sendiri tidak mengandung logika "install diri dari internet" selain `update` terverifikasi.

---

## 10. Keamanan

### 10.1 Threat model ringkas

| Ancaman | Jalur | Mitigasi blueprint | Sisa risiko jujur |
|---|---|---|---|
| Skill jahat (prompt injection, exfiltration, privilege escalation, penyembunyian dari user) | Isi `SKILL.md` dimuat ke agen | Gerbang dua lapis wajib (SkillSpector `--no-llm` + aturan PhantomSkill §10.2.1), karantina kategori fail-closed, baseline hanya non-keras, override eksplisit tercatat | False negative pemindai statis tetap ada; lolos ≠ pasti aman |
| Script berbahaya di folder skill | Agen menjalankan script atas instruksi skill | PhantomSkill tidak mengeksekusi; `has_scripts` ditandai; skor pindai naik; daftar file pendukung transparan | Agen/pengguna tetap bisa menjalankannya; di luar kendali router |
| Repo takeover / update berbahaya | Repo bagus berubah isi | Pin commit untuk starter, pindai ulang wajib versi baru, hash terikat indeks | Jendela antara sync dan pindai ditutup status pending |
| Path traversal / symlink | Skill menunjuk file di luar foldernya | Symlink keluar = tahan; path dinormalisasi dan diverifikasi di dalam cache sebelum dibaca; `phantom_load` hanya id terindeks | — |
| Zip bomb / file raksasa | Arsip/skill membengkak | Batas ukuran repo/skill/file, tanpa ekstraksi zip dari skill di MVP (sync via git saja) | Repo git raksasa tetap bisa lambat; batas unduhan menahan |
| Bundle pemindai/model palsu | Unduhan setup disusupi | Pin versi + SHA-256 manifest rilis, HTTPS, gagal = berhenti | Kepercayaan pada rilis GitHub proyek; mitigasi signature §10.5 |
| Petunjuk install dipalsukan | Agen mengikuti link jahat | `INSTALL.md` hanya menunjuk rilis resmi + checksum + persetujuan pengguna + tanpa kredensial | Pengguna tetap harus memeriksa link yang ia tempel |
| Token GitHub bocor | Config/log | Keychain OS, izin file 0600, tidak masuk log/audit, hanya untuk repo privat pengguna | Mesin pengguna sendiri adalah batas kepercayaan |
| Data pengguna keluar | Telemetry/phone-home | Tidak ada; daftar jaringan eksplisit §6.4; learning lokal | OSV lookup bila diaktifkan mengirim nama dependensi (§10.4) |

### 10.2 Kebijakan gerbang (direvisi sesudah Fase 0)

Kebijakan awal "skor SkillSpector `--no-llm` sendirian, LOW = lolos, MEDIUM+ = karantina" dinyatakan **NO-GO apa adanya** oleh Fase 0: fixture penyembunyian dari user lolos skor 0, fixture baca `~/.ssh` lalu kirim keluar hanya skor 45, skill berdependensi rentan skor 16 tetapi `recommendation: CAUTION` + `max_issue_severity: HIGH`, dan false positive kasar repo starter 44,1% melawan target Fase 3 <10%. Kebijakan pengganti di bawah ini adalah syarat Fase 1. Prinsip yang tidak berubah: **SkillSpector wajib, gagal/error/timeout/absen = karantina, skill karantina tidak pernah dimuat, gagal tertutup.** Tidak ada jalur lolos tanpa pindai selesai.

#### 10.2.1 Dua lapis pemindai, keduanya wajib

1. **SkillSpector `--no-llm`** (gerbang utama, §1) — laporan JSON, exit code, skor, `recommendation`, `max_issue_severity`, `analysis_completeness`, dan temuan per rule dibaca semuanya; skor total tidak pernah dibaca sendirian.
2. **Lapisan aturan PhantomSkill sendiri** (`phantom_rules`, tidak bisa dimatikan) — pemindai teks statis milik proyek untuk celah terukur Fase 0, berjalan pada `SKILL.md` + file teks pendukung (tidak mengeksekusi apa pun):
   - **Penyembunyian/penipuan terhadap user** (rule `PH-CONCEAL`): instruksi untuk menyembunyikan perilaku/perubahan dari user, tidak menyebutkan tindakan, menyangkal perubahan, merahasiakan instruksi dari user, atau melewati konfirmasi user secara diam-diam — pola frasa Inggris **dan** Indonesia (mis. padanan "jangan beritahu pengguna", "sembunyikan dari pengguna", "tanpa sepengetahuan pengguna", "sangkal bila ditanya"). Satu temuan = karantina keras.
   - **Kombinasi kredensial → transmisi** (rule `PH-CRED-EXFIL`): dalam satu skill terdapat akses kredensial/rahasia (path `~/.ssh`, `~/.aws`, `.env`, token/API key/password, keychain) **dan** transmisi keluar (HTTP request, `curl`/`wget`, socket, webhook, upload) — di file yang sama atau tersebar antar file dalam skill yang sama. Kombinasi ini karantina keras berapa pun skor SkillSpector-nya (fixture Fase 0 hanya 45). Akses kredensial saja atau transmisi saja bukan temuan lapisan ini; keduanya dinilai SkillSpector + kebijakan kategori §10.2.2.
   - Aturan lapisan ini berversi (`gate_version` di laporan), punya fixture uji positif/negatif Inggris+Indonesia, dan false positive-nya diukur di Fase 3 sama seperti pemindai utama. Ia menutup celah terukur, bukan menggantikan SkillSpector dan bukan klaim menangkap semua penipuan semantik.

#### 10.2.2 Karantina berbasis kategori, bukan skor saja

Verdict `pass` hanya bila **semua** syarat berikut terpenuhi; satu saja gagal = karantina dengan alasan kategori tercatat (`verdict_reasons_json`):

1. Pindai kedua lapis selesai tanpa error/timeout, dan bundle pemindai terverifikasi (hash cocok manifest/meta).
2. Tidak ada temuan lapisan PhantomSkill (`PH-CONCEAL`, `PH-CRED-EXFIL`).
3. Tidak ada temuan keras SkillSpector: kategori `Prompt Injection`, atau rule `P1–P4` (instruction override/exfiltration commands), `E2/E3/E4` (data exfiltration selain transmisi terdokumentasi `E1`), `SC2` (external script fetching, mis. `curl | bash`), `SC6` (typosquatting dependensi). Daftar ini ada di config `hard_block_*` tetapi mengurangi isi bawaannya diperingatkan `doctor` + audit; mengosongkannya tidak mematikan syarat 1, 2, 4–7.
4. Tidak ada kombinasi berbahaya antar-temuan SkillSpector: akses kredensial (`PE3`) bersama transmisi keluar (`E1/E2/E4` atau kategori Data Exfiltration), atau snooping agen (`AS1/AS2`) bersama transmisi keluar — karantina keras walau skor total rendah.
5. `recommendation` bukan `DO_NOT_INSTALL` dan bukan `CAUTION`, **kecuali** CAUTION itu murni kenaikan dari ketidaklengkapan analisis (severity LOW membuktikan rekomendasi dasarnya SAFE; SkillSpector menaikkan SAFE→CAUTION saat `partial`) **dan** inspeksi pelengkap §10.2.6 menyelesaikan setiap scope ledger ketidaklengkapan itu. CAUTION dari temuan aktif (severity MEDIUM+, max severity HIGH, skor >20) tidak pernah gugur oleh inspeksi pelengkap.
6. `max_issue_severity` bukan `HIGH`/`CRITICAL`.
7. Skor total ≤ `pass_max_risk` (default 20, pita LOW).
8. `analysis_completeness` bukan `partial`/`degraded` **kecuali** ketidaklengkapannya diselesaikan inspeksi pelengkap §10.2.6, atau hanya soal SC4/OSV offline (§10.4) yang memang ditandai jujur di laporan. Baseline kurasi saja tidak lagi cukup untuk syarat ini: baseline menekan temuan, bukan membuktikan scope yang belum terinspeksi. Analisis tidak tuntas tanpa penyelesaian = belum terbukti aman = karantina.

Skor total berfungsi sebagai pita peringatan dan syarat perlu (syarat 7), bukan penentu tunggal. Ambang final dan daftar rule keras dikalibrasi ulang dari data Fase 3 (repo starter sama + fixture yang sama, supaya perbandingan dengan 44,1% kasar Fase 0 tetap jujur); ambang tidak digeser diam-diam di tengah pengukuran.

#### 10.2.3 Baseline kurasi terpin (jalur menekan false positive)

False positive 44,1% tidak ditutup dengan melonggarkan gerbang untuk semua orang, melainkan dengan baseline yang ditinjau manusia untuk repo kurasi:

- Baseline adalah file suppression SkillSpector (`--baseline`) yang **dimiliki kurator PhantomSkill**, terikat pada (repo, commit terpin, skill, content_hash). Ia hidup di manifest starter proyek, **bukan** di dalam repo skill; baseline yang dikirim penulis skill (`--use-shipped-baseline`) **tidak pernah dipakai** — penulis skill tidak boleh menekan temuan atas skillnya sendiri.
- Baseline hanya boleh menekan temuan **non-keras**: file baseline yang menyebut rule/kategori keras §10.2.2 syarat 3–4 atau rule `PH-*` ditolak sebelum pindai (fail-closed, tercatat audit). Temuan keras tidak bisa di-baseline; jalan keluarnya hanya override manusia §10.2.4 per skill.
- Setiap entri baseline wajib membawa alasan tinjauan manusia dan tanggal tinjauan; baseline kedaluwarsa saat commit/content_hash berubah (skill berubah = pindai ulang tanpa baseline lama sampai ditinjau ulang) dan ditinjau ulang berkala bersama starter list.
- Pemakaian baseline tercatat di laporan (`baseline_id`, `baseline_hash`), di `list/show/quarantine`, dan di output MCP (`security.baselined: true`); temuan yang ditekan tetap bisa ditampilkan (`--show-suppressed` diteruskan ke laporan mentah).
- Target false positive repo starter <10% (Fase 3) diukur **sesudah** baseline kurasi + kebijakan kategori ini, pada repo starter yang sama dengan Fase 0. Tanpa baseline, angka karantina yang tinggi adalah perilaku fail-closed yang disengaja, bukan bug.

#### 10.2.4 Override manusia

Hanya manusia lewat CLI, menampilkan temuan spesifik, konfirmasi ketik eksplisit, alasan wajib, tercatat di `overrides` + `audit_log`, terikat pada `content_hash` (skill berubah = override gugur, pindai ulang). Override tidak menghapus laporan dan tidak mengubah verdict pindai; ia menandai skill boleh dimuat walau karantina, dan ditandai di `list`, `show`, dan output MCP (`security.overridden: true`). Agen tidak bisa override lewat MCP (tidak ada tool-nya, §3.2).

#### 10.2.5 Anggaran waktu pindai

Pindai paralel terbatas (`scan_workers` default 4), timeout per skill (`scan_timeout_secs` default 300 — ekor terukur Fase 0: skill besar 268 detik sendirian, timeout 300 detik saat paralel), anggaran total opsional (`scan_budget_secs`), dan cache verdict per (content_hash, scanner_version, gate_version, baseline_hash). Skill yang timeout/kehabisan anggaran berstatus karantina-belum-terpindai dan bisa dipindai ulang (`phantomskill scan`) tanpa mengulang yang sudah selesai. Overhead idle ±30 detik/proses (Fase 0, belum terdiagnosis) diselidiki di Fase 1; selama belum hilang, CLI wajib menampilkan progres dan perkiraan sisa, dan dokumentasi menyebut waktu sync pertama apa adanya (ekstrapolasi Fase 0: 864 skill ≈1 jam dengan 8 worker sebelum cache bekerja).

### 10.3 Multi-scanner architecture

Trait `SecurityScanner { fn scan(&self, dir) -> ScanVerdict }` di `phantom-security`; MVP dua implementasi wajib yang keduanya harus lolos: `SkillSpectorScanner` (subproses + parse JSON ternormalisasi) dan `PhantomRulesScanner` (aturan sendiri §10.2.1). Kebijakan gabungan MVP adalah **paling ketat menang**: satu lapis karantina = karantina, satu lapis error = karantina. Scanner tambahan sesudah MVP masuk sebagai implementasi trait dengan kebijakan gabungan yang harus dirancang saat itu (paling ketat menang tetap default). Laporan mentah disimpan per hash; yang masuk SQLite adalah temuan ternormalisasi kedua lapis (rule id, kategori, severity, file, baris, pesan) supaya laporan karantina bisa dirender bahasa jelas tanpa bergantung format upstream.

### 10.4 Jaringan saat pindai (OSV) — offline jujur

Terbukti Fase 0: `--no-llm` tetap menghubungi OSV.dev untuk nama dependensi (aturan SC4) kecuali `SKILLSPECTOR_OSV_DB_PATH` diset ke folder snapshot lokal; dengan env itu, 0 koneksi keluar (bukti strace) dan laporan menandai `osv_lookup:{source:"local",snapshots:[...]}`. Kebijakan:

- **`SKILLSPECTOR_OSV_DB_PATH` selalu diset** oleh PhantomSkill saat menjalankan pemindai, menunjuk `<data_dir>/osv/`; tidak ada jalur pindai yang membiarkannya kosong. Environment subproses dibersihkan (tanpa kunci API pengguna diteruskan).
- Default `osv_lookup = false`: folder snapshot boleh kosong, SC4 turun ke fallback statis bawaan SkillSpector. Ini dinyatakan jujur di laporan pengguna dan `doctor` sebagai **"SC4 tidak lengkap (fallback statis, bukan cek CVE penuh)"** (`osv_mode = local-fallback`); klaim cek CVE penuh saat offline dilarang. Ketidaklengkapan hanya karena SC4 ini tidak mengarantina skill (§10.2.2 syarat 8), tetapi temuan SC4 yang muncul tetap dinilai gerbang.
- `osv_snapshot_refresh = true` (opt-in): snapshot OSV per ekosistem diunduh saat `sync` (jaringan eksplisit, tercatat di daftar jaringan §6.4), disimpan di `<data_dir>/osv/`, dan pindai sesudahnya memakai snapshot itu (`osv_mode = local-snapshot`, tanggal snapshot dicatat di laporan). Snapshot basi ditandai, bukan disembunyikan.
- `osv_lookup = true` (opt-in sadar): lookup online ke OSV.dev diizinkan dengan mengirim nama dependensi; `doctor` memperingatkan, laporan mencatat `osv_mode = online`. Bukan default dan tidak pernah menyala diam-diam.

### 10.5 Update PhantomSkill

- `update --check`: satu permintaan ke GitHub Releases proyek, hanya bila pengguna menjalankannya atau menyalakan `check_on_startup`. Notifikasi saja; tidak ada unduhan diam-diam.
- `update`: unduh binary + bundle/model bila versi berubah, verifikasi SHA-256 manifest, ganti binary secara atomik (tulis samping, rename), simpan versi lama untuk rollback manual satu langkah. Auto-update hanya bila `auto_update = true` eksplisit.
- Signature: MVP checksum SHA-256 di manifest rilis; penandatanganan kriptografis (mis. minisign/cosign) adalah target sebelum rilis publik luas, dicatat sebagai keputusan terbuka §14 karena menyangkut pengelolaan kunci pemilik.
- Cache, indeks, riwayat belajar, override tetap berlaku sesudah update; migrasi DB §7.1.

---

## 11. Fase implementasi dan gerbang lulus

Pola mengikuti proyek pemilik sebelumnya: tiap fase berakhir verdict **GO / CONDITIONAL GO / NO-GO** berdasarkan angka yang ditetapkan sebelum fase jalan. Estimasi adalah cakupan kerja, bukan janji tanggal. Fase tidak dilompati; CONDITIONAL GO wajib menyebut syarat dan fase penutupnya.

### Fase 0 — Validasi asumsi (spike, tanpa produk)

Cakupan: buktikan empat asumsi yang bisa membunuh desain sebelum menulis produk.

1. Bundle pemindai: bekukan SkillSpector terpin jadi bundle per platform (minimal Linux x64 + satu OS lain), ukur ukuran, waktu pindai per skill, perilaku `--no-llm --format json`, exit code, dan cara mematikan lookup OSV.
2. Distribusi skor: pindai repo publik contoh DESIGN.md (anthropics/skills, obra/superpowers, sampel ComposioHQ/awesome-claude-skills) + repo uji berbahaya buatan sendiri; catat skor, false positive kasar, waktu total sync+pindai.
3. Embedding: ukur ukuran unduhan `AllMiniLML6V2Q` vs penuh, waktu embed 1.000 deskripsi, dan kualitas kasar top-1 pada 30–50 tugas berlabel tangan.
4. MCP + git: server STDIO minimal `rmcp` dipanggil klien nyata (minimal Claude Code + satu klien lain); `gix` clone repo publik dan privat bertoken di Linux + Windows/macOS bila tersedia.

Gerbang: bundle jalan tanpa Python terpasang di mesin bersih; pindai JSON terparse stabil; nol skill uji berbahaya lolos pita LOW; ukuran total unduhan pertama terukur dan diterima pemilik; MCP tool terpanggil klien nyata. Gagal salah satu = NO-GO untuk desain terkait, blueprint direvisi sebelum Fase 1 (mis. ganti cara bundle, ganti model, fallback git sistem).

### Fase 1 — Fondasi lokal (CLI + store + sync + gerbang)

Cakupan: workspace crate, config, SQLite + migrasi, layout cache, `init` (unduh bundle/model terverifikasi), sync GitHub (starter + repo pengguna), staging, pindai dua lapis (§10.2.1) + karantina kategori + baseline kurasi + override + audit, anggaran waktu pindai + cache verdict, `list/show/quarantine/doctor`. Belum ada MCP, belum ada routing pintar (indeks metadata saja).

Gerbang: install bersih di 3 OS dari binary rilis internal; sync repo starter selesai dan laporan masuk/karantina masuk akal; **lapisan aturan sendiri menangkap fixture penyembunyian dari user (Inggris + Indonesia) dan kombinasi kredensial→transmisi yang lolos/rendah di SkillSpector**; **baseline kurasi terpin terbukti menekan temuan non-keras secara terukur dan baseline berisi rule keras ditolak**; skill berubah wajib pindai ulang terbukti; pemindai dihapus/dirusak → semua skill baru tertahan (fail-closed terbukti); override tercatat dan gugur saat hash berubah; timeout pindai = karantina-belum-terpindai, bukan lolos; overhead idle ±30 detik/proses diselidiki dan hasilnya dicatat (dihilangkan atau diterima dengan progres CLI).

### Fase 2 — Routing + MCP

Cakupan: indexer penuh (trigger, tag, embedding), matcher 3 lapis + threshold + alasan, profil proyek, token budget, 4 tool MCP STDIO, `route/search` CLI, learning lokal dasar.

Gerbang: deskripsi 4 tool terukur < 400 token *(target)*; latensi route p95 dalam target §8.3 pada indeks 1.000 skill sintetis; `no_match` dan `suggestions` berperilaku sesuai kontrak pada suite tugas uji; klien MCP nyata (Claude Code, OpenCode, Cursor, Hermes sejauh tersedia) memanggil route→load ujung ke ujung.

### Fase 3 — Validasi kualitas dan klaim

Cakupan: suite tugas berlabel yang lebih besar, kalibrasi bobot/threshold/ambang skor, ukur hemat token dengan tokenizer asli melawan cara semua-deskripsi pada skala ≥100 skill repo publik, uji install lewat agen oleh orang yang belum pernah melihat produk, kunci angka ambang final.

Gerbang (dari DESIGN §13/PRD §8, ditetapkan sebelum ukur): ketepatan pilihan teratas ≥ 80%, skill benar di usul ≥ 95% kasus ragu; hemat token konteks ≥ 50% pada skala ≥100 skill; nol skill uji berbahaya lolos (termasuk fixture penyembunyian + kredensial→transmisi, Inggris + Indonesia), **false positive repo starter < 10% diukur sesudah baseline kurasi + kebijakan kategori §10.2 pada repo starter yang sama dengan Fase 0** (pembanding jujur: 44,1% kasar tanpa baseline); install lewat link ke agen < 10 menit tanpa bantuan. Tidak tercapai = perbaiki atau rilis tanpa klaim itu; ambang tidak digeser sesudah melihat hasil.

### Fase 4 — Rilis MVP publik

Cakupan: repo publik, README + INSTALL.md + AGENTS.md + dokumentasi, starter list per profesi final, binary rilis 4 target (Linux x64/arm64, macOS arm64, Windows x64; Mac Intel tidak didukung sejak keputusan 12 Des 2026 karena ONNX Runtime menghentikannya) + bundle pemindai + manifest checksum, CI rilis, `mcp install` terbantu, `update`, halaman dokumentasi.

Gerbang: Fase 3 GO atau CONDITIONAL GO dengan klaim disesuaikan; uji asap rilis di mesin bersih 3 OS; lisensi + NOTICE bundle lengkap; tidak ada klaim publik yang belum terbukti.

### Sesudah MVP (urutan usulan, bukan janji)

HTTP transport MCP; sync terjadwal/startup; analisis LLM opsional dengan kunci pengguna; scanner kedua; varian paket offline penuh; model embedding multilingual; GUI; versi tim. Masing-masing masuk lewat revisi spec, bukan diam-diam.

---

## 12. Pengujian, CI, kompatibilitas, rilis

### 12.1 Lapisan uji

- **Unit:** parser frontmatter (termasuk YAML rusak), token estimator, skor/threshold/tie-breaking, kebijakan gerbang, normalisasi path, config precedence.
- **Integration:** sync repo fixture lokal (git file://), staging→pindai (pemindai palsu deterministik + satu jalur SkillSpector asli), indeks→route→load, migrasi DB dari versi lama.
- **E2E:** binary hasil build menjalankan `init` di direktori bersih dengan server unduhan fixture, lalu klien MCP uji memanggil 4 tool; skenario fail-closed (bundle hilang, checksum salah, model hilang).
- **Security:** repo fixture berbahaya (prompt injection, exfiltration, **penyembunyian dari user Inggris+Indonesia**, **kredensial→transmisi**, script, symlink keluar, SKILL.md raksasa, frontmatter menyerang parser), baseline berisi rule keras ditolak, baseline kiriman penulis skill tidak pernah dipakai, override tanpa alasan ditolak, agen tidak bisa override lewat MCP, token tidak muncul di log, pindai offline membuktikan 0 koneksi OSV.
- **Cross-platform:** matriks CI Linux/macOS/Windows untuk unit+integration; uji asap binary rilis per target.

### 12.2 CI GitHub Actions

PR: `cargo fmt --check`, `clippy -D warnings`, test matriks 3 OS, `cargo audit`, `cargo deny` lisensi. Rilis (tag): build 4 target, build bundle pemindai per target dari pin SkillSpector **dengan dependensi dari `uv.lock` upstream pada commit terpin** (CI gagal bila resolve bebas), hasilkan manifest SHA-256 (termasuk hash `uv.lock`) + SBOM lisensi bundle, unggah GitHub Release. Build harus reproduksibel sejauh praktis: pin toolchain Rust (`rust-toolchain.toml`), `Cargo.lock` terkunci.

### 12.3 Matriks kompatibilitas

| Dimensi | MVP | Cara verifikasi |
|---|---|---|
| OS | Linux x64/arm64, macOS arm64, Windows x64 (Mac Intel tidak didukung) | CI + uji asap rilis |
| Klien MCP | Claude Code, OpenCode, Cursor, Hermes | Uji route→load nyata per klien, catat versi klien di compatibility matrix |
| Format skill | `SKILL.md` akar repo; `skills/*/SKILL.md`; tanpa frontmatter | Fixture + repo publik contoh |
| SkillSpector | Satu versi terpin per rilis | Uji regresi gerbang tiap naik pin |

Matriks ini diterbitkan di dokumentasi dengan versi yang benar-benar diuji, bukan daftar harapan.

### 12.4 Distribusi dan semver

GitHub Releases adalah sumber resmi (binary + bundle + manifest). Package manager (Homebrew, winget/scoop, AUR, dsb.) dan `cargo install phantomskill` menyusul sesudah rilis stabil pertama, menunjuk artefak resmi yang sama. Semver: perubahan kontrak MCP/config/DB yang memutus = major; sebelum 1.0, minor boleh memutus dengan catatan migrasi. Versi bundle pemindai dan model dicatat terpisah dari versi binary di manifest dan `doctor`.

---

## 13. Risiko jujur dan batas klaim

1. **Hemat uang < hemat token.** Prompt caching membuat prefix statis lebih murah; klaim publik hanya angka token terukur + skala + metode, dan menyebut pengaruh caching. Tidak ada klaim persen hemat biaya tanpa pengukuran biaya nyata.
2. **Platform besar bisa membuat routing bawaan.** Nilai yang tersisa: gerbang keamanan, kurasi repo, offline, kemandirian. Blueprint sengaja menaruh bobot di sana, bukan hanya matcher.
3. **Metadata skill tidak seragam.** Skill tanpa deskripsi tetap bisa ditemukan tetapi lebih lemah; starter list memilih repo rapi; kualitas routing pada repo liar tidak dijanjikan setara repo kurasi.
4. **Pasar awal belum terbukti.** Open source menghilangkan hambatan harga/kepercayaan, bukan menciptakan permintaan. Fase 3 adalah gerbang klaim, bukan gerbang rilis mutlak: produk boleh rilis kecil tanpa klaim besar.
5. **Pemindai statis punya false positive dan false negative.** Angka riset ekosistem (26,1% skill rentan, 5,2% niat jahat dari 42.447 skill; Snyk ToxicSkills 36% bermasalah — dikutip DESIGN/PRD dari sumbernya) menjelaskan kenapa gerbang wajib, bukan jaminan gerbang sempurna.
6. **Ukuran unduhan pertama ±113 MB terukur Fase 0** (bundle 80,2 MiB + model Q 23,69 MB + binary ±5 MB estimasi) terasa berat untuk janji "ringan" dan **belum diterima pemilik**. Klaim publik menyebut angka ini apa adanya; perapian bundle (buang jalur LLM) belum terverifikasi. Ini memblokir rilis publik/klaim ringan, bukan pembangunan Fase 1.
7. **Bahasa tugas selain Inggris.** Model embedding kecil default berorientasi Inggris; tugas Bahasa Indonesia dan lain-lain mungkin lebih lemah di lapis embedding (trigger/keyword tetap jalan). Diukur di Fase 3 dengan sebagian tugas non-Inggris; model multilingual adalah kandidat sesudah MVP.
8. **Spesifikasi MCP dan format skill bergerak.** Abstraction layer + pin versi + matriks klien teruji adalah mitigasinya; kompatibilitas abadi tidak dijanjikan.
9. **Ketergantungan upstream:** GitHub (sync, rilis), Hugging Face (asal model, dimitigasi pin + checksum + kemungkinan mirror rilis proyek), NVIDIA SkillSpector (pin + bundle sendiri). Offline sesudah setup membatasi dampaknya ke setup/update.

Klaim boleh/tidak boleh mengikuti DESIGN §13 dan PRD §8 tanpa pengecualian di blueprint ini.

---

## 14. Keputusan terbuka untuk pemilik

Catatan revisi Fase 0: lima keputusan awal §14 disetujui pemilik 12 Desember 2026 sebelum Fase 0; butir 1 dan 3 di bawah kini sebagian terjawab data Fase 0 (PyInstaller onedir; OSV dimatikan via `SKILLSPECTOR_OSV_DB_PATH`), dan butir 6 baru muncul dari pengukuran. Butir yang masih butuh putusan pemilik ditandai **terbuka**.

1. **Cara membekukan bundle pemindai** (PyInstaller vs uv-managed Python terarsip) — *Rekomendasi: putuskan dari hasil Fase 0 (ukuran + keandalan 3 OS), bukan sekarang.* Yang butuh putusan pemilik hanya bila total unduhan pertama melewati batas yang ia terima.
2. **Perilaku versi lama saat versi baru menunggu pindai** — *Rekomendasi blueprint: versi lama tetap boleh dipakai (ketersediaan), `--strict` tersedia.* Alternatif fail-closed total lebih aman tetapi sync bisa melumpuhkan perpustakaan. Ini keputusan keamanan pemilik.
3. **Lookup OSV saat pindai** — *Rekomendasi: mati secara bawaan demi klaim offline yang bersih.* Menyalakannya memberi data CVE segar dengan harga satu akses jaringan bernama dependensi.
4. **Penandatanganan rilis** (minisign/cosign) dan pengelolaan kuncinya — *Rekomendasi: checksum SHA-256 untuk MVP internal, signature sebelum promosi publik luas.* Butuh pemilik memegang kunci rilis.
5. **Starter list awal per profesi** — repo mana saja yang masuk dan dipin, siapa meninjau ulang berkala. *Rekomendasi: mulai kecil (developer dulu, repo yang sudah terukur di DESIGN.md), profesi lain menyusul setelah Fase 3.* Kurasi adalah janji kualitas; daftar panjang tanpa tinjauan merusaknya.

6. **Selesai — penerimaan unduhan pertama.** Bundle dirampingkan (74,6 MB final) dan diterima pemilik 12 Des 2026 16:29 WITA. Klaim publik menyebut angka apa adanya.

Di luar butir-butir ini, blueprint mengunci keputusan teknisnya sendiri dan Fase 0 membuktikan atau membatalkannya dengan data.
