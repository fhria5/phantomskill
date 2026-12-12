# PhantomSkill — Routing kebutuhan murni + Indonesia

Tanggal: 12 Desember 2026 malam. Pilihan pemilik 23:34 WITA.
v0.1.2 live; pekerjaan ini belum ditag/dirilis. Gerbang keamanan tidak
dilonggarkan, tidak ada promosi.

## Metode dan catatan kejujuran set tugas

Set kebutuhan murni lama (60 tugas, top-1 62,5% di
`VALIDASI-SISA-REPORT.md`) artefaknya tidak tersimpan di repo/lokal,
jadi disusun ulang setara: 24 kebutuhan unik berpasangan EN/ID
(18 starter + 6 korpus layanan) + 12 no_match, tanpa menyebut nama
layanan, jawaban dikunci di file sebelum routing dijalankan.
Baseline set susunan ulang ini 64,6% — dekat angka lama 62,5%, bukan
set yang sama, tidak diklaim sama.

Set held-out baru terpisah: 14 kebutuhan berpasangan EN/ID + 8
no_match, tidak dipakai menyetel kamus/ambang (satu pengecualian
dicatat: dua tugas pertama sempat terlihat di keluaran baseline;
entri kamus yang berasal dari kata held-out dihapus sebelum eval
final). Korpus sama dengan Fase 3: 239 approved / 12 karantina.
Eval lewat MCP STDIO persisten, binary debug (perilaku routing sama;
angka latensi tidak diukur di sini).

## Diagnosis (sebelum perubahan)

Set murni baseline: top-1 31/48 (64,6%), EN 21/24 (87,5%),
ID 10/24 (41,7%), top-3 33/48, no_match benar 7/12.

- **14 dari 17 miss adalah tugas Indonesia.** Sebab dominan bukan
  ambang/pendamping: kamus jembatan ID→EN tidak punya kosakata
  teknis/kerja umum (pindaian, peramban, tangkapan layar, proposal,
  umpan balik, pesaing, kelola, rekrutmen, pemasaran, transaksi,
  karyawan, dst), dan afiks Indonesia (pemeriksaannya, mengklaim,
  gabungkan) tidak mencapai kata dasar di kamus.
- Teks embedding tugas hasil ekspansi berupa daftar token alfabetis
  (BTreeSet) — mengencerkan makna bagi model kecil berorientasi
  Inggris (AllMiniLML6V2Q).
- Miss EN adalah kebingungan antar-skill bersaudara
  (executing-plans vs requesting-code-review, doc-coauthoring vs
  internal-comms, pdf vs text-to-pdf): deskripsi mirip, sinyal fungsi
  dari isi SKILL.md belum terindeks.
- Skill korpus bernama layanan: 196/212 deskripsinya templat generik
  "Automate X tasks via Rube MCP" dan badannya pun templat yang sama
  (judul langkah identik di 188 skill) — batas metadata korpus,
  tidak bisa diperbaiki indeks apa pun tanpa nama layanan.

## Perubahan

1. **Kamus jembatan ID→EN diperluas** dengan kosakata teknis/kerja
   umum (bukan daftar jawaban korpus), **stemming afiks kasar**
   (akhiran -nya/-kan/-an/-i, awalan me-/meng-/ber-/ter-/pe-/di-/dst,
   termasuk konsonan yang ditelan meN-: menulis→tulis) untuk
   pencarian kamus, dengan kecocokan persis menang atas stemming
   (ruangan=room, bukan ruang=workspace — regresi no_match monstera
   yang tertangkap dan diperbaiki).
2. **Teks embedding tugas diterjemahkan kata demi kata** (urutan
   dipertahankan), menggantikan daftar token alfabetis.
3. **Indeks kemampuan dari isi SKILL.md**: judul bagian spesifik
   (##/###, judul generik Setup/Usage/langkah templat dibuang, maks
   12 frasa) disimpan di tabel `skill_capabilities` saat sync,
   di-backfill dari cache untuk instalasi lama saat `index`, dipakai
   lapis keyword (bobot 1,5) dan trigger frasa (rasio ≥0,6).
   **Kemampuan sengaja tidak masuk teks embedding**: percobaan itu
   menurunkan top-1 murni 83,3% → 60,4% (judul mengencerkan
   deskripsi), lalu dicabut dan dicatat di kode.
4. Model embedding tidak diganti: delta unduhan **0 MB** (hanya kode
   + kamus, beberapa KB di binary). Model multibahasa lebih besar
   tidak diperlukan untuk kenaikan ini dan tidak diuji.

Hasil bertahap set murni: baseline 64,6% → kamus+stemming+terjemahan
83,3% (ID 79,2%) → +indeks kemampuan keyword/trigger 87,5% →
+kecocokan persis atas stemming **89,6%**.

## Hasil sebelum/sesudah

| Set | top-1 sebelum | top-1 sesudah | top-3 sesudah | EN | ID | no_match benar |
|---|---:|---:|---:|---:|---:|---:|
| Kebutuhan murni (48) | 31/48 = 64,6% | **43/48 = 89,6%** | 45/48 = 93,8% | 22/24 = 91,7% | 21/24 = 87,5% | 7/12 → 7/12 |
| Held-out (28) | 13/28 = 46,4% | **17/28 = 60,7%** | 20/28 = 71,4% | 9/14 = 64,3% | 8/14 = 57,1% | 6/8 → 5/8 |
| Fase 3 usable (47) | 40/47 = 85,1% | **40/47 = 85,1%** | 44/47 = 93,6% | 23/27 = 85,2% | 17/20 = 85,0% | 7/10 → 8/10 |

- Held-out naik terutama ID (28,6% → 57,1%); EN held-out top-1 tetap
  64,3% (top-3 71,4% → 78,6%). Generalisasi ada tapi tidak sebesar
  set yang terlihat saat menyetel — angka held-out yang jujur untuk
  kebutuhan murni adalah ±61%, bukan 89,6%.
- Fase 3 tidak regresi: top-1/top-3 identik, no_match membaik satu.
- Karantina: **0 bocor** di semua set sebelum dan sesudah, termasuk
  11 tugas target karantina Fase 3. Gerbang tidak disentuh.
- Sisa no_match salah pilih tetap ada (mis. fotosintesis →
  simple-analytics, haiku → writing-skills): router masih bisa
  memaksakan skill di luar domain; tidak disembunyikan.
- `cargo test --workspace` lolos (termasuk tes baru ekstraksi
  kemampuan + afiks ID), clippy `-D warnings` bersih.

## Klaim

Boleh (dengan konteks): "Routing Indonesia kebutuhan murni membaik
terukur pada set uji berpasangan (ID 41,7% → 87,5% set terlihat,
28,6% → 57,1% held-out), tanpa regresi set Fase 3 dan tanpa skill
karantina bocor."

Tidak boleh: "top-1 kebutuhan murni 89,6%" sebagai angka umum
(held-out 60,7%); "Indonesia setara Inggris" sebagai klaim umum
(held-out ID 57,1% vs EN 64,3%, n kecil); klaim lama yang dilarang
Fase 3 tetap dilarang.

## Layak v0.1.3?

Ya, sebagai rilis perbaikan routing: perubahan hanya kode+kamus,
delta unduhan ~0, tanpa regresi Fase 3, held-out membaik. Belum
ditag — menunggu keputusan pemilik. Sesudah rilis, uji mesin bersih
4 target perlu diulang seperti v0.1.2.

## Rilis v0.1.3 (13 Des 2026)

Terbit: https://github.com/fhria5/phantomskill/releases/tag/v0.1.3
CI hijau (run 48994341215), workflow rilis hijau 4 target +
agregasi (run 48994620764), 14 aset (12 paket + manifest.json +
SHA256SUMS), 12/12 `sha256sum -c` OK lokal, digest GitHub cocok
SHA256SUMS. Ukuran total 3 paket per target: linux-x64
78.814.424 B (78,8 MB), linux-arm64 72.765.912 B (72,7 MB),
macos-arm64 58.893.012 B (58,9 MB), windows-x64 62.448.832 B
(62,4 MB). Uji mesin bersih v0.1.3 (run 48996315579): keempat
target hijau penuh. Catatan rilis mengutip held-out ±61%, bukan
89,6% sebagai klaim umum; Indonesia membaik, belum setara Inggris.

Sisa jujur: klien MCP selain Kiro CLI belum terbukti, install
lewat agen oleh orang baru belum diuji, sync starter terpin ujung
ke ujung penuh belum, false positive starter 23,5% vs target
<10% (keputusan pelonggaran di pemilik; gerbang tidak
dilonggarkan).
