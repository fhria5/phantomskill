# PhantomSkill — Validasi sisa sesudah v0.1.0

Tanggal: 12 Desember 2026 malam. Perintah pemilik 20:07 WITA.
Gerbang false positive **tidak dilonggarkan** (keputusan pemilik belum
diambil), tidak ada promosi, tidak ada tag/rilis baru.

## 1. Uji mesin bersih per target (CI, aset rilis v0.1.0)

Workflow baru `.github/workflows/validate-release.yml`
(workflow_dispatch): runner bersih per target mengunduh aset rilis,
verifikasi SHA256SUMS, ekstrak binary, `init`, `doctor`, route sebelum
sync harus `no_match`, lalu sync fixture lokal 1 skill + index + route
harus memilih skill itu.

- Run 48973044646: linux-x64 ✅, linux-arm64 ✅, macos-arm64 ✅ penuh
  (termasuk sync fixture + route benar). windows-x64 ❌ di langkah
  ekstrak (`unzip` tidak ada di Git Bash runner) — bug workflow uji,
  diperbaiki memakai `python3 -m zipfile`.
- Run 48973712652: linux-x64 ✅, linux-arm64 ✅, macos-arm64 ✅.
  windows-x64 ❌ **bug produk nyata**: `init` menolak paket pemindai
  karena executable Windows bernama `skillspector.exe`, kode hanya
  mencari `skillspector`. Artinya **v0.1.0 Windows tidak bisa init
  dengan bundle pemindai resmi**. Diperbaiki di `phantom-cli`
  (cari `skillspector` dan `skillspector.exe`, init + doctor),
  tes workspace 32/32, clippy bersih, CI hijau (run 48974007721).
  Perbaikan mengubah binary → **perlu rilis v0.1.1**; belum ditag
  (menunggu pemilik). Uji bersih Windows baru bisa hijau sesudah
  v0.1.1 terbit.

## 2. Klien MCP nyata

- **Kiro CLI 3.3.0 terbukti penuh**: `phantom_status` (239 approved /
  12 karantina), `phantom_route` (top skor 0,79), `phantom_load`
  berhasil, total 24,6 dtk.
- Codex CLI: konfigurasi diterima (`enabled`), panggilan tool belum
  terbukti — 2× timeout 120 dtk karena Codex belum login dan gantung
  di koneksi modelnya, bukan di server MCP PhantomSkill.
- Claude Code, OpenCode, Cursor, Hermes: tidak tersedia/rusak di
  lingkungan, **belum teruji**. Klaim hanya boleh menyebut Kiro CLI.

## 3. Pin commit repo starter

Dulu sync mengikuti `main` bergerak dan `pin` di DB tidak pernah
dipakai. Sekarang:

- Starter terpin: anthropics/skills
  `c82f95bc9d46711013adb11f692bcd915f559ce0`, obra/superpowers
  `22f0b463e7a5e579904dd6211a520321035526f7` (commit yang baseline
  kurasinya ditinjau terhadapnya).
- Sync repo ber-pin mengunduh tarball commit persis itu dari
  codeload.github.com; pin bukan SHA 40-hex ditolak (fail-closed,
  tidak fallback ke main); path tarball keluar folder ditolak.
- Instalasi lama: baris starter belum terpin dipaksa ke pin saat
  sync berikutnya (audit tercatat); repo buatan user tidak disentuh.
- `starter/developer.toml` mencerminkan pin yang sama. Naik pin hanya
  lewat rilis baru sesudah tinjauan baseline ulang.
- Tes baru validasi pin/URL; workspace 32/32, CI hijau. Mengubah
  binary → ikut v0.1.1. Sync starter penuh dengan pin belum dijalankan
  ulang ujung ke ujung (angka yang diharapkan kembali 27/8 sesudah
  baseline, belum dibuktikan run baru).

## 4. Evaluasi kebutuhan murni (tanpa nama layanan)

Set baru terpisah, tidak digabung dengan 85,1% Fase 3: 60 tugas
(48 usable = 24 kebutuhan unik berpasangan EN/ID + 12 no_match),
jawaban dikunci sebelum routing, korpus Fase 3 yang sama
(239 approved).

| Kelompok | n | top-1 | top-3 |
|---|---:|---:|---:|
| EN | 24 | 75,0% | 83,3% |
| ID | 24 | 50,0% | 62,5% |
| Total usable | 48 | 62,5% | 72,9% |
| Starter saja | 36 | 72,2% | 86,1% |
| Composio saja | 12 | 33,3% | 33,3% |
| no_match benar | 12 | 10/12 | — |

Kebutuhan murni jauh lebih sulit (62,5% vs 85,1% set berbeda),
kesenjangan EN–ID nyata pada pasangan setara, dan skill korpus
bernama layanan hampir tak punya sinyal fungsi tanpa nama layanan
(batas metadata korpus). Penulis tugas melihat korpus (bias seleksi),
n kecil — angka ini **tidak** menggantikan klaim Fase 3 dan tidak
boleh dikutip sebagai angka umum.

## 5. Simulasi install lewat agen (bukan orang baru)

Folder kosong, HOME terisolasi, aset lokal v0.1.0 (unduh tidak
terukur): verifikasi+ekstrak ±1,2 dtk, init 7,0 dtk, sync starter
penuh 11 mnt 31,7 dtk, index 0,9 dtk, total ±11 mnt 41 dtk di luar
unduh. Klaim install <10 menit tetap tidak terbukti.

Temuan: tanpa baseline 17 lolos/18 karantina (51%) dan smoke test
resmi INSTALL menghasilkan `no_match`. INSTALL.md/README diperbaiki:
rename binary hasil `xz`, path absolut/PATH, `--version`, nama file
dari manifest, baseline ada di repo bukan aset rilis + contoh
pemetaan skill_id, ekspektasi karantina tanpa baseline, dan
`no_match` smoke test adalah perilaku gerbang yang diharapkan.

## Kesimpulan

- **Perlu v0.1.1**: perbaikan Windows `.exe` (v0.1.0 Windows rusak
  untuk init bundle resmi) + pin starter. Belum ditag.
- Terbukti baru: mesin bersih linux-x64/linux-arm64/macos-arm64
  penuh; MCP di Kiro CLI; pin starter di kode+tes+CI.
- Tetap belum terbukti: mesin bersih Windows (menunggu v0.1.1),
  Claude Code/OpenCode/Cursor/Hermes, install orang baru, sync
  starter terpin ujung ke ujung, false positive <10% (23,5% sesudah
  baseline; keputusan pelonggaran di pemilik).

## Rilis v0.1.1 (12 Des 2026, perintah pemilik 22:11 WITA)

Versi dinaikkan 0.1.1 (binary `--version` terbukti), CI hijau, tag
`v0.1.1`, workflow rilis run 48984541206 hijau 4 target + agregasi.
Artefak diunduh dan diverifikasi lokal: 12/12 paket `sha256sum -c` OK.
GitHub Release https://github.com/fhria5/phantomskill/releases/tag/v0.1.1
dengan 14 aset (12 paket + manifest.json + SHA256SUMS), digest cocok.

| Target | Total 3 paket (byte) |
|---|---:|
| linux-x64 | 78.796.948 |
| linux-arm64 | 72.752.380 |
| macos-arm64 | 58.881.788 |
| windows-x64 | 62.418.358 |

Uji mesin bersih v0.1.1 (run 48985930273, diulang 48986469015 dengan
diagnosis): linux-x64 ✅, linux-arm64 ✅, macos-arm64 ✅ penuh.
**windows-x64 ❌ di sync**: `init` sekarang hijau (bug `.exe` beres),
tetapi semua 36 skill dikarantina karena pemindai exit 2 tanpa
laporan. Akar masalah terbukti workflow diagnosis
48986777696: SkillSpector menolak `--output` di Windows
("Safe file output is unsupported on this platform", menyuruh
menangkap stdout). Jadi **v0.1.1 Windows init jalan, sync rusak**;
catatan rilis sudah diberi peringatan.

Perbaikan di `main` (belum dirilis): laporan JSON ditangkap dari
stdout di semua OS dan ditulis sendiri, stderr pemindai masuk alasan
karantina, path verbatim `\\?\` dilepas, variabel sistem Windows
diteruskan. Workflow diagnosis 48986951044 membuktikan bundle
pemindai Windows menghasilkan laporan JSON via stdout (exit 0,
13.222 byte) di environment penuh maupun bersih. Tes workspace
lolos. **Perlu v0.1.2** untuk mengirim perbaikan ini; belum ditag,
menunggu pemilik. Uji mesin bersih Windows baru bisa hijau sesudah
v0.1.2 terbit.

## Rilis v0.1.2 (12 Des 2026, perintah pemilik 22:48 WITA)

Versi 0.1.2, CI hijau (run 48987681164), tag `v0.1.2`, workflow
rilis run 48988075262 hijau 4 target + agregasi. GitHub Release
https://github.com/fhria5/phantomskill/releases/tag/v0.1.2 dengan
14 aset (12 paket + manifest.json + SHA256SUMS); artefak diunduh
lokal, 12/12 paket `sha256sum -c` OK, digest GitHub cocok manifest.

| Target | Total 3 paket (byte) |
|---|---:|
| linux-x64 | 78.805.580 |
| linux-arm64 | 72.758.012 |
| macos-arm64 | 58.887.308 |
| windows-x64 | 62.419.917 |

Uji mesin bersih v0.1.2 (run 48989518356): **keempat target hijau
penuh** — linux-x64 ✅, linux-arm64 ✅, macos-arm64 ✅,
windows-x64 ✅. Windows kini init, doctor, sync fixture, dan route
benar; bug sync v0.1.1 (SkillSpector menolak `--output` di Windows)
beres lewat penangkapan laporan JSON dari stdout. Pengguna Windows
v0.1.0/v0.1.1 harus pindah ke v0.1.2.

Tetap belum terbukti: klien MCP selain Kiro CLI, install lewat agen
oleh orang baru, sync starter terpin ujung ke ujung penuh, false
positive starter <10% (23,5%; keputusan pelonggaran di pemilik,
gerbang tidak dilonggarkan).
