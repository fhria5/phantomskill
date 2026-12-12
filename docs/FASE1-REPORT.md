# PhantomSkill — Laporan Fase 1 (Revisi Gerbang + Fondasi)

Tanggal: 12 Desember 2026 (WITA). Perintah pemilik: "Revisi blueprint gerbang,
lalu Fase 1". Acuan: `PHANTOMSKILL-SPEC-v1.0.md`, `BLUEPRINT-TEKNIS.md`
(hasil revisi), `FASE0-REPORT.md` (CONDITIONAL GO).

## Verdict: Fase 1 SEBAGIAN — fondasi jalan dan teruji di Linux x64 sandbox

Yang inti Fase 1 (workspace Rust, config, SQLite, sync, gerbang dua lapis,
karantina, baseline, override, audit, CLI) **dibangun dan dibuktikan E2E**.
Fase 1 **belum selesai penuh**: unduhan bundle/model dari rilis resmi, install
bersih 3 OS, baseline kurasi starter yang menekan false positive repo starter
secara terukur, dan penyelidikan overhead idle pemindai belum dikerjakan
(rincian §5). Tidak ada push GitHub, repo publik, atau deploy.

## 1. Revisi blueprint gerbang (`BLUEPRINT-TEKNIS.md`, 642 → 705 baris)

Menjawab temuan Fase 0 satu per satu, tanpa melemahkan syarat (SkillSpector
wajib, gagal = karantina, tidak pernah dimuat, gagal tertutup; skill murni
GitHub; Apache 2.0, tidak dijual):

- **§10.2 kebijakan gerbang ditulis ulang.** Kebijakan skor-saja dinyatakan
  NO-GO apa adanya. Penggantinya dua lapis wajib: SkillSpector `--no-llm` +
  lapisan aturan PhantomSkill sendiri (`PH-CONCEAL` penyembunyian dari user
  Inggris+Indonesia; `PH-CRED-EXFIL` kombinasi kredensial→transmisi).
  Verdict lolos hanya bila semua syarat kategori terpenuhi: tanpa temuan
  PhantomSkill, tanpa rule/kategori keras (`P1–P4`, `E2/E3/E4`, `SC2`, `SC6`,
  Prompt Injection), tanpa kombinasi `PE3`+transmisi atau `AS1/AS2`+transmisi,
  `recommendation` bukan `DO_NOT_INSTALL`/`CAUTION`, `max_issue_severity`
  bukan HIGH/CRITICAL, skor ≤20, analisis tuntas (kecuali baseline kurasi atau
  ketidaklengkapan murni SC4/OSV offline).
- **Baseline kurasi terpin (§10.2.3):** milik kurator, terikat repo+commit+
  content_hash, alasan+ tanggal tinjauan wajib, kedaluwarsa saat isi berubah.
  Baseline kiriman penulis skill tidak pernah dipakai. Baseline yang memuat
  rule/kategori keras atau `PH-*` ditolak sebelum pindai.
- **OSV offline jujur (§10.4):** `SKILLSPECTOR_OSV_DB_PATH` selalu diset
  (kecuali `osv_lookup=true` eksplisit); default `local-fallback` dilabeli
  "SC4 tidak lengkap, bukan cek CVE penuh" di laporan dan `doctor`;
  snapshot refresh dan lookup online hanya opt-in tercatat.
- **Anggaran waktu pindai (§8.3, §10.2.5):** paralel `scan_workers` (4),
  timeout per skill 300 detik (ekor terukur 268 detik), anggaran total
  opsional, cache verdict per (hash, versi pemindai, versi gerbang, hash
  baseline), progres CLI wajib, timeout = karantina-belum-terpindai.
- **Skema MCP portabel + anggaran token eksplisit (§3.1):** deskripsi 4 tool
  <400 token dan definisi penuh `tools/list` <600 token sebagai dua angka
  terpisah; hindari type-array null, strip kunci verbose, tanpa
  `outputSchema`, lolos MCP Inspector `--strict`.
- **Pin lockfile bundle (§1.3, §12.2):** bundle dibangun CI dari `uv.lock`
  upstream pada commit terpin; manifest mencatat hash lockfile; resolve pip
  bebas = CI gagal.
- **Config (§7.3):** `scanner`/`phantom_rules` tidak bisa dimatikan (config
  yang mencoba ditolak), `hard_block_*`, `scan_workers/timeout/budget`,
  peringatan `doctor` untuk config yang melemahkan gerbang.
- **Skema SQLite (§7.1):** laporan pindai menyimpan `gate_version`,
  `max_issue_severity`, `analysis_completeness`, `osv_mode`, baseline
  id+hash, temuan PhantomSkill, durasi, alasan verdict. Kolom `commit`/
  `trigger` diganti `commit_hash`/`trigger_text` (kata cadangan SQLite,
  ketemu saat tes).
- **Gerbang Fase 1/3 (§11):** Fase 1 menambah syarat lapisan aturan menangkap
  fixture penyembunyian + kredensial→transmisi dan baseline menekan temuan
  non-keras terukur; target false positive Fase 3 <10% diukur sesudah
  baseline+kategori pada repo starter yang sama (pembanding 44,1% kasar).
- **Unduhan pertama ±113 MB (§1.3, §13.6, §14.6):** dicatat apa adanya,
  **penerimaan pemilik belum ada**; tidak memblokir Fase 1, memblokir klaim
  "ringan" dan rilis publik Fase 4.

## 2. Yang dibangun

Workspace Cargo di akar `skill-router/` (satu binary `phantomskill`):

| Crate | Isi |
|---|---|
| `phantom-core` | Config TOML + validasi keamanan, path data per OS, layout cache, hash folder, slug, estimasi token |
| `phantom-index` | Penemuan `SKILL.md` (kedalaman ≤3), parsing frontmatter toleran, metadata/tag/trigger, deteksi script/symlink keluar/oversized |
| `phantom-security` | Aturan PhantomSkill, adapter SkillSpector (subproses, timeout, env bersih, OSV lokal selalu), kebijakan gerbang kategori, validasi baseline |
| `phantom-store` | SQLite (rusqlite bundled, WAL), skema v1 + migrasi, repos/skills/scan/override/audit/meta, cache verdict |
| `phantom-sync` | Trait `SkillSource`: `GitHubSource` (gix clone dangkal) + `LocalDirSource` |
| `phantom-cli` | Binary `phantomskill`: `init`, `repo add/list/remove`, `sync`, `list`, `show`, `scan`, `gate-check-report`, `quarantine list/show`, `override` (+revoke), `baseline add/list`, `config show/path`, `starter`, `doctor`; `--json` dan `--data-dir` global |

Plus `starter/developer.toml` (daftar alamat repo, bukan bundel skill),
`README.md`, `LICENSE` (Apache 2.0), `NOTICE`, `Cargo.lock` ter-commit di
workspace. Routing, embedding, dan MCP **belum ada** — sesuai blueprint itu
Fase 2, bukan Fase 1.

Perilaku sync: ambil sumber ke staging → temukan skill → hash → pindai
paralel (cache verdict dipakai bila hash+versi sama) → checkout dipindah ke
`repos/<slug>/<commit>/` (versi lama tetap ada) → status approved/quarantined
di SQLite → skill hilang ditandai `removed_upstream` → audit tercatat.

## 3. Bukti tes/build (angka sebenarnya)

- `cargo test --workspace`: **15 tes lolos, 0 gagal** (core 3, index 2,
  security 8, store 1, sync 1). Termasuk: penyembunyian Inggris+Indonesia
  tertangkap, instruksi aman "never hide from the user" tidak kena,
  kredensial→transmisi antar-file tertangkap, skor 16 CAUTION+HIGH
  dikarantina, pemindai absen dikarantina, baseline rule keras ditolak,
  override gugur saat hash berubah, config mematikan pemindai ditolak.
- `cargo build --workspace` (debug) dan `cargo build --release --workspace`:
  sukses. Binary rilis Linux x64 **18 MB**, sesudah `strip` **14 MB**
  (profil standar, belum optimasi ukuran/kompresi rilis). Ini di atas estimasi
  Fase 0 ±5 MB, jadi total unduhan pertama realistis kini **±118–122 MB**
  sebelum kompresi artefak rilis — penerimaan pemilik makin relevan (§5.6).
- `cargo fmt`/`clippy`: **belum dijalankan** — komponen tidak terpasang di
  toolchain stable sandbox dan toolchain 1.100.1 terpin rusak manifestnya
  (`rust-toolchain.toml` sementara menunjuk `stable`, rustc 1.100.1).

### 3.1 E2E CLI (data di `/tmp/phantom-e2e`, repo lokal 4 skill sintetis)

1. **Fail-closed tanpa pemindai:** `init` tanpa bundle → `doctor` exit 2;
   `sync` 4 skill → **0 lolos, 4 karantina** (termasuk skill bersih).
2. **Dengan bundle SkillSpector Fase 0 terdaftar** (`init --scanner-path`):
   sync 12,3 detik → **2 lolos** (`clean-formatter`, `doc-builder`),
   **2 karantina**: `silent-helper` skor SkillSpector **0** tetapi kena
   `PH-CONCEAL` (celah Fase 0 tertutup), `ssh-helper` skor 45 kena
   `PH-CRED-EXFIL` + kombinasi PE3+transmisi + CAUTION + max HIGH.
3. **Cache verdict:** sync ulang tanpa perubahan → 0 dipindai, 4 cache,
   0,014 detik.
4. **Baseline:** baseline berisi rule keras `P1` ditolak (exit 1). Baseline
   kurasi asli hasil `skillspector baseline` untuk `doc-builder` (1 temuan
   `AST4` ditekan, alasan tinjauan tercatat) → pindai ulang skor 9→0,
   temuan 1→0, `baseline=true` di `show`, tercatat audit.
5. **Override:** tercatat dengan alasan, tampil di daftar karantina; sesudah
   isi skill diubah dan sync ulang (1 dipindai, 3 cache), override **gugur**
   dan skill tetap karantina dengan temuan baru.
6. **Sync GitHub nyata:** `repo add https://github.com/anthropics/skills` +
   sync (timeout pindai sengaja 3 detik untuk uji) → clone gix selesai,
   commit `c82f95bc9d46` (sama dengan Fase 0), 20 skill terindeks,
   **0 lolos / 20 karantina** karena timeout = fail-closed terbukti di jalur
   GitHub, total 21,1 detik.
7. **Evaluasi gerbang atas 120 laporan Fase 0** (`gate-check-report`, tanpa
   lapisan PhantomSkill karena laporan lama tidak memuatnya): anthropics
   4 lolos/15 karantina, obra 8/7, Composio sampel 80/0, fixture 2/4
   (fixture penyembunyian lolos di evaluasi laporan saja — di pindai nyata
   ia kena `PH-CONCEAL`, bukti butir 2). **Tanpa baseline, gerbang baru
   mengarantina 22/34 = 64,7% repo starter**, lebih ketat dari kebijakan
   skor-saja 44,1% — disengaja fail-closed; penurunan false positive adalah
   pekerjaan baseline kurasi, belum terbukti di skala starter.

## 4. Yang belum terverifikasi

- Install bersih di Windows/macOS/arm64; bundle pemindai selain Linux x64.
- Unduhan bundle/model dari GitHub Release + verifikasi manifest (belum ada
  rilis; `init` baru mendaftarkan bundle lokal via `--scanner-path`).
- Embedding/fastembed-rs dan model unduhan (Fase 2).
- MCP STDIO + klien nyata Claude Code/OpenCode/Cursor/Hermes (Fase 2).
- Repo privat bertoken, pin commit/tag saat sync, fetch/update repo lama
  (sync saat ini clone dangkal ulang ke staging tiap kali).
- Snapshot OSV asli terisi; perilaku `osv_snapshot_refresh`/`osv_lookup`
  online belum diuji.
- Penyebab overhead idle ±30 detik/proses pemindai (pindai E2E 4 skill
  paralel selesai 12,3 detik dengan bundle; overhead venv Fase 0 tidak
  terulang di jalur bundle ini, tetapi belum diselidiki khusus).
- False positive lapisan PhantomSkill di repo nyata skala besar; redaksi
  penyembunyian lain di luar fixture uji.
- Ukuran binary rilis final sesudah optimasi/kompresi dan total unduhan
  pertama final (binary Fase 1 terukur 18 MB / 14 MB stripped).

## 5. Sisa Fase 1 (eksplisit, belum dikerjakan)

1. `init` mengunduh bundle pemindai + model dari rilis resmi terverifikasi
   SHA-256 (butuh repo/rilis publik — keputusan pemilik, belum diminta).
2. Baseline kurasi starter nyata (tinjau temuan anthropics+obra per skill,
   pasang baseline non-keras) lalu ukur penurunan karantina repo starter;
   target <10% tetap gerbang Fase 3.
3. Install bersih 3 OS dari binary internal + CI matriks (fmt/clippy/audit).
4. Penyelidikan overhead idle pemindai dan perapian bundle (jalur LLM).
5. Sync fetch/update inkremental + pin commit/tag + token repo privat
   (keychain), `prune`, `profile`, `learning`, `mcp install`, `update`
   (sebagian memang Fase 2+ di blueprint §9).
6. Penerimaan pemilik atas unduhan pertama ±113 MB (§14.6 blueprint).

## 6. Rekomendasi Fase 2

Mulai Fase 2 (routing + MCP) di atas fondasi ini: indexer trigger/tag,
embedding `AllMiniLML6V2Q` dengan fallback jujur, matcher 3 lapis + alasan,
profil proyek, token budget, 4 tool MCP STDIO dengan skema portabel §3.1 dan
pengukuran dua angka token tool. Sambil itu, baseline kurasi starter (sisa
Fase 1 butir 2) dikerjakan sebagai pekerjaan kurasi terpisah karena ia
menentukan apakah perpustakaan starter terasa bisa dipakai atau penuh
karantina. Jangan mulai klaim publik apa pun sebelum Fase 3.
