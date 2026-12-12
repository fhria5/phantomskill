# PhantomSkill — Pemadatan Unduhan Pertama

Tanggal: 12 Desember 2026. Pilihan user 14:37 WITA: "Padatkan unduhan
164 MB dulu" (sebelum Fase 3). Angka 164 MB adalah jumlah ukuran mentah;
terkompresi xz terukur ±103 MB sebelum pekerjaan ini.

## Hasil akhir

Total unduhan pertama sekarang **74,6 MB** (xz), turun dari ±103 MB
terkompresi dan ±164 MB mentah. Artefak nyata di `dist/`:

| Komponen | Mentah sebelum | Unduh sebelum (xz) | Mentah sesudah | Unduh sesudah (xz) |
|---|---|---|---|---|
| Binary `phantomskill` | 29,2 MB | 6,2 MB (stripped manual) | 18,3 MB | **5,7 MB** |
| Bundle pemindai SkillSpector | 181,0 MB (tar.gz 84,1) | 71,2 MB | 97,5 MB | **43,3 MB** |
| Model AllMiniLML6V2Q | 23,7 MB | 15,7 MB | 23,7 MB | termasuk paket model |
| ONNX Runtime | 34,8 MB | 9,7 MB | 34,8 MB | termasuk paket model |
| Paket model+ORT gabungan | 58,5 MB | 25,4 MB | 58,5 MB | **25,6 MB** |
| **Total unduhan pertama** | **±164 MB mentah** | **±103 MB** | — | **74,6 MB** |

Perbandingan format (terukur): binary gzip-9 7,9 MB vs xz-6 5,7 MB;
ONNX Runtime gzip-9 13,1 MB vs xz-6 9,7 MB; model+tokenizer gzip-9
16,4 MB. zstd tidak tersedia di sandbox dan tidak ada crate zstd di
cache lokal, jadi tidak diukur; xz dipilih karena paling kecil terukur
dan dekompresornya dibundel (lihat bawah), pengguna tidak perlu
memasang apa pun.

## Yang dipasang (jalur distribusi nyata, bukan angka laporan)

- `phantom-core::dist`: manifest rilis JSON (nama, versi, target, file,
  SHA-256, ukuran), verifikasi checksum **sebelum** ekstrak — tidak
  cocok = berhenti, tidak ada yang diekstrak. Ekstrak `.tar.xz` dengan
  dekompresor murni Rust `lzma-rust2` yang dibundel di binary (tanpa
  dependensi xz/zstd sistem, jalan di Windows/macOS/Linux), fallback
  `.tar.gz`. Path absolut/`..` dan tautan keluar folder tujuan ditolak.
  Ekstrak ke folder sementara, tujuan lama hanya diganti sesudah utuh.
- CLI: `init --scanner-archive <file> --scanner-sha256 <hex>` dan
  `init --model-archive <file> --model-sha256 <hex>`. Checksum wajib;
  tanpa checksum perintah ditolak. Jalur lokal lama tetap ada.
- `scripts/package-dist.sh`: membangun kedua paket `.tar.xz` +
  `manifest.json` dari bundle pemindai, folder model, dan lib ONNX
  Runtime, termasuk perampingan bundle di bawah.
- `[profile.release]`: `strip = true`, `lto = "fat"`, `codegen-units = 1`.
  Binary 29,2 → 18,3 MB mentah, 6,2 → 5,7 MB xz. `panic = "abort"`
  ditolak: mengubah perilaku saat panic (MCP kehilangan unwind).

## Pemangkasan bundle pemindai (pemangkasan terbesar)

Bundle 181,0 → 97,5 MB mentah, 71,2 → 43,3 MB xz. Dibuang hanya
dependensi yang terbukti tidak dipakai mode `--no-llm`:

- `boto3`, `botocore`, `langchain_aws` dist-info — hanya diimpor
  provider Bedrock (jalur LLM); grep kode SkillSpector membuktikan.
- `numpy`, `numpy.libs`, `numpy` dist-info — tidak diimpor kode
  SkillSpector (hanya muncul sebagai string di tes upstream).
- `zstandard`, `setuptools`, `websockets`, `opentelemetry_api`
  dist-info — dependensi transitif jalur LLM/transport.

Bukti: scan fixture bersih + mencurigakan sebelum/sesudah identik
(skor, temuan, rekomendasi sama; beda hanya timestamp/finding-id),
lalu E2E sync starter penuh dari paket hasil pemadatan (di bawah).
Analyzer dan aturan tidak disentuh.

Ditolak/dikembalikan:
- `cryptography` (14,9 MB) — dipakai `oms.py` jalur verifikasi skill
  bertanda tangan; membuangnya mengubah perilaku. Dikembalikan.
- `tiktoken` — analyzer semantik mengimpornya saat dimuat; membuangnya
  membuat scan gagal. Dipertahankan.
- Strip `libonnxruntime.so` — sudah ter-strip dari upstream, hemat
  248 byte. Varian statis/lebih kecil tidak terbukti tersedia offline;
  tidak diasumsikan.
- Model lebih kecil — sudah quantized; turun kualitas tanpa ukur
  routing ulang ditolak.

## Verifikasi

- `cargo test --workspace`: 31/31 lolos (28 lama + 3 tes dist baru:
  checksum salah tidak mengekstrak, path keluar ditolak, manifest).
- Checksum salah pada paket nyata: ditolak, folder scanner kosong.
- `init` dari kedua paket `.tar.xz` + SHA-256 manifest: scanner dan
  model terdaftar, `doctor` embedding available, hash model sama
  dengan Fase 2 (`fa30a897…1716`).
- E2E sync starter (anthropics/skills + obra/superpowers lokal terpin)
  memakai pemindai hasil pemadatan: sync pertama 17 approved /
  18 karantina, sesudah 15 baseline kurasi **27 approved / 8 karantina**
  — persis angka Fase 2, daftar karantina identik (claude-api, docx,
  mcp-builder, pptx, skill-creator, xlsx, brainstorming,
  systematic-debugging). Karantina starter tetap 8/34.
- Index 27 embedding, route tugas kasir Indonesia → `selected`
  frontend-design (0,962). MCP STDIO dari binary hasil pemadatan:
  initialize + tools/list 4 tool + route benar + load skill karantina
  (brainstorming) ditolak.
- Fixture: clean-skill pass skor 0; suspicious-skill kena PH-CONCEAL +
  PH-CRED-EXFIL (karantina).

## Sisa keputusan

- Unduhan otomatis dari GitHub Release belum ada (belum ada rilis);
  jalur paket lokal terverifikasi yang terbukti. Saat rilis dibuat,
  manifest yang sama dipakai dan binary mengunduh dari sana.
- Format per platform: `.tar.xz` untuk semua target (dekompresor
  dibundel, jadi tidak ada syarat alat eksternal). Bundle pemindai
  per target tetap harus dibangun CI per platform (PyInstaller tidak
  cross-compile) dan perampingan di atas harus diterapkan di CI itu.
- Penerimaan user atas 74,6 MB belum dinyatakan; klaim "ringan" belum
  dipakai. Angka ini jauh di bawah perkiraan awal 118–122 MB.
