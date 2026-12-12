# PR2 v0.2.0 — Parallel scanning UX (concurrency + progress)

Tanggal: 13 Desember 2026. Scope persis spec §8 PR2 (§2.2, §2.3,
`phantom-cli::progress`, config `scan_workers=0`). Bukan PR3
(inspect/baseline sync/routing/skema v2), PR4 (Homebrew/crates.io/
rename crate). Tidak ada tag/rilis dibuat. Semantik gerbang tidak
berubah: verdict, cache, anggaran, timeout, dan fail-closed sama;
yang berubah penjadwalan, observabilitas, dan determinisme.

## Yang berubah

- `phantom-core`: `security.scan_workers` default **0 = otomatis**
  `clamp(available_parallelism/2, 1, 8)` (std, tanpa dependensi
  `num_cpus`). Helper `effective_scan_workers(flag, cfg)` +
  `auto_scan_workers`: presedensi flag `sync --concurrency <N>` >
  config eksplisit ≠0 (instalasi lama `scan_workers = 4` tetap
  dihormati) > otomatis CPU. `N` di luar 1..=32 galat sebelum
  fetch/pindai; `Config::validate` menolak `scan_workers > 32`.
  Mesin 2 core → 1 worker, 4 → 2, 8 → 4, ≥16 → 8 (cap RAM: tiap
  worker satu proses bundle pemindai). Di mesin kecil default baru
  bisa lebih lambat dari default lama 4; `--concurrency 4`
  mengembalikan perilaku lama.
- Pool sync (`phantom-cli::run_pool`): antrean LIFO
  `Arc<Mutex<Vec>>` pop-dari-belakang diganti indeks atomik atas
  daftar job terurut `skill_id`; hasil dikembalikan terurut indeks
  job dan diurutkan `skill_id` sebelum ditulis ke DB, jadi output
  dan urutan `scan_reports` deterministik antar-run dengan
  concurrency berbeda. Repo tetap berurutan; paralelisme di dalam
  repo. Worker panik ditangkap (`catch_unwind`): job-nya verdict
  error → karantina beralasan "worker pindai panik; belum
  terpindai", worker lain lanjut, sync selesai. Tidak ada lagi
  `let _ = h.join()` yang mengabaikan kegagalan thread.
- Laporan kegagalan dibedakan: ringkasan JSON sync + audit kini
  memuat `workers`, `budget_exceeded`, `timeouts`,
  `scanner_errors`, `worker_panics` (aditif; field lama utuh).
  Semua sebab tetap berakhir karantina.
- `phantom-cli::progress` baru, semua progress ke **stderr**:
  - TTY manusia: satu baris status diperbarui di tempat
    (`repo: memindai d/total · lolos a · karantina q · cache c ·
    ±ETA lagi (N worker)`), ETA median 5 durasi job terakhir
    dibagi worker, tampil sesudah ≥3 job selesai (sebelumnya
    `menghitung…`); selesai = baris ringkasan permanen per repo
    + durasi + worker. Tanpa dependensi TUI baru.
  - Non-TTY/pipa/CI: baris log
    `sync repo=… done=… total=… approved=… quarantined=… cached=… eta_secs=…`,
    maks 1 baris per 5 detik atau per 10% kemajuan.
  - `--json`: stdout hanya JSON akhir seperti sebelumnya (kontrak
    agen tidak berubah); progress event JSON-lines di stderr
    (`sync_progress` per job, `sync_repo_done` per repo;
    `eta_secs: null` sebelum 3 job).
  - Flag baru `sync --quiet` (tanpa progress, ringkasan tetap) dan
    `sync --progress auto|tty|log|json|off`. Presedensi:
    `--quiet` > `--progress` eksplisit > `--json` > TTY stderr;
    `NO_COLOR`/`TERM=dumb` menurunkan TTY otomatis ke log
    (`--progress tty` eksplisit tetap memaksa).
  - Hitungan lolos/karantina selama berjalan adalah hitungan job
    selesai sejauh ini; angka final ringkasan sesudah penulisan DB
    (termasuk cache hit dan oversized/symlink-escape di luar
    antrean scan).
- README/INSTALL: paralelisme default, `--concurrency`, progress/
  ETA, dan peringatan RAM mesin kecil disebut apa adanya. Tanpa
  klaim kecepatan baru dan tanpa klaim install <10 menit.

## Benchmark (starter 35 skill, mesin uji sandbox ini)

Metode: binary release PR2, korpus checkout lokal starter yang sama
dengan Fase 3/4 (anthropics/skills 19 + obra/superpowers 16 = 35
skill, terpin), bundle pemindai yang sama
(`fase3/data/scanner`), **tanpa baseline** (verdict lebih banyak
karantina, waktu pindai sama), data dir segar tiap concurrency
(cache kosong), repo lokal (tanpa fetch jaringan). Wall = seluruh
`sync` dua repo; RAM puncak = jumlah RSS pohon proses disampel
tiap 0,5 detik. Mesin: sandbox Linux x64, `nproc` 4, kuota CPU
bersama 1,5 core, RAM 8 GB (AMD EPYC 9D25 host) — **bukan** mesin
pengguna tipikal; angka absolut tidak dibandingkan sebagai klaim
terhadap 652,44 dtk/4 worker Fase 4 (mesin/kondisi berbeda:
Fase 4 fetch jaringan + baseline, di sini lokal tanpa baseline).

| Concurrency | Wall (dtk) | RAM puncak (MB) | Lolos | Karantina |
|---:|---:|---:|---:|---:|
| 1 | 825,7 | 223 | 17 | 18 |
| 2 | 536,6 | 377 | 17 | 18 |
| 4 | 482,9 | 611 | 17 | 18 |
| 8 | 442,9 | 1.128 | 17 | 18 |

Hasil verdict identik di semua concurrency pada korpus nyata juga
(17 lolos / 18 karantina tanpa baseline, sama seperti pengukuran
v0.1.0). Percepatan jenuh cepat di mesin ini: 1→2 worker 1,54×,
2→4 hanya 1,11×, 4→8 hanya 1,09× — kuota CPU bersama 1,5 core
adalah batasnya, dan ekor satu skill (`claude-api`, timeout
300 dtk) membatasi repo pertama apa pun concurrency-nya. Biaya
RAM terukur ±130 MB per worker tambahan (223 MB pada 1 worker
menjadi 1.128 MB pada 8). Default otomatis di mesin ini
(`nproc` 4 → 2 worker) berarti 536,6 dtk pada 377 MB, dibanding
default lama 4 worker 482,9 dtk pada 611 MB: sedikit lebih lambat,
RAM jauh lebih hemat — persis trade-off yang spec §2.4 sebut untuk
mesin kecil, dan `--concurrency 4` mengembalikan perilaku lama.
Tidak ada klaim kecepatan rilis dari angka ini; klaim install
<10 menit tetap dilarang.

## Tes nyata (lokal, sebelum push)

- `cargo fmt --all -- --check` lolos.
- `cargo clippy --workspace --all-targets -- -D warnings` lolos.
- `cargo test --workspace`: 75 tes lolos (59 PR1 + 16 baru), termasuk baru:
  - Unit `phantom-core`: `effective_scan_workers` (flag > config >
    CPU, clamp 1..=8, galat di luar 1..=32 termasuk flag 0,
    config lama 4 dihormati, validasi >32).
  - Unit `progress`: matriks pemilihan mode
    (TTY/non-TTY/JSON/quiet/NO_COLOR/TERM=dumb/eksplisit), ETA
    median 5 terakhir (job 300 dtk tidak merusak, <3 job = None,
    dibagi worker), format event JSON-lines, baris TTY/log.
  - Unit pool: hasil deterministik terurut pada concurrency 1/2/8
    walau job selesai tidak berurutan; job panik dilaporkan,
    job lain selesai, `on_done` terpanggil untuk semua; paralel
    nyata dan terbatas (maks konkuren = worker); job kosong.
  - Integrasi CLI pemindai palsu (Unix): concurrency 1/2/8 hasil
    verdict+status identik, fixture berbahaya (`DO_NOT_INSTALL`)
    karantina di semua concurrency (0 bocor), sync kedua semua
    cache hit (`scanned=0`); `--json` stdout JSON murni + event
    JSON-lines stderr; `--progress log` dan `--quiet` (stderr
    bersih); anggaran waktu 1 dtk → 2 job karantina beralasan
    `budget_exceeded=2`; timeout pemindai 1 dtk → karantina
    `timeouts=1`; `--concurrency 0/33` galat sebelum sync.
- Regresi keamanan: fixture berbahaya tetap karantina; gerbang,
  baseline, dan override tidak disentuh PR2.

## Belum teruji / sisa

- Progress TTY di terminal manusia nyata (Windows/macOS/Linux):
  logika mode + format teruji unit, tampilan `\r` belum dilihat
  mata di terminal asli; validasi rilis berikutnya.
- Benchmark di mesin pengguna nyata (8/16 core, RAM longgar):
  angka sandbox ini hanya membuktikan arah skalabilitas dan
  biaya RAM per worker di mesin uji ini.
- PR3: inspect + baseline sync + routing negative/feedback +
  skema v2. PR4: Homebrew tap (repo manual pemilik +
  `HOMEBREW_TAP_TOKEN`), crates.io `phantomskill-*` +
  `phantomskill-cli`, validasi otomatis sesudah publish.
