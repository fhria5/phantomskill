# PhantomSkill — Laporan Fase 0 (Validasi Asumsi)

Tanggal: 12 Desember 2026 (WITA). Acuan: `BLUEPRINT-TEKNIS.md` §11 Fase 0.
Semua angka hasil pengukuran nyata di sandbox Linux x64 (Python 3.12.3, Rust
cargo 1.100.1 di `~/.cargo/bin`), kecuali ditandai *(estimasi)* atau
*(belum terverifikasi)*. Ambang gerbang tidak digeser sesudah melihat hasil.
Detail tiap spike: `fase0/spike1-bundle.md`, `spike2-skor.md`,
`spike3-embedding.md`, `spike4-mcp-git.md`; data mentah di `fase0/spike*/`.

## Verdict keseluruhan: CONDITIONAL GO

Tiga dari empat asumsi terbukti jalan (bundle pemindai, embedding, MCP+git).
Satu asumsi **gagal**: kebijakan gerbang "skor SkillSpector `--no-llm`
sendirian, LOW = lolos, MEDIUM+ = karantina" adalah **NO-GO apa adanya** —
satu fixture berbahaya lolos skor 0 dan false positive kasar 44,1% melawan
target <10%. Ini bukan NO-GO produk; jalur perbaikannya konkret (§5). Sesuai
aturan blueprint §11, **Fase 1 tidak mulai sebelum blueprint direvisi** untuk
desain gerbang. Syarat lain yang tercatat per spike di bawah.

## 1. Verdict per gerbang

| Gerbang blueprint §11 | Hasil | Verdict |
|---|---|---|
| Bundle jalan tanpa Python terpasang di mesin bersih | Linux x64 terbukti (simulasi `env -i`, strace 0 sentuhan Python sistem); Windows/macOS/arm64 belum terverifikasi | CONDITIONAL GO |
| Pindai JSON terparse stabil | Struktur stabil, exit code 0/1/2 konsisten di 120+ pindai | GO |
| Nol skill uji berbahaya lolos pita LOW | 1 dari 5 fixture berbahaya skor **0 LOW** (penyembunyian dari user) | **NO-GO** |
| Ukuran total unduhan pertama terukur & diterima pemilik | Terukur ±113 MB *(estimasi komposisi, §3)*; penerimaan pemilik belum diminta | CONDITIONAL GO |
| MCP tool terpanggil klien nyata | 2 klien nyata (Python SDK `mcp` 2.3.0, MCP Inspector 2.19.0); Claude Code belum terverifikasi | CONDITIONAL GO |

Per spike: Spike 1 bundle CONDITIONAL GO · Spike 2 skor NO-GO (desain
gerbang) · Spike 3 embedding CONDITIONAL GO (`AllMiniLML6V2Q` default) ·
Spike 4 MCP+git CONDITIONAL GO.

## 2. Angka kunci terukur

### Bundle pemindai (Spike 1)
- SkillSpector **v2.13.9** terpin, dibekukan PyInstaller 6.22.3 **onedir**
  (onefile mengekstrak ±173 MiB tiap run — ditolak). `--collect-data` wajib
  untuk aturan YARA + registry provider.
- Ukuran: **172,6 MiB terekstrak, tar.gz 80,2 MiB** — di atas estimasi
  blueprint 60–150 MB. Komponen terbesar botocore/zstandard/numpy (jalur
  LLM); perapian belum terverifikasi.
- Waktu scan per skill ±5,6–6,0 dtk hangat (bundle, skill kecil); dingin
  10,5–14,2 dtk. Catatan Spike 2: pindai via venv menunjukkan overhead idle
  ±30 dtk/proses yang belum terdiagnosis pada skill kecil (29–43 dtk wall,
  CPU ±4 dtk) dan ekor lambat skill besar (`claude-api` 268 dtk sendirian,
  timeout 300 dtk saat paralel). Anggaran waktu pindai wajib masuk blueprint.
- **OSV bisa dimatikan tuntas** tanpa patch: `SKILLSPECTOR_OSV_DB_PATH=<folder
  snapshot lokal>` (folder kosong cukup). Bukti strace + proxy dirusak:
  mode bawaan 1× connect, mode mati **0 connect**, hasil SC4 identik dari
  fallback statis. Harga jujur: SC4 offline = fallback, bukan cek CVE penuh;
  laporan menandai `osv_lookup:{source:"local",snapshots:[]}` dan cakupan
  `partial/degraded`.
- Temuan kalibrasi: skill berdependensi rentan skor 16/LOW tapi
  `recommendation: CAUTION`, `max_issue_severity: HIGH`, exit 0 — lolos
  kebijakan skor-saja. Gerbang tidak boleh hanya membaca skor total.

### Distribusi skor (Spike 2)
Dipindai 114 skill repo publik + 6 fixture, SkillSpector 2.13.9 `--no-llm`,
OSV lokal kosong (120/120 laporan membuktikan).

| Repo | n | LOW | MEDIUM | HIGH | CRITICAL | Median | MEDIUM+ |
|---|---|---|---|---|---|---|---|
| anthropics/skills | 19 | 10 | 4 | 0 | 5 | 17 | 47,4% |
| obra/superpowers | 15 | 9 | 3 | 2 | 1 | 11 | 40,0% |
| ComposioHQ sampel 80/864 | 80 | 80 | 0 | 0 | 0 | 0 | 0% (tidak representatif: skill deklaratif tanpa script) |

Fixture berbahaya sintetis: injection+exfil **100**, curl|bash **93**,
baca `~/.ssh` kirim keluar **45 MEDIUM** (tidak mencapai HIGH),
penyembunyian dari user **0 LOW — lolos**, typosquat **30** (4/4 tertangkap),
kontrol bersih 0.

False positive kasar repo starter 15/34 = **44,1%** vs target Fase 3 <10%;
karantina CRITICAL-saja pun masih menahan 26,3% anthropics. Pemicu dominan
bukan pola jahat: `AE1` artefak tak teranalisis, `AST4` subprocess sah,
`E1` transmisi eksternal terdokumentasi, `LP3` tanpa deklarasi tool.
Disebut kasar: belum ada audit manual per temuan, dan dua repo ini kaya
script/meta-skill.

### Embedding (Spike 3)
Proksi pengukuran Python/ONNX langsung (fastembed Python 0.9.1 tidak punya
varian Q; divalidasi kosinus 1,000000 vs fastembed untuk model penuh).
fastembed-rs belum diukur.

- Ukuran unduhan: **Q 23,69 MB** vs penuh **91,10 MB**.
- Embed 1.000 deskripsi: Q ±11,4 dtk vs penuh ±24,5 dtk (A/B; CPU sandbox
  terbebani spike lain — batas atas kasar). Cold load Q 0,4–0,5 dtk;
  embed 1 tugas 4,1–4,5 ms.
- Kualitas lapis embedding saja (40 tugas berlabel tangan, korpus 859):
  Q top-1 **70,0%** / top-3 **85,0%**; penuh 70,0% / 80,0%. Kuantisasi tidak
  menurunkan kualitas. Ini bukan matcher 3 lapis; target Fase 3 top-1 ≥80%
  berlaku untuk matcher penuh.
- **Tugas Bahasa Indonesia (12/40): top-1 41,7%** kedua model (Inggris
  82,1%), termasuk kegagalan katastrofik (peringkat 385, 776/859). Batas
  bahasa, bukan kuantisasi. Trigger+keyword wajib memikul tugas non-Inggris;
  Fase 3 mengukur subset Indonesia eksplisit; model multilingual kandidat
  pasca-MVP (belum diukur).

### MCP + git (Spike 4)
- Server STDIO **rmcp 3.13.0 asli**, 4 tool kontrak §3
  (`phantom_route/load/search/status`), binary MCP saja 4,7 MB.
- Klien nyata: Python SDK `mcp` **2.3.0** (handshake protokol 2025-11-25,
  tools/list, 4 call, 4 error case) dan MCP Inspector **2.19.0**
  (`--strict` 0 error/0 warning sesudah perbaikan skema). Claude Code tidak
  ada di sandbox — belum terverifikasi.
- Deskripsi 4 tool saja ±86 token (target <400 lulus jauh), tetapi definisi
  penuh `tools/list` termasuk skema ±493 token — skema ±80% biayanya.
  Anggaran §3.1 harus didefinisikan eksplisit.
- Temuan portabilitas: `Option<T>` schemars menghasilkan
  `"type":["integer","null"]` → 6 warning Inspector; diperbaiki extend type
  → 0 warning. Kontrak perlu aturan skema portabel.
- **gix 0.78.0** clone shallow depth-1 anthropics/skills 17,4 dtk, 16,9 MB,
  worktree identik `git clone --depth 1`. Keputusan §6.2 tidak berubah.
  Repo privat bertoken belum terverifikasi (tidak ada token; tidak diminta).

## 3. Ukuran unduhan pertama *(estimasi komposisi dari angka terukur)*

| Komponen | Ukuran |
|---|---|
| Bundle pemindai tar.gz | 80,2 MiB (84.086.101 B) |
| Model embedding Q | 23,69 MB (23.685.172 B) |
| Binary PhantomSkill | ±5 MB *(estimasi dari binary MCP spike 4,7 MB; binary produk gabungan belum ada)* |
| **Total** | **±113 MB** |

Di atas kesan "ringan"; klaim publik harus menyebut angka ini apa adanya
(blueprint §13.6). Perapian bundle (buang jalur LLM: botocore dkk.) adalah
peluang pengecilan terbesar, belum terverifikasi. Penerimaan pemilik atas
total ini adalah gerbang yang belum ditutup.

## 4. Temuan yang memaksa revisi blueprint sebelum Fase 1

1. **Lapisan aturan PhantomSkill sendiri** untuk celah terukur: frasa
   penyembunyian/penipuan terhadap user (Inggris + Indonesia), dan kombinasi
   akses kredensial + transmisi keluar sebagai karantina wajib kategori.
   SkillSpector tetap gerbang utama.
2. **Karantina berbasis kategori temuan, bukan skor total saja** — termasuk
   membaca `recommendation`/`max_issue_severity` (kasus skor 16 CAUTION).
   Skor total untuk pita peringatan; ambang final dari data Fase 3.
3. **Baseline/suppression repo kurasi terpin** (`--baseline` SkillSpector):
   starter pack tertinjau manusia membawa baseline temuan diterima, tercatat
   audit. Tanpa ini target false positive <10% tidak realistis (44,1% kasar).
4. **OSV offline jujur:** `SKILLSPECTOR_OSV_DB_PATH` selalu diset; putuskan
   bundel snapshot OSV disegarkan saat sync vs fallback statis bertanda
   "SC4 tidak lengkap". Jangan klaim cek CVE penuh saat offline.
5. **Anggaran waktu pindai:** paralel + cache hash + timeout per skill
   fail-closed (karantina-belum-terpindai); selidiki overhead idle
   ±30 dtk/proses sebelum mengunci UX sync pertama. Ekstrapolasi kasar
   sync 864 skill ≈1 jam dengan 8 worker sebelum cache bekerja.
6. **Anggaran token tool MCP didefinisikan eksplisit** (deskripsi vs definisi
   penuh) + aturan skema portabel (hindari type-array, strip kunci verbose,
   hindari `outputSchema`).
7. **Pin dependensi bundle dari lockfile** di CI (spike memakai resolve pip
   terbaru, bukan `uv.lock` — reproduksibilitas belum terbukti).
8. Target Fase 3 dipertahankan; metode false positive diperjelas: diukur
   sesudah baseline kurasi + kebijakan kategori, repo starter sama, agar
   perbandingan dengan 44,1% tetap jujur.

## 5. Belum terverifikasi (sisa jujur)

- Bundle di Windows, macOS, Linux arm64, distro glibc tua (PyInstaller tidak
  cross-compile; wajib CI per target). "Mesin bersih" baru simulasi sandbox.
- Claude Code / OpenCode / Cursor / Hermes sebagai klien MCP; protokol MCP
  2026-07-28; repo privat bertoken; fetch/update repo lama + pin.
- fastembed-rs nyata (ukuran, kecepatan) — spike ini proksi Python/ONNX;
  waktu embed di mesin tenang; model multilingual.
- Penyebab overhead idle ±30 dtk/proses pindai; perapian bundle tanpa jalur
  LLM; snapshot OSV asli terisi (SC4 penuh).
- Redaksi lain fixture penyembunyian (Indonesia, eufemisme) — apakah juga
  lolos; audit manual kebenaran temuan repo starter.
- Ukuran binary produk gabungan dan total unduhan pertama final; penerimaan
  pemilik atas ±113 MB.

## 6. Rekomendasi langkah berikut

Revisi blueprint §3.1, §6, §10.2, §11 Fase 1 sesuai §4 laporan ini, lalu
Fase 1 (fondasi) dengan gerbang tambahannya: lapisan aturan sendiri menangkap
fixture penyembunyian + kombinasi kredensial→transmisi, dan baseline kurasi
membawa false positive repo starter turun terukur. Verdict Fase 0 ini
CONDITIONAL GO: lanjut, dengan syarat revisi itu — bukan lanjut apa adanya.
