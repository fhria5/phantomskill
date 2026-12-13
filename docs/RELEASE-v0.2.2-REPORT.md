# Rilis PhantomSkill v0.2.2 — laporan (13 Des 2026)

Perintah pemilik 13 Des 2026 10:44 WITA. **v0.2.2 live:**
https://github.com/fhria5/phantomskill/releases/tag/v0.2.2
Catatan rilis Inggris jujur (batas karantina 23,5%, routing murni
~61%, sync 10–25 menit, Homebrew/Cargo belum tersedia).
Tidak ada promosi diposting, crates.io tidak dipublish, repo tap
tidak dibuat.

## Jalur rilis

- Tag `v0.2.2` di commit `773e870` (perfection pass `0d9d5d4` +
  penguatan workflow validasi). CI commit itu hijau.
- Workflow rilis run `49058211723`: build 4 target + agregasi hijau.
- Publish-assets run `49059099807`: 17 aset terunggah, homebrew
  dilewati jujur (secret belum ada). Job validate di run itu gagal
  di Windows saja: langkah baru data-dir junction gagal karena Git
  Bash mengubah `/J` (path conversion), bukan bug produk. Diperbaiki
  `MSYS_NO_PATHCONV=1` (commit `d46084f`), validasi diulang.

## Aset terverifikasi

17 aset: 13 paket (4 target × binary/scanner/model + baselines) +
`install.sh` + `install.ps1` + `manifest.json` + `SHA256SUMS`.
Manifest 13/13 dan SHA256SUMS 15/15 cocok dengan digest SHA-256
GitHub per aset. Total 3 paket per target:

- linux-x64 96.213.560 B (96,2 MB)
- linux-arm64 90.719.174 B (90,7 MB)
- macos-arm64 70.700.103 B (70,7 MB)
- windows-x64 70.932.977 B (70,9 MB)

## Uji mesin bersih 4/4 hijau

Run validasi ulang `49059825678` hijau keempat target
(linux-x64, linux-arm64, macos-arm64, windows-x64). Tiap target:
unduh aset rilis, verifikasi SHA256SUMS, ekstrak binary,
`init --yes` unduh terverifikasi dari rilis ini, doctor,
route `no_match` sebelum sync, sync fixture lokal, route benar,
lalu langkah baru v0.2.2:

- data-dir ber-symlink (junction di Windows): doctor + sync +
  route contoh resmi README "Design and build a landing page for
  a coffee shop" memilih fixture yang benar;
- MCP STDIO: `tools/list` memuat `phantom_route` dan
  `tools/call phantom_route` mengembalikan skill yang benar;
- installer resmi terpin `PHANTOMSKILL_VERSION=v0.2.2`
  (`install.sh` Unix, `install.ps1` Windows) memasang binary
  yang `--version`-nya jalan.

## Sisa manual pemilik

- Buat repo `fhria5/homebrew-tap` + secret `HOMEBREW_TAP_TOKEN`
  sendiri (jangan tempel token di chat), lalu formula diperbarui
  workflow.
- Publish crates.io topologis dengan token pemilik.
- `brew test` nyata di Mac.
- Promosi per kanal (paket di `docs/PROMOSI-V0.2.2.md`, menunjuk
  v0.2.2) — belum diposting, butuh persetujuan per kanal.
- Keputusan karantina starter 23,5%: longgarkan atau terima.
