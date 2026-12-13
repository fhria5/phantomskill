# Perfection pass sebelum promosi — laporan (13 Des 2026)

Audit pengguna baru ujung ke ujung dari aset live v0.2.1 (installer,
init interaktif/`--yes`, sync starter terpin, baseline, route EN+ID,
inspect, MCP 4 tool) + audit README/INSTALL + riset syarat direktori.
Verdict awal: belum mulus untuk promosi. Semua temuan di bawah
diperbaiki di pohon kerja dan disiapkan sebagai **v0.2.2**; tag/rilis
menunggu izin pemilik. Tidak ada promosi diposting, crates.io tidak
dipublish, repo tap tidak dibuat.

## Angka audit v0.2.1 (Linux x64)

- Installer 59 dtk, unduhan total 96,2 MB, terpasang di disk 336 MB.
- Init interaktif `y` 54,2 dtk; ringkasan ukuran persis manifest.
- Sync starter 9 mnt 5 dtk (2 worker): 17 lolos / 18 karantina;
  sesudah `baseline sync --rescan` 134 dtk: 27 / 8 (22,9%).
- Route ID benar; route EN contoh lama salah pilih (lihat bawah).
- MCP status/search/load cepat; load karantina terblokir.

## Diperbaiki

1. **Data-dir ber-symlink** membuat scanner menolak semua skill
   (0/35) tanpa diagnosis, doctor tetap hijau, inspect menyarankan
   override. Sekarang path dikanonikalisasi, kegagalan scanner
   membuat sync/doctor exit 2 dengan diagnosis path/symlink.
2. **Nama tool MCP** disamakan: `phantom_route` (sebelumnya server
   mendaftarkan `phantomskill_route`, README menjanjikan
   `phantom_route`).
3. **Load karantina via MCP** kini `isError: true`, bukan sukses
   kosong.
4. **Installer**: langkah berikut memakai path absolut binary;
   kebutuhan disk terpasang ~350 MB disebut.
5. **Init**: ringkasan menyebut ruang disk terpasang; galat ENOSPC
   mendapat hint ruang disk.
6. **Inspect**: baseline sudah terpasang tapi tetap karantina tidak
   lagi disuruh pasang baseline; cabang scanner-error terpisah.
7. Ringkasan sync tidak dobel; urutan output baseline sync benar.
8. Deskripsi YAML block scalar (`>`, `|-`) diurai; `list` tidak lagi
   menampilkan penanda mentah.
9. Help subcommand/flag dilengkapi; contoh `--release-tag` menunjuk
   v0.2.1, bukan v0.2.0 yang rusak untuk init online.
10. Contoh route resmi diganti redaksi yang terverifikasi memilih
    `frontend-design` (0.89): "Design and build a landing page for a
    coffee shop". Bobot routing tidak diubah.
11. **Seluruh teks pengguna diterjemahkan ke Inggris** (CLI, help,
    installer, pesan error, deskripsi tool MCP). JSON, status DB,
    kamus jembatan ID→EN, dan logika gerbang tidak berubah.
12. **README/INSTALL diluruskan**: Homebrew/Cargo dinyatakan belum
    tersedia (sebelumnya ditulis seolah bisa dipakai), ukuran
    unduhan 71–96 MB v0.2.1.
13. `phantom_status` melaporkan `setup.ready` + `setup.next_steps`
    agar instalasi bundle direktori jujur soal init/sync pertama.
14. Persiapan direktori: `glama.json`, `.mcp.json`, `llms-install.md`,
    logo `assets/logo-400.png`, template bundle MCPB per platform +
    draf `server.json` registry di `packaging/` (belum disubmit).
15. `SECURITY.md` + `CONTRIBUTING.md`.

## Verifikasi

`cargo test --workspace` 114 lolos, fmt + clippy bersih,
`scripts/test-installer.py` OK, MCP STDIO live: 4 tool
`phantom_route/load/search/status`, load karantina isError.

## Sisa belum sempurna (keputusan pemilik / pekerjaan berikut)

- **Rilis v0.2.2 belum ditag** — rekomendasi: rilis patch dulu,
  promosi menunjuk v0.2.2, bukan v0.2.1 yang CLI-nya Indonesia dan
  tool MCP-nya tidak konsisten.
- Karantina starter 23,5%: longgarkan atau terima — belum diputuskan,
  gerbang tidak diubah.
- Routing kebutuhan murni held-out ~61% (ID 57,1% vs EN 64,3%);
  redaksi tanpa kata design/frontend masih bisa salah pilih.
- Sync pertama 10–25 menit, unduhan 71–96 MB, disk ~350 MB.
- Bundle `.mcpb` belum di-pack/diuji per platform; submit direktori
  (registry/Glama/Cline/Cursor) belum, per kanal butuh persetujuan.
- Homebrew tap + secret, publish crates.io, `brew test` Mac: manual
  pemilik.
- Install lewat agen oleh orang baru dan klien MCP selain Kiro CLI
  belum teruji.
