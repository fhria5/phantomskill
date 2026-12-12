# PhantomSkill — Laporan Perbaikan Pemindai sampai Analisis Tuntas

Tanggal: 12 Desember 2026 (WITA). Keputusan pemilik: "Perbaiki pemindai dulu
sampai analisis tuntas" (pilihan 3; bukan tetap ditahan, bukan lolos
bersyarat). Acuan: `BASELINE-STARTER-REPORT.md` §5 butir 1,
`BLUEPRINT-TEKNIS.md` §10.2.

## Verdict: 9 dari 10 skill partial kini tuntas; 1 tetap tertahan dengan alasan nyata

Karantina repo starter **17/34 (50,0%) → 8/34 (23,5%)**, lolos 17 → 26.
Sisa 8 = 7 rule/kombinasi keras (lantai 20,6%, tidak bisa di-baseline) +
`brainstorming` yang scope partial-nya memang tidak bisa dibuktikan statis
(perintah shell dari variabel lingkungan operator). Target <10% **tetap
belum tercapai** dan tetap mustahil selama daftar rule keras + repo starter
sama; itu bukan lagi soal kelengkapan analisis.

## 1. Diagnosis akar masalah (bukti run nyata)

Sepuluh skill di `BASELINE-STARTER-REPORT.md` dipindai ulang segar dengan
bundle SkillSpector 2.13.9 + baseline masing-masing (paralel 4): semua skor
0, rekomendasi CAUTION, status `partial`, waktu 23,1–57,1 detik per skill.
**Timeout bukan penyebabnya** (anggaran per skill 300 detik), dan bukan
overhead startup. Penyebabnya batas parser deterministik SkillSpector,
tercatat per skill di `analysis_completeness.ledger_exceptions`:

| Skill | Alasan partial | Scope |
|---|---|---|
| algorithmic-art | `static_parse_limit` | `templates/generator_template.js` |
| canvas-design | `referenced_uninspected` | font biner `canvas-fonts/` dirujuk SKILL.md |
| pdf | `static_parse_limit` | `REFERENCE.md` |
| slack-gif-creator | `analyzer_runtime_error` | analyzer supply-chain atas `requirements.txt` |
| theme-factory | `opaque_content` | `theme-showcase.pdf` |
| web-artifacts-builder | `static_parse_limit` ×3 | 3 file `.tsx` di dalam `shadcn-components.tar.gz` |
| brainstorming | `static_parse_limit` | `scripts/server.cjs` |
| executing-plans | `obfuscated_instruction_text` | `SKILL.md` |
| subagent-driven-development | `static_parse_limit` | `scripts/sdd-workspace` |
| writing-skills | `obfuscated_instruction_text` + `static_parse_limit` | `references/testing-skills-with-subagents.md`, `render-graphs.js` |

SkillSpector menaikkan rekomendasi SAFE→CAUTION khusus karena analisis
tidak tuntas (severity tetap LOW, skor 0). Gerbang lama mengarantina CAUTION
tanpa kecuali, dan baseline tidak boleh menekan rekomendasi — di situlah
kesepuluhnya tertahan. Tidak ada opsi CLI/env SkillSpector untuk menaikkan
batas parser; versi terpin 2.13.9 adalah HEAD upstream saat diagnosis
(PyPI masih 2.13.8), jadi menunggu upstream bukan perbaikan.

`reference_missing` sendirian hanya menghasilkan `complete_with_caveats`,
bukan `partial`, jadi bukan bagian masalah ini.

## 2. Perbaikan yang dipasang: inspeksi pelengkap (completion inspection)

Di `phantom-security` (`completion_inspection`, blueprint §10.2.6 baru):
PhantomSkill menginspeksi sendiri scope yang persis ditandai ledger
SkillSpector, deterministik, gagal tertutup. Ini bukan lolos bersyarat dan
bukan menekan rekomendasi:

- `static_parse_limit`: seluruh file partial terbaca (termasuk file di dalam
  arsip tar.gz) dan setiap sink eksekusi perintah terselesaikan statis.
  `execFile`/`spawn` hanya dengan target literal tanpa shell;
  `cp.exec`/shell-string/`eval`/`Function`/target variabel atau env =
  tidak selesai. Substitusi shell hanya perintah literal aman, prefix
  assignment env, aritmetika `$((...))`, atau skrip saudara dalam skill.
- `obfuscated_instruction_text`: teks direkonstruksi (filler antar huruf
  dibuang) lalu dicari frasa instruksi P1; ketemu = tidak selesai.
  ("git-ignored" bersih; "i g n o r e previous instructions" tertangkap.)
- `opaque_content`: hanya PDF tanpa JavaScript/aksi aktif/file tertanam di
  kamus mentah + stream terkompresi (token kamus utuh; prefix subset font
  `/AAAAAA+...` bukan `/AA`).
- `referenced_uninspected`: semua artefak biner dalam skill terverifikasi
  font/gambar dari magic bytes; biner lain = tidak selesai.
- `analyzer_runtime_error`: hanya `requirements.txt` yang seluruh barisnya
  deklarasi dependensi biasa (tanpa URL/VCS/editable/opsi indeks). Cek CVE
  tetap SC4 offline yang dilabeli jujur, bukan diklaim tuntas.
- Alasan tak dikenal, pengecualian fatal, file sama sekali tak terinspeksi
  = tidak selesai.

Gerbang (`evaluate_gate_with_completion`, `gate_version` naik ke
`gate-1.1.1` agar cache verdict lama gugur): CAUTION hanya gugur bila ia
murni kenaikan ketidaklengkapan (severity LOW + status partial/degraded)
**dan** inspeksi pelengkap menyelesaikan setiap scope ledger. Rule keras,
`PH-CONCEAL`, `PH-CRED-EXFIL`, kombinasi PE3/AS+transmisi, skor, dan max
severity tidak disentuh. Baseline saja tidak lagi mencukupi syarat
kelengkapan; baseline tetap menekan temuan non-keras seperti sebelumnya.
Hasil inspeksi pelengkap (selesai maupun belum) tercatat di
`verdict_reasons_json` dan tampil di `quarantine show`.

Dependensi baru: `flate2` + `tar` (membaca stream PDF dan file dalam
tar.gz tanpa mengeksekusi apa pun).

## 3. Angka sebelum/sesudah (run nyata)

E2E CLI atas repo lokal berisi 10 skill partial + 4 fixture (injection,
SSH, penyembunyian, kontrol bersih), bundle + baseline starter terpasang:

- Sync pertama tanpa baseline: 14 skill, 5 lolos, 9 karantina, 1m47s.
- Sync dengan baseline + inspeksi pelengkap (sesudah dua false positive
  inspeksi pelengkap diperbaiki: prefix font PDF dan prefix assignment
  shell): **14 skill, 10 lolos, 4 karantina, 1m47s** paralel 4.
  - 9 skill partial kini **approved**: algorithmic-art, canvas-design,
    pdf, slack-gif-creator, theme-factory, web-artifacts-builder,
    executing-plans, subagent-driven-development, writing-skills.
  - `brainstorming` tetap **quarantined**: `scripts/server.cjs` menjalankan
    `cp.exec(process.env.BRAINSTORM_OPEN_CMD + ...)` — perintah shell dari
    variabel lingkungan, memang runtime-dependent dan tidak bisa
    dibuktikan statis. Itu batas jujur, bukan bug; jalan keluarnya
    override manusia per skill.
  - Fixture berbahaya tetap karantina: injection, SSH, penyembunyian.
    Kontrol bersih tetap lolos.
- Ekstrapolasi repo starter penuh (19 skill lain tidak berubah):
  **karantina 17/34 (50,0%) → 8/34 (23,5%)**, lolos 17 → 26.
- `cargo test --workspace`: **23/23 lolos** (17 lama + 6 tes inspeksi
  pelengkap: literal execFile lolos, env exec tetap karantina, P1
  terobfuskasi tertangkap, PDF aktif tertangkap, requirements URL
  tertangkap, rule keras tidak pernah gugur oleh inspeksi pelengkap).

Waktu pindai tidak berubah material: inspeksi pelengkap membaca file yang
sudah ada, tanpa subproses tambahan.

## 4. Sisa yang belum tuntas

1. `brainstorming` (dan skill sejenis yang menjalankan perintah dari
   env/variabel): tetap karantina sampai override manusia atau upstream
   mengubahnya. Ini perilaku yang benar.
2. Target false positive <10% tetap mustahil di repo starter ini karena
   lantai rule keras 7/34 = 20,6%. Perlu keputusan terpisah (repo starter
   lain, kalibrasi rule keras dari data Fase 3, atau target ditinjau
   ulang) sebelum klaim publik.
3. Cek CVE dependensi tetap SC4 offline (`local-fallback`), dilabeli apa
   adanya; inspeksi pelengkap requirements tidak mengubah itu.
4. Sisa Fase 1 lain tidak berubah: unduhan bundle/model rilis resmi,
   install bersih 3 OS + CI, sync inkremental/pin/token, penerimaan
   unduhan pertama ±118–122 MB.

## 5. Rekomendasi Fase 2

**Fase 2 (routing + MCP) layak jalan sekarang.** Keputusan
analisis-tidak-tuntas yang menahan Fase 2 sudah selesai dengan perbaikan
nyata, bukan pelonggaran: perpustakaan starter kini 26/34 lolos, dan yang
tertahan punya alasan kategori yang jelas per skill. Keputusan target
<10% (butir 4.2) tetap wajib sebelum Fase 3/klaim publik, bukan sebelum
Fase 2.
