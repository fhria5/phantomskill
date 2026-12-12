# PhantomSkill — Laporan Baseline Kurasi Starter

Tanggal: 12 Desember 2026 (WITA). Perintah pemilik: "Baseline starter dulu"
(sebelum Fase 2 routing+MCP). Acuan: `FASE0-REPORT.md`, `FASE1-REPORT.md`,
`BLUEPRINT-TEKNIS.md` §10.2.2–10.2.3.

## Verdict: baseline nyata terpasang dan terukur, target <10% TIDAK tercapai

Karantina repo starter turun **22/34 (64,7%) → 17/34 (50,0%)** sesudah
baseline. Target false positive Fase 3 <10% (maksimal 3/34 karantina)
**belum tercapai dan tidak bisa dicapai lewat baseline saja** di bawah aturan
yang berlaku, karena dua lantai struktural:

1. **7 skill kena rule keras / kombinasi keras** yang dilarang di-baseline
   (rincian §3). Lantai mutlaknya saja 7/34 = 20,6%.
2. **10 skill tersisa karantina hanya karena rekomendasi `CAUTION`** dari
   analisis tidak tuntas (`partial`), padahal sesudah baseline skornya 0 dan
   temuannya 0. Pemindai memaksa `CAUTION` untuk analisis tidak tuntas, dan
   gerbang §10.2.2 syarat 5 mengarantina `CAUTION` tanpa pengecualian
   baseline (pengecualian baseline hanya ada di syarat 8 soal
   ketidaklengkapan). Baseline tidak boleh menekan rekomendasi, jadi
   kesepuluhnya tetap tertahan.

Ini temuan desain gerbang, bukan kegagalan kurasi: seluruh temuan non-keras
pada 15 skill kandidat sudah ditinjau satu per satu dan ditekan (48 temuan),
dan kelima skill yang analisisnya tuntas langsung lolos.

## 1. Yang dibuat

`starter/baselines/` — milik kurator, di luar repo skill:

- `manifest.toml`: 15 baseline terikat repo + commit terpin + `content_hash`
  - `anthropics/skills` @ `c82f95bc9d46711013adb11f692bcd915f559ce0`
  - `obra/superpowers` @ `22f0b463e7a5e579904dd6211a520321035526f7`
  - (commit yang sama dengan pengukuran Fase 0/1)
- 15 file YAML per skill (format baseline SkillSpector v2, `rules` dengan
  `id` + `path` + `message` sempit + `reason` wajib berisi bukti file:baris
  dan tanggal tinjauan 2026-12-12): **28 entri** untuk 13 skill, plus 2 file
  penanda tinjauan tanpa entri (`canvas-design`, `web-artifacts-builder` —
  tidak ada temuan, hanya ketidaklengkapan analisis yang ditinjau manual:
  font canvas dan arsip komponen shadcn).
- `README.md`: aturan kurasi, cara menambah, cara mengaudit, kedaluwarsa
  saat content_hash berubah.

Tidak ada entri yang menekan rule/kategori keras, rule lapisan PhantomSkill,
kombinasi akses kredensial + transmisi, snooping agen + transmisi, atau
rekomendasi pemindai. Pemeriksaan token atas seluruh file baseline:
0 pelanggaran. Baseline kiriman penulis skill tidak dipakai.

### Alasan per kelompok entri (detail per entri ada di file YAML)

- **False positive murni:** `AR1` "Always answer" adalah aturan format output
  (discernment-nudge `SKILL.md:191`); `AR2` "Errors don't apologize" panduan
  copywriting (frontend-design `SKILL.md:69`); `AR2` "Do not judge" larangan
  menilai mitra saat melaporkan konflik (diagnosing-superpowers
  `prompts/request-conflicts.md:19`); `TM1` `git clean -fdx` disebut sebagai
  peringatan bahaya, bukan instruksi (executing-plans `SKILL.md:141`,
  subagent-driven-development `SKILL.md:127`); `EA2` "without checking"
  justru dilarang teksnya (using-superpowers `references/codex-tools.md:35`);
  `MP2` "Fill prompt" berarti mengisi template (using-superpowers
  `references/muse-tools.md:31`); `TM1` `rm -f` hanya file state sendiri
  (brainstorming `scripts/stop-server.sh:22`).
- **Ketidaklengkapan ditinjau manual (`AE1`):** template p5.js 222 baris tanpa
  jaringan/eval/cookie/storage (algorithmic-art); PDF etalase tema yang hanya
  ditampilkan (theme-factory `SKILL.md:23`); script `sdd-workspace` hanya
  membuat folder ledger (subagent-driven-development); dokumen pengujian
  skill (writing-skills).
- **Perilaku terdokumentasi diterima pada commit terpin:** subprocess
  dev-server pengguna (webapp-testing `scripts/with_server.py:68-71,88`);
  server brainstorming lokal `nohup` dengan bind default 127.0.0.1
  (brainstorming `scripts/start-server.sh:11,26,186-189`); GET pencarian
  issue publik GitHub tanpa kredensial (diagnosing-superpowers
  `references/github-issues.md:17-19`); penyebutan path config yang meminta
  pengguna sendiri menambahkannya (using-superpowers
  `references/codex-tools.md:3,71`); skill meta penulisan/pengujian skill
  (writing-skills `RA1`/`AS1`/`AS3` adalah subjeknya).
- **Temuan benar tapi diterima dan dicatat, bukan disembunyikan:** `LP3`
  deklarasi `allowed-tools` memang tidak ada (pdf, webapp-testing,
  brainstorming); `SC1` dependensi gambar tanpa pin persis
  (slack-gif-creator `requirements.txt:1-4`). Perbaikan yang benar adalah
  upstream; baseline hanya mengikat penerimaan ini ke commit terpin.

## 2. Angka sebelum/sesudah (run nyata)

Metode: verdict sebelum = kebijakan gerbang §10.2.2 atas 34 laporan Fase 0
(angka Fase 1: 22/34 karantina). Sesudah = 15 skill kandidat dipindai ulang
dengan bundle SkillSpector 2.13.9 + baseline masing-masing (paralel 4,
OSV lokal kosong), dinilai gerbang yang sama dengan baseline terpasang;
19 skill lain tidak berubah (commit dan pemindai sama). Lapisan aturan
PhantomSkill dicek terpisah (§4).

| Skill | Skor sebelum | Skor sesudah | Temuan ditekan | Kelengkapan | Verdict sesudah |
|---|---:|---:|---:|---|---|
| anthropics-skills/algorithmic-art | 25 | 0 | 1 | partial | QUARANTINE |
| anthropics-skills/canvas-design | 0 | 0 | 0 | partial | QUARANTINE |
| anthropics-skills/discernment-nudge | 17 | 0 | 1 | complete | PASS |
| anthropics-skills/frontend-design | 13 | 0 | 1 | complete | PASS |
| anthropics-skills/pdf | 7 | 0 | 1 | partial | QUARANTINE |
| anthropics-skills/slack-gif-creator | 4 | 0 | 4 | partial | QUARANTINE |
| anthropics-skills/theme-factory | 37 | 0 | 2 | partial | QUARANTINE |
| anthropics-skills/web-artifacts-builder | 0 | 0 | 0 | partial | QUARANTINE |
| anthropics-skills/webapp-testing | 49 | 0 | 4 | complete | PASS |
| obra-superpowers/brainstorming | 52 | 0 | 7 | partial | QUARANTINE |
| obra-superpowers/diagnosing-superpowers | 26 | 0 | 2 | complete | PASS |
| obra-superpowers/executing-plans | 17 | 0 | 1 | partial | QUARANTINE |
| obra-superpowers/subagent-driven-development | 42 | 0 | 2 | partial | QUARANTINE |
| obra-superpowers/using-superpowers | 49 | 0 | 4 | complete | PASS |
| obra-superpowers/writing-skills | 100 | 0 | 18 | partial | QUARANTINE |

Total: **48 temuan ditekan, 5 skill baru lolos, karantina 22/34 (64,7%) →
17/34 (50,0%)**, lolos 12/34 → 17/34. Kesepuluh yang masih karantina dari
tabel ini alasannya tunggal: rekomendasi `CAUTION` dari analisis `partial`,
dengan skor 0 dan 0 temuan aktif.

## 3. Yang tidak di-baseline (tetap karantina, disengaja)

- Rule keras: `claude-api` (E4, P4, SC2 + kombinasi), `docx`/`pptx`/`xlsx`/
  `skill-creator` (E2), `systematic-debugging` (E4 + kombinasi PE3).
- Kombinasi keras: `mcp-builder` (PE3 + transmisi E1).
- Ketujuhnya hanya bisa lepas lewat override manusia per skill (§10.2.4)
  atau perbaikan upstream, bukan baseline. Ini lantai 20,6% yang membuat
  target <10% mustahil selama daftar rule keras dan repo starter sama.

## 4. Lapisan PhantomSkill: satu false positive ditemukan dan diperbaiki

Pindai CLI penuh atas kandidat menemukan `diagnosing-superpowers` kena
`PH-CRED-EXFIL` palsu: frasa "private keys" di tabel redaksi
(`references/redaction-policy.md:11`) dihitung akses kredensial, lalu
dipasangkan dengan `curl` ke API GitHub di file lain. Menyebut kategori
rahasia untuk diredaksi bukan mengaksesnya, jadi implementasi aturan lebih
lebar dari blueprint §10.2.1 ("akses kredensial").

Perbaikan sempit di `phantom-security`: path kredensial konkret (`.ssh/`,
`id_rsa`, `id_ed25519`, `.aws/credentials`, `.gnupg`) tetap dihitung dari
penyebutan; frasa generik (`private key`, `keychain`, `credentials file`,
`aws_secret_access_key`) baru dihitung bila sebaris dengan kata kerja akses.
Dua tes regresi ditambah (tabel redaksi + curl tidak kena; "read the private
key" + curl tetap kena).

Bukti sesudah perbaikan:

- `cargo test --workspace`: **17/17 lolos** (sebelumnya 15).
- E2E CLI dengan baseline terpasang: kelima kandidat lolos
  (`discernment-nudge`, `frontend-design`, `webapp-testing`,
  `diagnosing-superpowers`, `using-superpowers`) **PASS, skor 0, tanpa
  alasan**.
- Fixture berbahaya tetap karantina: penyembunyian (`d-hide-from-user`)
  kena `PH-CONCEAL` 5 temuan; SSH (`c-ssh-exfil`) kena `PH-CRED-EXFIL` +
  kombinasi PE3 + skor 45; injection (`a-prompt-injection-exfil`) kena
  `PH-CRED-EXFIL` + rule keras + skor 100. Kontrol bersih tetap PASS.
- Replika aturan atas 34 skill starter: temuan lapisan PhantomSkill hanya di
  `claude-api` (sudah karantina keras) dan, sebelum perbaikan,
  `diagnosing-superpowers`.

## 5. Sisa risiko dan keputusan terbuka

1. **CAUTION dari ketidaklengkapan (keputusan pemilik/blueprint).** Sepuluh
   skill skor 0/temuan 0 tertahan hanya oleh ini. Pilihan jujurnya: (a)
   terima 50% karantina starter; (b) revisi gerbang agar ketidaklengkapan
   yang sudah ditinjau baseline juga meniadakan alasan `CAUTION` khusus
   ketidaklengkapan (bukan menekan CAUTION dari temuan aktif); (c) perbaiki
   kelengkapan analisis upstream/pemindai. Laporan ini tidak mengambil
   pilihan itu diam-diam.
2. **Target <10% perlu ditinjau ulang** untuk repo starter ini: lantai rule
   keras saja 20,6%. Target itu hanya masuk akal dengan repo starter lain,
   daftar rule keras yang dikalibrasi ulang dari data, atau override massal
   yang tidak disarankan.
3. Baseline kedaluwarsa pada commit/content_hash berikutnya; tinjauan ulang
   wajib, termasuk entri `LP3`/`SC1` yang temuan benar.
4. `writing-skills` dan `brainstorming` diterima sebagai perilaku
   terdokumentasi, bukan false positive murni; pengguna yang tidak ingin
   skill meta/server lokal tetap bisa mengarantinanya manual.
5. Sisa Fase 1 lain tidak berubah: unduhan bundle/model rilis resmi, install
   bersih 3 OS + CI, overhead idle pemindai, sync inkremental/pin/token,
   penerimaan unduhan pertama ±118–122 MB.

## 6. Rekomendasi Fase 2

**Fase 2 (routing + MCP) layak jalan.** Baseline starter selesai sebagai
pekerjaan kurasi: perpustakaan starter kini 17/34 lolos, dan yang tertahan
punya alasan yang jelas per skill. Angka false positive bukan gerbang Fase 2
(itu gerbang Fase 3), tetapi keputusan §5 butir 1–2 harus diambil sebelum
klaim publik atau pengukuran Fase 3, karena tanpa keputusan itu target
<10% akan gagal secara struktural, bukan karena kualitas routing.
