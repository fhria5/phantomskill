# PhantomSkill Fase 4 — Persiapan rilis MVP

Tanggal: 12 Desember 2026. Perintah user 17:09 WITA: "Gas Fase 4 rilis
MVP", dengan batas keras: **tidak ada push GitHub, repo publik, rilis,
atau deploy** di fase ini. Fase 4 menyiapkan semuanya sampai siap rilis
dan membuktikan paketnya; publikasi adalah langkah user berikutnya.

Verdict: **siap publikasi bersyarat** — paket Linux x64 terbukti ujung ke
ujung dari folder kosong, CI 5 target terpasang tetapi belum pernah
jalan (belum ada repo), 4 target lain belum terbukti. Klaim publik tetap
dibatasi daftar Fase 3.

## Artefak rilis

Target blueprint: Linux x64/arm64, macOS arm64/x64, Windows x64.
Yang terbukti lokal hanya Linux x64 (`dist/`, total 74.602.936 byte =
74,6 MB, diterima user 16:29 WITA):

| Paket | Byte | SHA-256 |
|---|---:|---|
| phantomskill-linux-x64.xz | 5.716.052 | `69ce713d15fdaf12fb72deed6a88a2c686474be74aa4cc931595a6ad2dc1122b` |
| phantomskill-scanner-2.13.9-linux-x64.tar.xz | 43.316.772 | `9a5d90246ac5982e0019806bbf176ebfdc4104b442d77bf90e9713a68a89bb85` |
| phantomskill-model-all-MiniLM-L6-v2-quantized-linux-x64.tar.xz | 25.570.112 | `3be44d4b3266ad8720d2bda941757559fd3e3facd149cedc89a4a74256c9d55b` |
| manifest.json | 850 | `24dbd33298e5d923eb3081fc98f6bb66e610bdf556453969197e69c10df0d5e8` |

Skrip paket diperluas (`scripts/package-dist.sh`): menerima binary,
memvalidasi 5 target, Windows = binary `.zip` berisi `phantomskill.exe`
(scanner/model tetap `.tar.xz` yang dibaca `init`), manifest digabung
antar-target + `SHA256SUMS`, deterministik via Python (tidak bergantung
tar/xz GNU), gagal keras bila masukan hilang/salah nama. Uji lokal
skrip baru ke folder sementara: total 74.501.972 byte, `sha256sum -c`
3/3 OK, binary hasil ekstrak identik, perampingan bundle terbukti
(0 entri boto3/botocore/numpy), uji sintetis Windows + gabung manifest
lolos. `dist/` resmi tidak ditimpa uji ini.

## CI (.github/workflows/)

- `ci.yml`: push `main` + PR, `contents: read`; fmt, clippy
  `-D warnings`, test matriks Ubuntu/macOS/Windows, cargo audit,
  cargo deny lisensi (`deny.toml`, allowlist permisif; GPL/AGPL/LGPL
  tidak diizinkan).
- `release.yml`: tag `v*` (+ workflow_dispatch uji kering), **artefak
  saja, tanpa GitHub Release otomatis** — publikasi manual pemilik.
  Matriks 5 target dengan runner per OS; per target: build binary,
  clone SkillSpector commit terpin
  `9af01233e8f77a83c230829787e243e56d5c24e7`, verifikasi versi 2.13.9 +
  `uv.lock`, `uv sync --frozen --no-dev`, bundle PyInstaller onedir per
  OS + lisensi/NOTICE upstream, model Xenova/all-MiniLM-L6-v2 dengan
  SHA-256 per file terpin dari pengukuran Fase 0, ONNX Runtime 1.32.0
  dari wheel terverifikasi checksum, kemas via `package-dist.sh`.
  Job agregasi menggabung manifest 5 target, menuntut tepat 15 paket,
  memverifikasi checksum+ukuran, menulis `manifest.json` + `SHA256SUMS`.

Belum terbukti (hanya bisa di CI): build 4 target lain, bundle
PyInstaller per OS (termasuk false-positive antivirus Windows dan
notarization macOS), audit/deny terhadap dependensi nyata, test
macOS/Windows, ketersediaan runner `ubuntu-24.04-arm`/`macos-13`,
wheel ONNX Runtime untuk linux-arm64/macos-x64.

TODO-verify yang sengaja gagal tertutup sampai diisi manual:
checksum ONNX Runtime 4 target selain linux-x64; pin transitif
PyInstaller per OS (PyInstaller tidak ada di `uv.lock` upstream;
versi langsung dipin dari freeze Fase 0); pin transitif
huggingface-hub. Sampai itu diisi dari unduhan pertama terverifikasi,
release build target terkait berhenti — disengaja.

## Uji asap bersih (Linux x64, folder kosong)

Artefak: `fase4-smoke/` (CATATAN.md, smoke-results.json, run.log).
Sync GitHub nyata (anthropics@c82f95bc, obra@522986da — obra sudah
bergerak dari commit terpin Fase 3 `22f0b463`, karena starter sync
mengikuti `main`, bukan pin; lihat catatan di bawah).

| Tahap | Waktu |
|---|---:|
| Verifikasi SHA-256+ukuran 3 paket vs manifest | 0,41 dtk, semua cocok |
| Checksum scanner salah → init gagal, tidak ada yang terekstrak | exit 1, 0,21 dtk (fail-closed terbukti) |
| Install alat: ekstrak binary + init scanner/model + doctor hijau | **7,28 dtk** |
| Sync starter pertama, 35 skill pindai penuh | 652,44 dtk |
| Pasang 15 baseline kurasi + sync ulang (15 pindai ulang, 20 cached) | 180,92 dtk |
| Index | 1,04 dtk |
| Route ID pertama benar (kasir → frontend-design, 0,962) | 0,61 dtk |
| **Total sampai route pertama benar** | **842,29 dtk = 14,0 menit** |

Klaim "<10 menit": install alat saja lulus jauh; sync pertama saja
gagal (652 > 600 dtk); total gagal, bahkan tanpa tahap baseline
(±661 dtk). Unduhan 74,6 MB belum dihitung. **Klaim install <10 menit
tetap tidak boleh dipakai**; README/INSTALL menyebut perkiraan waktu
sync apa adanya (±20 dtk/skill).

Hasil gerbang uji asap: sebelum baseline 17 approved/18 karantina,
sesudah baseline **26/9** (Fase 3 pada commit terpin: 27/8 — beda
karena obra bergerak; angka lama jangan dipakai untuk starter hari
ini). Karantina akhir: claude-api, docx, mcp-builder, pptx,
skill-creator, xlsx, brainstorming, subagent-driven-development,
systematic-debugging. Route EN (PDF → pdf, 0,992) benar. MCP STDIO
(JSON-RPC manual; SDK Python tidak terpasang di sandbox uji ini —
bukti SDK tetap dari Fase 2/3): tools/list 4 tool, route benar, load
skill approved berhasil, load claude-api karantina ditolak 0 token,
status 26/9. Fixture berbahaya tetap karantina (suspicious-skill:
PH-CONCEAL + PH-CRED-EXFIL + P1 + SC2, skor 70); fixture bersih lolos
skor 0. `cargo test --workspace`: **31/31 lolos**.

Catatan starter tidak terpin: `init --profile developer` mendaftarkan
repo starter di `main`. Baseline kurasi terikat content_hash commit
terpin, jadi saat upstream bergerak sebagian baseline kedaluwarsa dan
angka approved berubah (27/8 → 26/9 di uji ini). Itu perilaku
fail-closed yang benar, tetapi untuk rilis publik pertimbangkan pin
commit starter di rilis berikutnya; belum diubah di fase ini.

## False positive starter dan timeout claude-api

Gerbang **tidak dilonggarkan**. Karantina starter 23,5% pada commit
terpin Fase 3 (8/34) didokumentasikan jujur di README Inggris, beserta
jalan override manusia. Target <10% tetap tidak tercapai dan mustahil
tanpa melonggarkan aturan keras (lantai 20,6%).

claude-api diinvestigasi: 117 file (111 markdown), 2,71 MB, ±30.119
baris, file terbesar 399 KB. Pindai manual sendirian di luar gerbang
selesai **304,37 dtk** (CPU 99,3% satu inti) — penyebabnya volume teks
markdown melawan analyzer regex satu inti, bukan ukuran total.
Hasil selesai pun risk 100 / DO_NOT_INSTALL / 207 issue, jadi tetap
karantina. **Keputusan: anggaran pindai tetap 300 dtk**; menaikkan
hanya menambah waktu sync demi vonis yang sama. Timeout adaptif hanya
layak bila ada skill besar sah terbukti lolos di atas 300 dtk (Fase 0:
268 dtk, masih di bawah).

## Dokumentasi rilis

- `README.md` ditulis ulang bahasa Inggris (pasar asing): hasil terukur
  Fase 3 saja (top-1 85% korpus 239/47 tugas, hemat ±70% skala 239,
  0 bocor uji karantina, unduhan 74,6 MB), install lewat agen + manual,
  konfigurasi MCP klien umum (JSON generik, Claude Code, Cursor,
  OpenCode), batas jujur termasuk karantina starter 23,5% dan OSV
  offline. Tanpa klaim false positive <10%, install <10 menit,
  keamanan mutlak, atau "ringan" berlebihan. `mcp install`/`update`
  blueprint belum terimplementasi dan tidak diklaim.
- `INSTALL.md` (Inggris, untuk agen): langkah persis, tampilkan +
  tunggu persetujuan, hanya perintah terdaftar, verifikasi SHA-256
  sebelum jalan, berhenti bila mismatch, tanpa kredensial, peringatan
  waktu sync pertama, uji asap + laporan ringkasan.
- `AGENTS.md` menunjuk INSTALL.md + aturan gerbang untuk kontributor.
- `LICENSE` Apache 2.0, `NOTICE` atribusi SkillSpector, starter repos
  sebagai daftar alamat saja. `.gitignore` mengecualikan artefak
  pengukuran fase (fase0 1,1 GB, fase3 230 MB, target, dist) dari repo
  publik; laporan ringkasnya tetap di `docs/`.

## Yang belum terbukti

1. CI belum pernah jalan (belum ada repo): 4 target lain, bundle per
   OS, audit/deny, test macOS/Windows.
2. Uji asap mesin bersih macOS/Windows (gerbang blueprint 3 OS).
3. Klien MCP nyata selain Python SDK/JSON-RPC manual (Claude Code,
   OpenCode, Cursor, Hermes) sampai panggilan tool terbukti.
4. Install lewat agen oleh orang baru; klaim <10 menit tetap dilarang
   (total terukur 14,0 menit di Linux x64, belum termasuk unduhan).
5. Checksum ONNX Runtime 4 target + pin transitif PyInstaller per OS
   (TODO-verify di release.yml, gagal tertutup sampai diisi).
6. Starter belum terpin commit; angka approved starter bisa berubah
   mengikuti upstream.

## Langkah publikasi untuk user (belum dijalankan)

1. Buat repo publik GitHub (nama disarankan `phantomskill`), tanpa
   README/lisensi bawaan GitHub (sudah ada di lokal).
2. Di `~/workspace/skill-router`: `git init`, cek `git status` —
   pastikan `fase0/ fase2/ fase3/ fase4-smoke/ target/ dist/` tidak
   ikut (sudah di `.gitignore`), commit pertama, tambah remote, push
   `main`. CI `ci.yml` akan jalan; perbaiki bila ada yang merah
   (fmt/clippy/audit/deny/test 3 OS belum terbukti).
3. Isi TODO-verify release.yml dari unduhan pertama terverifikasi
   (checksum ONNX Runtime 4 target), commit.
4. Tag `v0.1.0`, push tag. `release.yml` membangun 5 target dan
   mengunggah artefak saja (bukan Release otomatis). Unduh artefak
   `phantomskill-release-all`, verifikasi `manifest.json` +
   `SHA256SUMS` (15 paket), uji asap minimal satu paket non-Linux bila
   ada mesinnya.
5. Buat GitHub Release `v0.1.0` manual dari artefak terverifikasi itu,
   lampirkan 15 paket + `manifest.json` + `SHA256SUMS`, catatan rilis
   memakai klaim yang boleh menurut Fase 3 saja.
6. Sesudah rilis: uji install lewat link repo ke agen (orang baru),
   catat waktunya; baru pertimbangkan klaim waktu install.

Tidak ada push GitHub, repo publik, rilis, atau deploy di fase ini.
CV ATS tidak disentuh.

## Pembaruan publikasi (12 Des 2026)

Repo publik https://github.com/fhria5/phantomskill ter-push 63/63 file
termasuk `.github/workflows/ci.yml` dan `release.yml` (scope `workflow`
token pemilik aktif setelah Update token). CI pertama (run 48963984215)
merah: fmt, cargo audit (RUSTSEC-2026-0459 libsqlite3-sys/SQLite +
izin checks), cargo deny (CDLA-Permissive-2.0 webpki-root-certs belum
diizinkan); test Ubuntu/macOS/Windows hijau. Perbaikan 2 putaran:
rustfmt seluruh workspace, clippy, rusqlite 0.32→0.41
(libsqlite3-sys 0.39.1), izin CDLA-Permissive-2.0 di deny.toml,
`checks: write` job audit, alias tipe ScanRiskMap. CI run 48965608756
(commit d468796) **hijau semua job**: fmt+clippy, test 3 OS, cargo
audit, cargo deny. Tag `v0.1.0`/GitHub Release/artefak rilis belum
dijalankan; checksum ONNX Runtime 4 target masih TODO-verify.

## Rilis v0.1.0 (12 Des 2026 malam)

Keputusan pemilik 19:11 WITA: **buang target Mac Intel, rilis 4
target** (Linux x64/arm64, macOS arm64, Windows x64). ONNX Runtime
1.32.0 tidak punya wheel/aset Mac Intel. Checksum ORT linux-arm64,
macos-arm64, windows-x64 diverifikasi ulang dari wheel cp312 resmi
PyPI (hash wheel cocok metadata PyPI, hash lib di dalam wheel cocok
pin di release.yml; linux-x64 juga cocok).

CI hijau (run 48967415371). Tag `v0.1.0` pertama (run 48967728879)
gagal: runner `macos-14` cancelled seketika (label pensiun) dan
bundle Windows gagal karena `command -v python` di Git Bash memberi
path tanpa `.exe` yang ditolak uv. Perbaikan satu putaran:
`macos-latest`, resolusi `python.exe`. CI hijau lagi (48968629955),
tag dibuat ulang ke commit perbaikan (belum ada Release saat itu).

Workflow rilis run 48968884544 **hijau semua**: build 4 target +
agregasi manifest. Artefak `phantomskill-release-all` diunduh dan
diverifikasi lokal: 12/12 paket `sha256sum -c` OK.

| Target | Total 3 paket (byte) |
|---|---:|
| linux-x64 | 78.779.996 |
| linux-arm64 | 72.737.936 |
| macos-arm64 | 58.865.452 |
| windows-x64 | 62.390.405 |

Catatan jujur ukuran: total Linux x64 artefak CI 78,8 MB, lebih besar
dari 74,6 MB paket lokal Fase 4 (bundle pemindai CI 47,4 MB vs lokal
43,3 MB). README/INSTALL diluruskan ke 59-79 MB per platform.

Uji asap paket rilis Linux x64 dari artefak: binary `phantomskill
0.1.0`, init dengan checksum manifest 7,1 dtk, doctor hijau (pemindai
hash cocok, gerbang gate-1.1.1), route sebelum sync menjawab
`no_match` dengan benar (belum ada skill). Sync penuh tidak diulang
di uji ini (sudah terbukti Fase 4, ±14 menit).

GitHub Release v0.1.0 dibuat dengan catatan rilis Inggris (klaim
Fase 3 saja, Mac Intel tidak didukung disebut). Unggah aset lewat
workflow manual `publish-assets.yml` karena token konektor lokal
hanya terdaftar untuk api.github.com sedangkan unggah aset memakai
uploads.github.com (401 terbukti).

Sisa jujur: uji asap mesin bersih macOS/Windows/Linux arm64 belum
dilakukan (hanya build CI + uji asap bundle pemindai di runner);
klien MCP nyata selain Python SDK belum terbukti; install lewat agen
orang baru belum diuji; starter belum terpin commit.
