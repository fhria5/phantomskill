# PhantomSkill Fase 2 — Routing + MCP STDIO

Tanggal: 12 Desember 2026. Perintah user: "Gas Fase 2 routing + MCP" 13:14 WITA.
Verdict: **CONDITIONAL GO** — routing + MCP terbukti jalan ujung ke ujung
dengan klien MCP nyata; syarat sebelum Fase 3/klaim publik di bagian Sisa.

## Yang dibangun

Tiga crate baru di workspace Rust (total 9 crate, satu binary `phantomskill`):

- `phantom-route` — matcher tiga lapis: aturan pemicu (trigger eksplisit,
  frasa nama, frasa "use when/for" dari deskripsi, tag), embedding cosine
  terkalibrasi, kata kunci berbobot (nama 3×, tag 2×, deskripsi 1×).
  Kamus jembatan kosakata teknis Indonesia→Inggris untuk lapis
  pemicu/kata kunci dan teks embedding tugas. Skor keyakinan, maks 3 skill,
  token budget adaptif default 6.000 (margin aman 10% → efektif 5.400),
  pendamping hanya skor ≥0,50 dan muat budget, konflik tag kategori sama
  ditahan, tie-breaking deterministik, alasan dari komponen yang menyumbang.
  Status `selected` / `suggestions` / `no_match` — tidak ada skill dipaksakan.
  Profil proyek dari file penanda (+ override `.phantomskill.toml`),
  local learning terbatas ±0,05 dengan decay, bisa dimatikan/dihapus.
- `phantom-embed` — FastEmbed `AllMiniLML6V2Q` (384 dim, model quantized
  23,69 MB) dari file lokal terdaftar, tanpa unduhan diam-diam.
  `init --model-path <folder>` mendaftarkan model + pustaka ONNX Runtime,
  mencatat SHA-256 gabungan. Tanpa model: routing trigger+keyword saja,
  respons menandai `embedding: unavailable`. Vektor BLOB f32 di SQLite,
  hanya skill lolos gerbang yang diindeks, routing offline.
- `phantom-mcp` — server MCP STDIO (rmcp 3.13.0) 4 tool sesuai blueprint:
  `phantom_route` (metadata + alasan), `phantom_load` (isi 1–3 skill dalam
  budget, error per id, karantina ditolak), `phantom_search` (metadata),
  `phantom_status`. Tidak ada tool sync/override/config — agen tidak bisa
  meng-override karantina. Skema portabel (tanpa type-array null, kunci
  verbose di-strip). Lapisan layanan bersama CLI+MCP (`PhantomService`):
  kandidat routable hanya `approved` atau karantina dengan override manusia
  aktif; isi skill diverifikasi hash sebelum dimuat.

CLI baru: `route`, `search`, `index`, `profile show|clear`,
`learning show|clear|off|on`, `mcp serve`, `init --model-path`. Semua
`--json`. `doctor` melaporkan status embedding/model.

Kalibrasi yang menyimpang dari angka awal blueprint (dicatat jujur):
rata-rata berbobot 0,45/0,40/0,15 mengencerkan satu lapis kuat sampai di
bawah ambang — tugas Inggris "landing page UI typography" menghasilkan
`no_match` padahal embedding kuat. Diganti noisy-OR antar-lapis dengan urutan
bobot yang sama (pemicu 0,90, embedding 0,85, kata kunci 0,50; tanpa
embedding 0,90/0,60). Sesudah itu tugas yang sama `selected`
frontend-design skor 0,56; tugas resep rendang tetap `no_match`.

## Bukti E2E (run nyata 12 Des 2026)

Data dir bersih, pemindai bundle SkillSpector lokal, model lokal terdaftar
(SHA-256 `fa30a897…1716`), repo starter dari clone terpin Fase 0
(anthropics/skills + obra/superpowers):

1. `sync` pertama: 35 skill terindeks (20 anthropics termasuk
   `template-skill`, 15 obra), 17 approved / 18 karantina, 9m55.
2. 15 baseline kurasi starter dipasang, `sync` ulang: 27 approved
   (26 starter + template) / 8 karantina — cocok angka pemindai-tuntas
   26/34. Karantina: claude-api, docx, mcp-builder, pptx, skill-creator,
   xlsx, brainstorming, systematic-debugging.
3. `index`: 27 skill terindeks, 27 embedding baru, 1,6 detik.
4. Route CLI Indonesia "Bikin tampilan halaman utama aplikasi kasir yang
   khas, tipografinya kuat, jangan generik" → `selected` frontend-design
   (0,96) + web-artifacts-builder (0,74), canvas-design/webapp-testing
   ditahan konflik. Route Inggris landing kopi → frontend-design (0,56).
   "resep rendang sapi yang empuk" → `no_match`.

## Bukti MCP nyata

- Klien resmi Python SDK `mcp` 2.3.0 (`fase2/mcp_client_test.py`,
  transkrip `fase2/mcp-transcript.json`): initialize protokol 2025-11-25,
  `tools/list` 4 tool, route ID+EN benar, `phantom_load` mengembalikan isi
  frontend-design 9.075 karakter, id tak dikenal = error per id,
  `brainstorming` (karantina) ditolak "skill is quarantined and cannot be
  loaded", search "aksesibilitas tampilan" mengembalikan skill tampilan,
  status 27 approved / 8 karantina / embedding available. Tool
  `phantom_sync` dan `phantom_override` tidak ada (tool not found);
  argumen tipe salah dan tugas kosong ditolak.
- MCP Inspector `--strict`: `tools/list` exit 0 tanpa error/warning
  (`fase2/inspector-tools-list.json`), `tools/call phantom_route` tugas
  kasir → frontend-design terpilih (`fase2/inspector-call-route.json`).
- Claude Code/OpenCode/Cursor/Hermes sebagai klien belum diuji (tidak ada di
  sandbox); gerbang blueprint itu belum terpenuhi.

## Angka routing awal (korpus starter, bukan skala Fase 3)

Evaluasi `fase2/eval_route.py` memakai subset tugas Fase 0 yang targetnya
repo starter (26 tugas; hasil `fase2/eval-results.json`):

| Kelompok | n | top-1 | top-3 |
|---|---|---|---|
| Semua usable (target approved) | 16 | 14/16 = 87,5% | 15/16 = 93,8% |
| Inggris | 12 | 11/12 = 91,7% | 11/12 = 91,7% |
| Indonesia | 4 | 3/4 = 75,0% | 4/4 = 100% |

- 10 tugas targetnya skill karantina: target tidak pernah bocor ke hasil
  (0/10), router memilih skill approved lain atau `no_match`.
- Miss: doc-coauthoring kalah dari writing-plans (EN); writing-plans
  peringkat 3 di tugas Indonesia (status `suggestions`, benar di usul).
- Sampel kecil (16 usable, 4 Indonesia) — angka awal, bukan bukti target
  Fase 3 top-1 ≥80%. Bahasa Indonesia terbantu kamus jembatan + pemicu,
  jauh di atas 41,7% embedding saja Fase 0, tapi n=4 terlalu kecil untuk
  klaim.

## Angka token (estimasi karakter/4, bukan tokenizer model)

- Deskripsi 4 tool MCP saja: 309 karakter ≈ **78 token** (target <400 ✓).
- Definisi penuh `tools/list` termasuk skema: 1.505 karakter ≈ **377 token**
  (target <600 ✓). Klaim hemat memakai angka penuh ini.
- Semua deskripsi 27 skill approved: ≈1.473 token. Isi semua skill approved:
  ≈53.416 token. Route+load tugas kasir memuat ≈2.943 token isi.
- Jujur skala starter: definisi tool 377 + isi terpilih 2.943 lebih besar
  dari memuat semua deskripsi 1.473 — hemat token baru masuk akal pada skala
  ratusan skill (Fase 0: 864 skill ≈23.600 token deskripsi). Target hemat
  ≥50% skala ≥100 skill belum diukur; itu Fase 3.

## Latensi

- MCP server hangat, korpus starter 27 skill (debug): p50 82,6 ms,
  p95 114,3 ms (30 panggilan).
- Indeks sintetis 1.000 skill approved + embedding (release): p50 62,5 ms,
  p95 91,5 ms, maks 177,9 ms — di bawah target blueprint p95 <300 ms dengan
  embedding. Optimasi yang diperlukan: query batch (bukan N+1), build_index
  jalur cepat, audit hanya bila ada embedding baru. Sebelum optimasi p95
  1.231 ms (debug, 1.000 skill).
- CLI route per proses ≈489 ms rata-rata evaluasi (startup + muat model
  tiap panggilan); jalur agen memakai MCP yang hangat.

## Ukuran / unduhan pertama

- Binary release 28 MB, stripped 22 MB (naik dari 18/14 MB Fase 1 karena
  fastembed+rmcp+ort).
- Model quantized 23,69 MB + tokenizer; pustaka ONNX Runtime
  `libonnxruntime.so` 34 MB terpisah (jalur `ort-load-dynamic`; jalur
  unduh binary ort dari pyke.io tertahan izin pengguna saat build pertama,
  tidak diasumsikan diberikan).
- Bundle pemindai 80,2 MiB. Total unduhan pertama bila semua terpisah
  ±164 MB — lebih besar dari perkiraan ±118–122 MB sebelumnya. Penerimaan
  user belum ada; jangan klaim ringan, jangan rilis publik.
- **Koreksi terukur 12 Des ~14:20 WITA:** ±164 MB itu jumlah ukuran mentah
  (binary stripped 22,2 + model 23,0 + ONNX 34,8 + bundle pemindai
  tar.gz 84,1 MB), bukan ukuran unduh terpadatkan. Diukur langsung
  dengan xz -6: binary 6,2 MB, model quantized 15,7 MB, ONNX Runtime
  9,7 MB, bundle pemindai sebagai tar.xz 71,2 MB (dari tar.gz 84,1 MB).
  Total unduhan pertama terpadatkan **±103 MB** — di bawah perkiraan awal
  ±118–122 MB. Dengan gzip saja totalnya ±122 MB. Syaratnya distribusi
  memang dikirim terpadatkan dan pengunduh bisa membuka xz (atau gzip).
- **Pemadatan dikerjakan 12 Des sore (pilihan user sebelum Fase 3):**
  jalur paket `.tar.xz` terpin + verifikasi SHA-256 terpasang
  (`init --scanner-archive/--model-archive`), bundle pemindai
  dirampingkan 181,0 → 97,5 MB mentah, binary strip+LTO 18,3 MB.
  Total unduhan pertama final **74,6 MB**. Detail + bukti E2E:
  `docs/PADAT-UNDUHAN-REPORT.md`.

## Tes

`cargo test --workspace` 28/28 lolos (core 3, index 2, route 5, security 16,
store 1, sync 1). `cargo fmt`/`clippy` belum jalan (komponen toolchain
sandbox tidak tersedia, sama seperti Fase 1).

## Sisa jujur

1. Unduhan rilis resmi bundle pemindai + model + pustaka ONNX belum ada;
   `init --scanner-path/--model-path` lokal adalah jalur yang terbukti.
   Total terpadatkan terukur ±103 MB (xz) / ±122 MB (gzip) butuh
   keputusan user atas angka itu + jalur distribusi terpadatkan sebelum
   rilis; perampingan lebih jauh (ort statis, bundle pemindai lebih
   ramping) opsional, bukan syarat.
2. Klien MCP nyata selain Python SDK + Inspector (Claude Code, OpenCode,
   Cursor, Hermes) belum diuji.
3. Evaluasi routing baru 16 tugas usable korpus starter; skala ≥100 skill,
   hemat token ≥50%, dan top-1 ≥80% adalah gerbang Fase 3, belum diklaim.
4. `template-skill` placeholder anthropics ikut approved dan bisa muncul di
   hasil route; perlu aturan pengecualian placeholder atau baseline.
5. Pendamping route kadang longgar (web-artifacts-builder ikut tugas
   kasir); ambang pendamping/konflik perlu kalibrasi data Fase 3.
6. `profile edit` CLI belum ada (show/clear ada; override file
   `.phantomskill.toml` jalan). Sync belum auto-index (route/search
   membangun indeks sendiri bila belum segar).
7. False positive starter 23,5% dan lantai aturan keras 20,6% tidak berubah;
   keputusan target <10% tetap terbuka sebelum klaim publik.

## Rekomendasi Fase 3

Validasi kualitas skala nyata: sync repo skill publik besar (≥100, idealnya
korpus Composio 864 yang sudah dikenal) lewat gerbang, ukur top-1/top-3
EN+ID dengan set tugas lebih besar, hemat token konteks dengan tokenizer
asli vs memuat semua deskripsi, kalibrasi ambang pendamping, uji klien MCP
Claude Code/OpenCode, distribusi sudah dipadatkan ke 74,6 MB (PADAT-UNDUHAN-REPORT.md);
penerimaan user atas angka itu sebelum Fase 4 rilis. Jangan push GitHub/deploy sebelum itu.
