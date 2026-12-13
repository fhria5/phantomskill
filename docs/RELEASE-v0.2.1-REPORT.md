# Rilis v0.2.0 / v0.2.1 — laporan (13 Des 2026)

- Tag v0.2.0: workflow rilis gagal agregasi 2 putaran (paket baselines
  beda byte antar OS; install.ps1 CRLF dari checkout Windows).
  Diperbaiki: mode tar dinormalkan, `.gitattributes` eol=lf, agregasi
  membandingkan isi tar + installer ternormalisasi CRLF. Run
  49050098279 hijau 4 target + agregasi, 17 aset terunggah.
- Uji mesin bersih v0.2.0 GAGAL 4/4: `init` online menolak redirect
  GitHub ke `release-assets.githubusercontent.com` (host baru, tidak
  ada di allowlist). v0.2.0 ditandai prerelease + peringatan di
  catatan rilis; jangan dipakai untuk init online.
- Perbaikan: host itu ditambah ke allowlist (checksum tetap
  diverifikasi sebelum ekstrak), versi 0.2.1, tes phantomskill-core
  lolos lokal, CI main hijau.
- Rilis v0.2.1: https://github.com/fhria5/phantomskill/releases/tag/v0.2.1
  Run rilis 49050996628 hijau; publish-assets 49051804862 hijau:
  publish, validasi mesin bersih 4/4 (init --yes --release-tag,
  doctor, sync fixture, route benar), Homebrew dilewati jujur
  (secret HOMEBREW_TAP_TOKEN belum ada, formula tidak diperbarui).
- 17 aset: 13 paket (.tar.gz Unix, .zip Windows, baselines .tar.gz)
  + install.sh/install.ps1 + manifest.json (schema /2) + SHA256SUMS.
  Total 3 paket per target: linux-x64 96.203.415 B, linux-arm64
  90.709.254 B, macos-arm64 70.689.196 B, windows-x64 70.921.162 B
  (tar.gz lebih besar dari tar.xz v0.1.3; itu harga format terkunci).
- Uji lokal Linux x64 dari aset live: install.sh rilis terunduh,
  init mengunduh scanner+model+baselines 87.966.356 B terverifikasi
  SHA-256, doctor hijau (scanner_hash_ok), `baseline sync
  --release-tag v0.2.1` jalan dari rilis live (entri sama dilewati
  sebagai skipped_hash_mismatch karena belum ada checkout skill,
  override tidak disentuh).
- Belum: publish crates.io (token pemilik), repo fhria5/homebrew-tap
  + secret HOMEBREW_TAP_TOKEN (manual pemilik), brew test di Mac,
  install orang baru, false positive starter 23,5% (keputusan pemilik).
