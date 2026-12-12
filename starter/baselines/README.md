# Baseline kurasi starter

File suppression SkillSpector milik kurator PhantomSkill untuk repo starter
(`anthropics/skills`, `obra/superpowers`) pada commit terpin di
`manifest.toml`. Bukan bundel skill dan bukan baseline kiriman penulis skill;
baseline dari dalam repo skill tidak pernah dipakai.

## Aturan

- Satu file YAML per skill, format baseline SkillSpector v2 (`rules` dengan
  `id` + `path` + `message` sesempit mungkin + `reason` wajib).
- Setiap entri wajib menyebut temuan, alasan aman/diterima, dan bukti
  file:baris pada commit terpin, plus tanggal tinjauan.
- Dilarang menekan rule/kategori keras gerbang, rule lapisan PhantomSkill,
  kombinasi akses kredensial + transmisi, snooping agen + transmisi, atau
  rekomendasi pemindai. `validate_baseline` menolak file yang memuat rule
  keras; sisanya adalah aturan kurasi yang diaudit di laporan.
- Terikat `content_hash` di `manifest.toml`: isi skill berubah, baseline
  kedaluwarsa dan skill dipindai ulang tanpa baseline lama sampai ditinjau
  ulang. Commit baru repo starter wajib tinjauan ulang, bukan perpanjangan
  otomatis.
- Dua file tanpa entri (`canvas-design`, `web-artifacts-builder`) adalah
  penanda tinjauan ketidaklengkapan analisis; tidak ada temuan yang ditekan.

## Menambah / mengaudit

1. Pindai skill pada commit terpin, baca tiap temuan di file sumbernya.
2. Tulis entri hanya untuk temuan yang terbukti false positive atau perilaku
   terdokumentasi yang diterima; temuan keras tidak masuk baseline.
3. Perbarui `manifest.toml` (commit, content_hash, jumlah entri, tanggal).
4. Pasang ke instalasi lokal dengan `phantomskill baseline sync`
   (paket rilis terverifikasi SHA-256; `--from-dir starter/baselines`
   untuk folder ini langsung) atau per skill dengan
   `phantomskill baseline add <skill_id> <file.yaml> --reason "<alasan>"`,
   lalu pindai ulang dan catat angka sebelum/sesudah. `baseline sync`
   hanya memasang entri yang content_hash-nya cocok, tidak menimpa
   baseline pengguna, dan tidak menyentuh override.
5. Audit berkala bersama daftar starter: cocokkan content_hash, baca ulang
   alasan tiap entri, hapus entri yang alasannya tidak lagi berlaku.

Laporan pengukuran: `docs/BASELINE-STARTER-REPORT.md`.
