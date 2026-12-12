# PR3 v0.2.0 — Inspect + baseline sync + routing (negative + feedback)

Tanggal: 13 Desember 2026. Scope persis spec §8 PR3 (§3, §4, §6.2,
`classify_findings`, modul `phantom-cli::{inspect,baseline_sync}`).
Bukan PR4 (Homebrew/crates.io/dokumentasi rilis): tidak ada tag, rilis,
atau repo tap dibuat. Semantik gerbang tidak berubah dan tidak
dilonggarkan: verdict, alasan, dan fail-closed sama; klasifikasi
inspect memakai konstanta/fungsi yang sama dengan gerbang.

## Tahap A — skema v2, negative triggers, feedback route→load

- `phantom-core`: `SCHEMA_VERSION = 2`, config `[routing.negative]`
  (override lokal per skill), `learning.attribution_window_mins`,
  helper `rfc3339_from_epoch`, validasi config baru.
- `phantom-store`: DDL §6.2 (`skill_negative_triggers`,
  `route_events`, `learning_events.route_id`) + migrasi v1→v2 dengan
  backup DB sebelum DDL pertama; CRUD negative triggers, route events
  (tanpa teks tugas mentah, hanya hash token), atribusi learning,
  `latest_scan_record` penuh untuk inspect, hitungan event learning.
- `phantom-index`: frontmatter `negative_triggers`/`exclude_keywords`
  terbaca dengan batas §4.1.
- `phantom-route`: penalti negative trigger (frasa, cap −0,30, bukan
  veto) di `route()`/`search()` + alasan penalti; bobot atribusi baru
  dengan clamp ±0,05 dan half-life tetap. Crate tetap murni.
- `phantom-mcp`: `phantom_route` mengembalikan `route_id`,
  `phantom_load` menerima `route_id` opsional (klien lama tanpa
  route_id tetap jalan); atribusi selected/suggestion/manual,
  jendela atribusi, learning off menghapus route_events. Jumlah tool
  tetap 4; tidak ada tool inspect/sync/override lewat MCP.
- Tes tahap A: 89 tes workspace lulus saat tahap A selesai.

### Evaluasi routing (binary PR3, korpus Fase 3 yang sama)

Dijalankan ulang via MCP STDIO (`fase3/route_eval.py`, data korpus
Fase 3 dipulihkan sesudahnya; migrasi DB v1→v2 terbukti jalan di data
nyata korpus, `route_events` tercatat):

| Set | Sebelum (v0.1.3) | PR3 |
|---|---|---|
| Fase 3 usable 47 | top-1 40/47 = 85,1%, top-3 44/47 | **identik 40/47 = 85,1%**, top-3 44/47 |
| Held-out kebutuhan murni 28 | top-1 17/28 = 60,7%, top-3 20/28 | **identik 17/28 = 60,7%**, top-3 20/28 |

Hasil per tugas Fase 3 (id terpilih + top-1) identik baris demi
baris dengan `fase3/final.json`. No_match Fase 3 8/10 benar,
held-out 5/8, sama seperti sebelumnya. **Karantina 0 bocor** kedua
set (11 tugas target karantina Fase 3 tidak pernah mengembalikan
skill karantina). Tanpa deklarasi negative trigger di korpus dan
tanpa riwayat load baru, PR3 tidak mengubah skor — sesuai harapan;
tidak ada klaim kenaikan akurasi dari PR3.

Set benturan baru (8 tugas pdf/xlsx/docx/pptx EN+ID, jawaban
ditentukan sebelum dijalankan): top-1 2/8 — kedua tugas pdf benar;
6 tugas lain menargetkan xlsx/docx/pptx yang **berstatus karantina**
di korpus ini, jadi memang tidak boleh di-route (0 bocor, bukan
kegagalan routing). Dengan override config
`[routing.negative] pdf = [spreadsheet, excel]`, penalti terbukti
hidup ujung-ke-ujung: skor pdf 0,966→0,846 dan 0,955→0,835
(`layers.negative = -0,12`, tetap top-1 = bukan veto), dan pada
tugas spreadsheet-dari-PDF pdf terpenalti dua kecocokan sampai
turun dari hasil. Itu bukti mekanisme, bukan klaim akurasi.

## Tahap B — inspect, baseline sync, klasifikasi keras

- `phantom-security`: konstanta bersama diekstrak
  (`PHANTOM_HARD_RULES`, `COMBO_CREDENTIAL_RULE` PE3,
  `COMBO_SNOOP_RULES` AS1/AS2, `TRANSMISSION_RULES` E1/E2/E4,
  `TRANSMISSION_CATEGORY`, `DO_NOT_INSTALL`) dan ekstraksi fakta
  laporan disatukan (`ReportFacts`, `incomplete_blocks`,
  `caution_only_incomplete`) untuk `evaluate_gate_with_completion`
  dan fungsi murni baru `classify_findings(report, phantom, cfg,
  baseline_used, completion)`. Keras: rule `hard_block_rules`,
  kategori `hard_block_categories`, PH-CONCEAL/PH-CRED-EXFIL (dan rule
  PhantomSkill lain), kombinasi PE3/AS1/AS2+transmisi (kedua sisi
  ditandai), DO_NOT_INSTALL, skor > `pass_max_risk`, analisis tidak
  tuntas tanpa baseline/completion. CAUTION non-keras. Pemicu tingkat
  laporan tampil sebagai temuan `source: "gate"`. Hasil urut keras
  dulu. Tes gerbang lama lulus tanpa perubahan alasan/verdict.
- `phantomskill inspect <skill_id>` (`crates/phantom-cli/src/inspect.rs`):
  identitas+status+repo/commit+`content_hash` penuh; hash cache
  dihitung ulang (`hash_dir`), tidak cocok = peringatan + cuplikan
  ditahan; verdict terakhir untuk hash saat ini dari
  `latest_scan_record` (skor, severity, rekomendasi, completeness,
  `osv_mode`, versi pemindai+gerbang, durasi, `report_path`; verdict
  hash lama ditandai kedaluwarsa); temuan terklasifikasi keras dulu
  (rule, kategori, severity, file, baris, pesan, alasan keras,
  cuplikan ±2 baris aman: tolak `..`/absolut, symlink keluar folder
  skill, file > 512 KB, baris > 300 char dipotong, baris hilang =
  tanpa cuplikan; tanpa lokasi = "lokasi tidak dilaporkan pemindai");
  baseline/override saat ini (ada, hash cocok/kedaluwarsa,
  alasan/peninjau/tanggal, origin); panduan keputusan deterministik
  4 cabang §3.1 (hard / soft_baseline / incomplete / pass). Exit
  0 lolos (approved/override aktif), 2 karantina, 1 tidak ditemukan.
  `--json` schema `inspect/1` dengan `findings[].hard`,
  `findings[].snippet` (array `{line, text}` atau null),
  `guidance{kind,text}`. Tidak memindai ulang, tidak mengubah state,
  tanpa jaringan.
- `baseline add` menulis `origin: "user"`; `baseline list` menambah
  kolom origin (meta lama tanpa origin tampil `user`), urut skill_id.
- `phantomskill baseline sync` (`crates/phantom-cli/src/baseline_sync.rs`):
  sumber paket baselines rilis (default tag = versi binary,
  `--release-tag` pin, `--from-dir` offline/uji); unduh+verifikasi
  SHA-256 jalur PR1 (`phantom-core` download/dist + manifest),
  ekstrak ke staging, validasi `manifest.toml` format nyata paket
  starter (repo, commit, skill, content_hash, `baseline` [alias
  `file`], entries, reviewed_at). Keputusan per entri:
  tidak terindeks/hash tidak cocok = `skipped_hash_mismatch`;
  baseline lokal ada = `kept_local` tidak ditimpa
  (`--force-curated` hanya menimpa origin curated; meta lama tanpa
  origin diperlakukan user); entri invalid/rule keras/entries tidak
  cocok = `rejected` per entri, lanjut entri lain, pemasangan tanpa
  parsial (tulis folder sementara lalu tukar); lolos
  `validate_baseline` + hash cocok = pasang `origin: "curated"` +
  versi paket + audit `baseline_sync` per skill. Override lokal tidak
  disentuh sama sekali. Cetak skill perlu pindai ulang; `--rescan`
  sync repo terkait (default tidak memindai). `--json`:
  installed/kept_local/skipped_hash_mismatch/rejected/package_version
  (+ needs_rescan/rescan/overrides_touched). Meta
  `baselines_package_version`/`baselines_package_sha256` (§6.2)
  diperbarui untuk paket rilis terverifikasi.
- `phantom-store`: `latest_override` (detail override belum dicabut)
  untuk inspect.
- Dokumentasi: README/INSTALL/`starter/baselines/README.md` menyebut
  `inspect` + `baseline sync`; klaim tetap dalam batas terukur
  (tidak ada angka routing/karantina baru diklaim).

## Tes

- `cargo test --workspace`: **106 tes lulus** (89 tahap A + 17 tahap B:
  6 klasifikasi tiap pemicu, 5 cuplikan aman + panduan per cabang,
  4 baseline sync unit, 2 integrasi inspect/baseline sync).
- Integrasi tahap B (pemindai palsu, Unix): inspect
  lolos/karantina-hard/karantina-soft/parsial/tidak ditemukan
  (exit 0/2/2/2/1, JSON schema, cuplikan, cache berubah ditahan);
  baseline sync pasang/kept_local/hash mismatch/ditolak rule
  keras/override utuh/force-curated hanya curated + `--rescan`
  menerapkan baseline.
- `cargo fmt --all` bersih; `cargo clippy --workspace --all-targets
  -- -D warnings` bersih.
- Smoke manual: `inspect --help`, `baseline sync --help`,
  `baseline sync --from-dir starter/baselines` pada data kosong =
  15 entri `skipped_hash_mismatch`, 0 ditolak; hitungan `entries`
  manifest starter cocok isi YAML 15/15.

## Penyimpangan / keputusan dari spec

1. `classify_findings` menerima tambahan `baseline_used` +
   `completion` (spec §7 menulis 3 argumen): pemicu "tidak tuntas
   tanpa baseline/completion" tidak bisa diputuskan tanpa keduanya.
2. Field file manifest nyata bernama `baseline`, bukan `file`
   (spec §3.2); keduanya diterima (alias).
3. Baseline curated yang sudah terpasang tanpa `--force-curated`
   dilaporkan `kept_local` (tidak ditimpa diam-diam); memperbarui
   curated butuh flag itu. Baseline pengguna tidak pernah ditimpa.
4. `--from-dir` tanpa `package_version`/`version` di manifest
   melaporkan `package_version: "from-dir"` dan tidak menulis meta
   paket rilis (bukan paket terverifikasi); jalur rilis menulis meta
   §6.2 seperti init.
5. `inspect` exit 0 juga bila override aktif untuk hash saat ini
   (skill boleh di-route); status selain approved tanpa override
   aktif = exit 2. Verdict error pemindai (tanpa skor/rekomendasi)
   diklasifikasi sebagai tanpa laporan, bukan mengarang temuan skor.
   Completion tidak tersimpan di DB, jadi klasifikasi inspect
   memakai `baseline_id` tersimpan sebagai penanda baseline terpakai
   dan completion tidak diketahui (kasus partial yang dulu lolos via
   completion bisa tampil incomplete di inspect; verdict tersimpan
   tetap yang ditampilkan).
6. `baseline sync` exit 0 walau ada entri skipped/rejected (sama
   seperti `sync` dengan karantina); exit 1 hanya galat proses /
   rescan gagal.
7. Jalur unduh rilis `baseline sync` belum teruji live (belum ada
   rilis v0.2.0; tag default = versi binary saat ini belum punya
   paket baselines) — kode memakai jalur PR1 yang sama dengan init
   dan teruji lewat `--from-dir` + unit URL/manifest. Verifikasi
   live menyusul sesudah rilis, di luar PR3.
