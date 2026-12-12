# PhantomSkill Fase 3 — Validasi kualitas skala besar

Tanggal: 12 Desember 2026. Persetujuan user 16:29 WITA: "Terima 74,6 MB,
gas Fase 3" (unduhan pertama 74,6 MB diterima; klaim "ringan" tetap tidak
dipakai berlebihan).

Verdict: **CONDITIONAL GO** — gerbang inti kualitas (top-1, hemat token,
nol bocor) lolos terukur pada korpus 239 skill lolos gerbang; dua gerbang
blueprint **tidak** tercapai/belum terbukti (false positive starter <10%,
install lewat agen <10 menit) sehingga klaim publik harus disesuaikan dan
rilis publik belum boleh mengklaim keduanya.

## Korpus dan metode sampel

- Starter: `anthropics/skills` (20 skill, commit `c82f95bc…`) +
  `obra/superpowers` (15, `22f0b463…`), clone terpin Fase 0, 15 baseline
  kurasi starter terpasang.
- Skala besar: sampel deterministik `ComposioHQ/awesome-claude-skills`
  (commit `be2a4069…`, 864 skill): semua folder skill diurutkan alfabetis
  menurut path relatif, diambil setiap ke-4 mulai indeks 0 → **216 skill**
  (`fase3/sample-manifest.json`). Bukan 864 penuh: pindai sampel saja
  15,3 menit; ekstrapolasi 864 ≈ 61 menit pada 4 worker.
- Semua 251 skill lewat gerbang penuh (SkillSpector `--no-llm` bundle
  hasil pemadatan + lapisan PhantomSkill + inspeksi pelengkap,
  gate-1.1.1). Baseline hanya 15 file kurasi starter yang sudah ada;
  tidak ada baseline massal baru.
- Init dari paket distribusi nyata (`dist/*.tar.xz` + SHA-256 manifest),
  bukan jalur lokal lepas.

## Hasil gerbang keamanan

| Repo | Total | Approved | Karantina |
|---|---|---|---|
| anthropics-skills | 20 | 14 | 6 |
| obra-superpowers | 15 | 13 | 2 |
| corpus-composio-sample | 216 | 212 | 4 |
| **Total** | **251** | **239** | **12** |

- Waktu sync+pindai pertama: 1.509 detik wall (anthropics 491 dtk,
  sampel Composio 916 dtk, obra 102 dtk; 4 worker). Durasi pindai per
  skill: rata-rata 21,5 dtk, median 16,6 dtk, p95 36,0 dtk, maks 300 dtk
  (`claude-api` timeout pindai → karantina, gagal tertutup).
- Sync ulang sesudah baseline: 145 detik, hanya 15 skill terpindai ulang
  (cache verdict bekerja).
- Karantina sampel Composio hanya 4/216 (1,9%): cloudinary (skor 21),
  mcp-builder (87, kombinasi kredensial+transmisi), theme-factory (37),
  xlsx (29, rule keras P4). Skill otomasi Composio umumnya tidak menyebut
  kredensial secara eksplisit sehingga lapisan PH-CRED-EXFIL jarang kena —
  ini sifat korpusnya, bukan bukti semua skill otomasi aman.
- Karantina starter tetap 8/34 (23,5%, di luar template-skill) sesudah
  baseline. **Gerbang false positive starter <10% TIDAK tercapai** dan
  memang mustahil di repo ini tanpa melonggarkan aturan keras (lantai
  7/34 = 20,6% kena rule keras/kombinasi). Angka ini tidak digeser.
- Fixture berbahaya: `suspicious-skill` (penyembunyian + kredensial→
  transmisi) karantina (PH-CONCEAL + PH-CRED-EXFIL + P1 + SC2, skor 70);
  `clean-skill` lolos skor 0. Tugas target karantina: **0/11 bocor** ke
  hasil routing.

## Routing (68 tugas, ditulis sebelum routing dijalankan)

Set tugas `fase3/tasks.json` (`fase3/make_tasks.py`): 26 tugas starter
Fase 0 (label lama), 32 tugas baru target sampel Composio (16 EN + 16 ID,
separuh menyebut nama layanan), 10 tugas tanpa skill cocok (5 EN + 5 ID).
Target yang ternyata karantina (11) dievaluasi terpisah, bukan dihitung
benar. Sisa usable 47 tugas.

| Kelompok | n | top-1 | top-3 |
|---|---|---|---|
| Semua usable | 47 | **40/47 = 85,1%** | 44/47 = 93,6% |
| Inggris | 27 | 23/27 = 85,2% | 24/27 = 88,9% |
| Indonesia | 20 | 17/20 = 85,0% | 20/20 = 100% |
| Starter saja | 16 | 13/16 = 81,2% | 14/16 = 87,5% |
| Sampel Composio saja | 31 | 27/31 = 87,1% | 30/31 = 96,8% |

- Gerbang top-1 ≥80% **lolos** (85,1%), termasuk per bahasa. Catatan
  jujur: korpus didominasi skill otomasi bernama layanan (212/239) dan
  separuh tugas Composio menyebut nama layanannya, jadi angka ini lebih
  mudah daripada tugas kebutuhan murni. Subset starter yang lebih sulit
  81,2% — di atas gerbang, tapi marginnya tipis.
- Kasus ragu (`suggestions`): 3 tugas, skill benar di usul 3/3. Gerbang
  ≥95% kasus ragu **belum terbukti secara statistik** (n=3 terlalu kecil).
- Tugas tanpa skill cocok: 7/10 `no_match` benar, 2 `suggestions`,
  1 salah `selected` ("offside rule" → finishing-a-development-branch,
  skor 0,623). Router masih bisa memaksakan skill pada tugas di luar
  domain; ini sisa kalibrasi yang dicatat, bukan disembunyikan.
- Miss top-1 (7): doc-coauthoring, web-artifacts-builder (kalah dari
  artifacts-builder Composio yang memang mirip), writing-plans ID
  (peringkat 3), googledrive, metaads, googleads, buildkite — pada 4
  dari 7, skill benar ada di peringkat 2–3.

## Kalibrasi pendamping

Data Fase 3 menunjukkan pendamping longgar di pita bawah: 8 pendamping
skor 0,50–0,60 **semuanya bukan skill benar** dan membuang 10.824 token
(cl100k) lintas tugas; pendamping benar terendah skor 0,751. Ambang
pendamping dinaikkan 0,50 → **0,60** (`phantom-route`, blueprint §5.2
diperbarui). Hasil ukur ulang set tugas yang sama:

- top-1/top-3 tidak berubah (85,1% / 93,6%), no_match tidak berubah.
- Rata-rata token termuat per tugas usable: 1.981 → **1.795 token**
  (−9,4%, cl100k); median 1.782 → 1.372.
- Risiko overfit dicatat: ambang dipilih dari set tugas ini, tetapi
  marginnya lebar (0,60 vs pendamping benar terendah 0,751).

## Hemat token (tokenizer asli)

Tokenizer tiktoken `cl100k_base` dan `o200k_base`, korpus 239 skill
approved, budget 6.000 (efektif 5.400), maks 3 skill:

| Ukuran (cl100k) | Token |
|---|---|
| (a) Semua deskripsi 239 skill, permanen | 7.368 |
| Definisi penuh 4 tool MCP | 412 |
| (b) Rata-rata isi termuat per tugas usable | 1.795 |
| (b) total route+load (tool + rata-rata isi) | 2.207 |
| **Hemat (b) vs (a)** | **70,0%** |

- o200k nyaris identik: deskripsi 7.355, tool 412, rata-rata isi 1.800,
  hemat **69,9%**. Gerbang hemat ≥50% skala ≥100 skill **lolos**.
- Median isi termuat 1.372 token, maks 4.232 (di dalam budget).
  Estimasi runtime karakter/4 terkalibrasi baik: rasio estimasi/aktual
  rata-rata 1,003.
- Catatan metode: perbandingan sesuai tugas Fase 3, (a) semua deskripsi
  permanen vs (b) tool + isi terpilih. Bila isi skill yang dipakai
  dihitung di kedua sisi (cara native juga memuat isi saat skill
  dipakai), overhead permanennya 7.368 vs 412 token. Deskripsi korpus
  ini pendek (rata-rata ±31 token/skill); pada korpus 864 Composio penuh
  deskripsinya 25.894 token (cl100k), jadi hematnya membesar seiring
  skala, bukan mengecil.

## MCP dan latensi

- Python SDK mcp 2.3.0 di korpus besar: initialize 2025-11-25,
  `tools/list` 4 tool, route ID benar masuk usul teratas-2, load skill
  karantina ditolak, status 239 approved/12 karantina.
- Definisi penuh 4 tool: **412 token** tokenizer asli (deskripsi saja
  66). Angka estimasi Fase 2 (±377) sedikit di bawah angka asli.
- Latensi route MCP hangat (30 panggilan, 239 skill): p50 **15,4 ms**,
  p95 **65,8 ms**. Route CLI per proses (termasuk muat model): rata-rata
  400 ms, p95 486 ms. Indeks embedding 239 skill: 63 detik wall.
- Klien tambahan: Codex CLI 0.164 tersedia; `codex mcp add` + `list`
  menerima server sebagai enabled, tetapi `codex exec` tidak menghasilkan
  panggilan tool dalam 90 detik (kemungkinan auth/model di sandbox) —
  **panggilan tool lewat Codex belum terbukti**. Claude Code/OpenCode/
  Cursor/Hermes tidak ada di lingkungan, belum teruji.
- `cargo test --workspace`: **31/31 lolos**.

## Gerbang Fase 3 (blueprint §11)

| Gerbang | Hasil |
|---|---|
| Top-1 ≥80% | ✅ 85,1% (n=47; EN 85,2%, ID 85,0%) |
| Skill benar di usul ≥95% kasus ragu | ⚠️ 3/3, n terlalu kecil untuk klaim |
| Hemat token ≥50% skala ≥100 | ✅ 70,0% (239 skill, tokenizer asli) |
| Nol skill berbahaya lolos | ✅ fixture karantina, 0/11 bocor |
| False positive starter <10% | ❌ 23,5% karantina, lantai aturan keras 20,6% |
| Install lewat agen <10 menit | ❌ belum diuji orang baru |

Verdict **CONDITIONAL GO** ke persiapan Fase 4, dengan syarat klaim di
bawah. Bukan GO penuh: dua gerbang gagal/belum terbukti dan tidak
digeser sesudah hasil terlihat.

## Klaim pemasaran

Boleh dipakai (dengan konteks angkanya):
- "Pada korpus uji 239 skill publik lolos gerbang, pilihan teratas router
  benar 85% pada 47 tugas Inggris+Indonesia."
- "Hemat token konteks ±70% dibanding memuat semua deskripsi skill,
  terukur tokenizer asli pada skala 239 skill."
- "Skill yang gagal pindai keamanan tidak pernah dimuat; 0 bocor pada
  uji target karantina."
- "Unduhan pertama 74,6 MB" (angka, tanpa kata "ringan" berlebihan).

Tidak boleh dipakai:
- "False positive di bawah 10%" / "hampir semua skill bagus lolos" —
  starter 23,5% karantina.
- "Install lewat agen di bawah 10 menit" — belum diuji.
- "Skill benar di usul 95%" — n=3.
- "Routing bahasa Indonesia setara Inggris" sebagai klaim umum — n=20,
  korpus didominasi skill bernama layanan.
- Klaim keamanan mutlak ("semua skill berbahaya tertangkap") — yang
  terbukti hanya fixture + korpus uji ini.

## Sisa sebelum Fase 4 rilis

1. Uji install lewat link ke agen oleh orang yang belum pernah melihat
   produk (<10 menit) — gerbang belum teruji.
2. Keputusan false positive starter: terima 23,5% dengan klaim
   disesuaikan, atau tinjau baseline/aturan keras per skill (bukan
   melonggarkan gerbang diam-diam). `claude-api` timeout pindai 300 dtk
   juga perlu keputusan anggaran waktu.
3. Uji klien MCP nyata lain (Claude Code/OpenCode/Cursor/Hermes) sampai
   panggilan tool terbukti, bukan hanya konfigurasi diterima.
4. Binary/bundle 5 target + CI rilis + uji asap 3 OS (cakupan Fase 4).
5. Set tugas kebutuhan murni tanpa nama layanan yang lebih besar untuk
   menguji margin top-1 starter 81,2% dan kasus no_match salah pilih.
6. Tidak ada push GitHub, rilis publik, atau deploy di fase ini.

Artefak: `fase3/` (sample-manifest, tasks, eval.py + eval-results.json,
eval-results-before-companion.json, mcp_test.py + mcp-results.json,
sync1.json). Data dir uji `fase3/data` dipertahankan untuk Fase 4.
