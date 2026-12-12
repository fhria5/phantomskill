# PR1 v0.2.0 — Zero-friction init + installer + baselines ikut rilis

Tanggal: 13 Desember 2026. Scope persis spec §8 PR1 (§1.1, §1.2, §1.3,
§5.1 butir 1+5, §6.4). Bukan PR2 (concurrency/progress), PR3
(inspect/baseline sync/routing/skema v2), PR4 (Homebrew/crates.io/
rename crate). Tidak ada tag/rilis dibuat.

## Keputusan terkunci yang dikunci ke spec

1. crates.io prefix `phantomskill-*`, crate binary `phantomskill-cli`,
   output `phantomskill`; rename di PR4, tidak di PR1.
2. Tap `fhria5/homebrew-tap` dibuat manual pemilik; workflow PR4
   memperbarui formula via secret `HOMEBREW_TAP_TOKEN`. PR1 tidak
   membuat repo/workflow tap.
3. Format paket `.tar.gz` semua Unix + `.zip` Windows x64, baselines
   `.tar.gz`. `.tar.xz` lama (v0.1.3) tetap diterima ekstrak jalur
   offline/kompatibilitas.
4. `init` polos: deteksi platform, ringkasan artefak+ukuran dari
   manifest rilis terbaru, konfirmasi interaktif [Y/n], unduh,
   verifikasi SHA-256 sebelum ekstrak. `--yes`/`-y` non-interaktif;
   tolak = tidak unduh, exit 1; non-TTY tanpa `--yes` = galat petunjuk
   `--yes` (paket tidak diunduh). `--offline` tanpa sumber
   scanner+model lengkap = galat petunjuk; arsip offline tetap wajib
   SHA-256 seperti sebelumnya.

## Yang berubah

- `phantom-core::target`: pemetaan OS/arch, macos-x64 ditolak jelas.
- `phantom-core::download`: reqwest blocking rustls yang sama dengan
  phantom-sync (tanpa dependensi eksternal baru; `reqwest` pindah ke
  workspace deps). Allowlist `github.com`,
  `objects.githubusercontent.com`, `api.github.com`; redirect maks 5
  dan hanya ke host allowlist; batas ukuran streaming (ukuran manifest
  + `update.max_package_mb` default 256, validasi 16..=1024);
  `.part` + verifikasi ukuran/SHA-256 sebelum rename; gagal = `.part`
  dihapus, tujuan lama utuh. Pengecualian sempit terdokumentasi:
  `file://` dan HTTP(S) loopback untuk uji/mirror lokal;
  `--manifest-url` HTTPS host allowlist, `--release-tag` pin.
- `phantom-core::dist`: manifest schema `phantomskill-manifest/2` +
  `release_tag` (manifest lama tanpa schema tetap terbaca), validasi
  entri fail-closed, `find(name, target)`/`require`, ekstrak
  `.tar.gz` + `.zip` (parser zip sempit stored/deflate + CRC, tanpa
  dependensi baru) + `.tar.xz` lama, batas ekstrak 4 GiB, ganti tujuan
  hanya sesudah ekstrak utuh (parkir-restore).
- `phantom-cli::init_download`: unduh+verifikasi semua paket dulu baru
  ekstrak (checksum salah tidak mengubah instalasi lama), idempoten
  hash cocok dilewati (termasuk arsip terverifikasi di
  `staging/downloads/` dipakai ulang), versi lebih baru tidak
  diturunkan diam-diam (kecuali `--force`), meta
  `scanner_version` asli dari manifest, `installed_release_tag`,
  audit `init_download` tanpa URL bertoken. Baselines wajib pada
  manifest schema /2, disimpan terverifikasi ke
  `baselines/curated/`; pemasangan penuh per skill = `baseline sync`
  PR3, tidak diimplementasikan di sini.
- `install.sh` / `install.ps1`: deteksi target (Intel Mac berhenti
  jujur), unduh manifest+paket binary, verifikasi SHA-256 sebelum
  ekstrak/jalan, pasang `~/.local/bin` /
  `%LOCALAPPDATA%\PhantomSkill\bin`, env
  `PHANTOMSKILL_INSTALL_DIR`/`VERSION`/`NO_INIT` (+
  `RELEASE_BASE_URL` mirror/uji), tidak edit PATH/`.bashrc`/registry,
  tidak sudo/admin, jalankan `init --yes --profile developer` kecuali
  `NO_INIT`, tidak menjalankan sync, `set -eu`, terbaca manusia.
  `install.sh` memakai `tar` bawaan; `install.ps1` `Expand-Archive`.
- `scripts/package-dist.sh`: paket `.tar.gz`/`.zip` deterministik,
  paket baselines `phantomskill-baselines-<version>.tar.gz`
  (terukur 5.345 byte untuk isi starter saat ini) entri
  `name=baselines target=any`, salin installer, manifest v2,
  SHA256SUMS termasuk installer.
- Workflow: `release.yml` agregasi 13 entri manifest + 2 installer
  (17 berkas, dedupe baselines/installer antar job + cek format);
  `publish-assets.yml` hitungan 13+2; `validate-release.yml` ekstrak
  format baru + `init --yes --release-tag` jalur resmi (dispatch
  manual tetap; otomatisasi = PR4); `ci.yml` job installer
  Ubuntu/macOS/Windows (`scripts/test-installer.py`).
- README/INSTALL: installer satu baris + risiko `curl | sh` +
  alternatif manual, format baru, angka v0.1.3 dilabeli apa adanya,
  tanpa klaim install <10 menit dan tanpa zero-runtime mutlak.
- Config delta hanya PR1: `update.max_package_mb`,
  `update.release_channel="stable"`.

## Tes nyata (lokal, sebelum push)

- `cargo fmt --all -- --check` lolos.
- `cargo clippy --workspace --all-targets -- -D warnings` lolos
  (offline; dependensi sama dengan lock lama).
- `cargo test --workspace`: 59 tes lolos, termasuk baru:
  target mapping + penolakan macos-x64; manifest validasi/duplikat/
  schema; allowlist + redirect host lain + redirect >5; batas ukuran
  streaming; checksum salah tujuan lama utuh; unduhan terputus tanpa
  `.part`/parsial; konfirmasi Y/n/default/--yes/non-TTY; banding versi
  + downgrade; zip terpasang + path traversal ditolak.
- Integrasi CLI server HTTP lokal: init e2e + idempoten (paket tidak
  diunduh ulang), checksum salah exit 1 tanpa ekstrak + instalasi lama
  utuh, terputus tanpa parsial, non-TTY tanpa `--yes` hanya manifest
  yang diambil, `--offline` tanpa arsip galat petunjuk, jalur arsip
  lama `.tar.gz` + `.tar.xz`.
- `scripts/test-installer.py` lokal Linux: pasang sukses
  (`NO_INIT=1`), checksum salah berhenti tanpa binary, tanpa
  `NO_INIT` menjalankan `init --yes --profile developer` (bukan sync);
  `sh -n install.sh` + `bash -n scripts/package-dist.sh` lolos.
  shellcheck tidak tersedia di sandbox; `install.ps1` belum dijalankan
  lokal (tidak ada pwsh) — diuji job CI Windows.
- Simulasi agregasi rilis 4 target lokal: 17 berkas, SHA256SUMS cocok,
  format per target benar.

## Belum teruji / sisa

- Mesin bersih 4 target lewat installer+init baru: butuh rilis
  berikutnya diterbitkan pemilik (tag + publish dispatch), lalu
  `validate-release.yml`. Bukan klaim PR1.
- Ukuran unduhan format `.tar.gz` nyata: baru dari manifest rilis
  berikutnya; angka 59–79 MB adalah v0.1.3.
- `install.ps1` di Windows nyata: job CI installer + validasi rilis.
- PR2: concurrency + progress. PR3: inspect + baseline sync +
  routing + skema v2. PR4: Homebrew tap (repo manual pemilik +
  `HOMEBREW_TAP_TOKEN`), crates.io `phantomskill-*` +
  `phantomskill-cli`, validasi otomatis sesudah publish.
