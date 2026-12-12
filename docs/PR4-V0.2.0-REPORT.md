# PR4 v0.2.0 — Distribusi: Homebrew + crates.io + dokumentasi rilis

Scope spec §5.1 butir 2–4, §5.2, §5.3, §5.4. Tanpa tag/rilis, tanpa
publish crates.io sungguhan, gerbang tidak dilonggarkan. Versi workspace
disiapkan **0.2.0** (`phantomskill --version` → `phantomskill 0.2.0`).

## Yang berubah

- **Rename crate** `phantom-*` → `phantomskill-*` (package + nama lib
  `phantomskill_*`); direktori tetap `crates/phantom-*` sesuai spec.
  Binary tetap `phantomskill`, dari crate `phantomskill-cli`.
  `release.yml` build `-p phantomskill-cli`.
- **Metadata crates.io** per crate: description, repository,
  keywords, categories, README per crate (README `phantomskill-cli`
  menyebut keras `cargo install` hanya binary, `init` tetap wajib).
  Dependensi internal kini `version = "0.2.0"` + `path` (syarat
  publish), versi terkunci bersama workspace.
- **Audit paket** `scripts/audit-packages.py`: metadata lengkap,
  dependensi internal berversi, daftar berkas paket bersih dari
  artefak fase/rahasia. Hasil lokal: 9 crate, 6–13 berkas per crate,
  bersih. Job CI baru `crates`: audit + uji formula +
  `cargo publish --dry-run -p phantomskill-core`.
- **Dry-run jujur**: `phantomskill-core` dry-run penuh lolos lokal
  (termasuk verifikasi build paket). Delapan crate lain **belum bisa**
  dry-run sebelum publish pertama — crates.io menolak karena
  `phantomskill-core` belum ada di registry (terbukti lokal, termasuk
  `--no-verify`). Publish nyata topologis manual pemilik:
  core → store/security/index/embed/sync → route → mcp → cli.
  Ketersediaan nama `phantomskill-*` baru terbukti saat publish
  pertama berhasil; tidak diklaim tersedia.
- **Homebrew**: `scripts/homebrew-formula.py` menghasilkan
  `Formula/phantomskill.rb` dari `manifest.json` rilis (macos-arm64,
  linux-x64, linux-arm64; URL + sha256 manifest; caveat `init` +
  Intel tidak didukung; `brew test` = `--version` + `doctor` tanpa
  scanner harus exit 2 — perilaku itu terverifikasi lokal pada binary
  0.2.0: exit 2, teks pemindai tidak ada/fail-closed).
  `scripts/test-homebrew-formula.py` uji kering fixture: formula
  lengkap + 5 penolakan (tag, versi beda, target kurang, sha256,
  format lama) lolos lokal dan di CI.
  Workflow `homebrew-tap.yml`: dispatch manual (default dry-run,
  formula jadi artefak) atau `workflow_call`; mode nyata tanpa secret
  `HOMEBREW_TAP_TOKEN` gagal jelas, kecuali `allow_skip` dari rantai
  publish (peringatan + ringkasan, formula tidak diperbarui — jujur,
  bukan diam). Repo tap tidak dibuat agen.
- **Validasi otomatis sesudah publish** (§5.1 butir 2):
  `validate-release.yml` kini reusable (`workflow_call`);
  `publish-assets.yml` sesudah unggah menjalankan validate mesin
  bersih 4 target + pembaruan formula Homebrew. Gerbang publikasi
  tetap manusia (tag + dispatch pemilik).
- **Pin longgar** (§5.1 butir 4): transitif PyInstaller per OS dan
  transitif huggingface-hub **dicatat eksplisit sebagai utang yang
  diterima**, tidak dibekukan tanpa bukti build per OS. Mitigasi yang
  sudah ada: SkillSpector `uv.lock --frozen`, PyInstaller/hooks/
  altgraph terpin versi, isi model terkunci SHA-256 per berkas,
  lib ONNX Runtime terkunci SHA-256 per target.
- **Dokumentasi**: README + INSTALL jalur Homebrew/cargo (dilabeli
  "from v0.2.0", keduanya hanya binary + `init` wajib);
  `docs/RELEASE-v0.2.0-NOTES.md` draf catatan rilis hanya klaim
  terukur PR1–PR3; spec status PR1–PR4 terimplementasi.

## Tes

- `cargo test --workspace`: **106 lulus** (sama PR3; rename tidak
  mengubah perilaku), fmt + clippy `-D warnings` bersih lokal.
- `python3 scripts/audit-packages.py`: lolos.
- `python3 scripts/test-homebrew-formula.py`: lolos.
- `cargo publish --dry-run -p phantomskill-core`: lolos lokal.
- YAML semua workflow valid.

## Kriteria rilis v0.2.0 (spec §8) — status

1. CI hijau penuh: dibuktikan run CI sesudah push PR4.
2. Mesin bersih 4 target lewat installer+init: **belum** — butuh aset
   v0.2.0 terbit; sesudah publish kini otomatis via rantai workflow.
3. Checksum 15 aset + checksum salah berhenti: mekanisme teruji
   PR1; angka aset v0.2.0 belum ada sebelum rilis.
4. Gerbang semantik tidak berubah: teruji PR2/PR3, 0 bocor.
5. Routing tidak regresi: Fase 3 85,1%, held-out 60,7% (PR3).
6. Migrasi DB v1→v2 + backup: teruji PR3.
7. Dokumentasi angka jujur: README/INSTALL/draf catatan rilis PR4.
8. Publikasi manual pemilik; Homebrew/crates.io keputusan sudah
   diambil, eksekusi menunggu aksi manual di bawah.

## Aksi manual pemilik tersisa

1. Buat repo `fhria5/homebrew-tap`, pasang secret
   `HOMEBREW_TAP_TOKEN` di repo phantomskill (jangan tempel di chat).
2. Tag `v0.2.0` + dispatch publish seperti pola sekarang; validasi
   mesin bersih + formula berjalan otomatis sesudah unggah.
3. Publish crates.io topologis dengan token crates.io sendiri
   (urutan di atas); nama baru terbukti tersedia saat itu.
4. `brew install` + `brew test` nyata di Mac arm64 sesudah tap ada.
