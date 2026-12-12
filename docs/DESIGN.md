# Skill Router: Dokumen Desain Cara Kerja

Status: desain, belum dibangun. Tanggal: 12 Desember 2026.

Produk: router skill untuk agen AI. Saat pengguna ngoding, router membaca tugas dan konteks proyek, lalu memuat hanya skill yang cocok ke agen. Skill diambil dari repositori GitHub, dipindai keamanannya dengan NVIDIA SkillSpector, disimpan sebagai cache lokal, dan routing berjalan offline dari cache itu.

Model: open source di GitHub, tidak dijual. Jalan penuh di mesin pengguna, tanpa phone-home ke server siapa pun. Cara install utama: pengguna membagikan link repo ini ke agen AI-nya (Claude Code, OpenCode, Hermes, dan sejenisnya) dan menyuruh agen meng-install-nya. Cara manual tetap didukung: download satu binary dari rilis GitHub, jalankan sendiri.

## 1. Masalah dan nilai adopsi

### Masalah

Perpustakaan skill agen AI tumbuh cepat. Pengguna yang serius bisa punya ratusan skill. Cara yang umum sekarang punya dua pilihan buruk:

1. Semua deskripsi skill dimuat ke konteks agen di setiap sesi, supaya agen tahu skill apa saja yang ada. Deskripsi itu memakan jendela konteks terus-menerus, termasuk untuk skill yang tidak pernah dipakai pada tugas itu.
2. Pengguna mengingat dan menyebut nama skill sendiri setiap kali. Ini tidak scalable dan skill yang bagus jadi tidak terpakai karena terlupa.

Memuat semua isi skill sekaligus bukan pilihan: isinya terlalu besar untuk jendela konteks mana pun.

### Angka hasil pengukuran

Produk ini tidak membawa skill apa pun, termasuk skill buatan pengelola proyek. Semua skill diambil pengguna langsung dari GitHub. Karena itu angka skala di dokumen ini diukur dari repo skill publik di GitHub, bukan dari koleksi siapa pun.

Pengukuran dilakukan 12 Desember 2026 pada tiga repo publik, diambil dengan clone dangkal pada commit yang disebut. Metode: membaca semua file `SKILL.md`, menghitung byte dan karakter isi penuh serta karakter deskripsi di frontmatter YAML, lalu mengestimasi token dengan aturan kasar 4 karakter per token. Estimasi ini kasar; token sebenarnya tergantung tokenizer model, tapi cukup untuk perbandingan skala.

| Repo publik | Commit | Jumlah skill | Estimasi token semua deskripsi | Estimasi token semua isi | Isi per skill, median |
|---|---|---|---|---|---|
| anthropics/skills (repo skill resmi Anthropic) | c82f95b, 4 Des 2026 | 19 | sekitar 1.600 | sekitar 77.000 | sekitar 2.340 token |
| obra/superpowers (repo komunitas) | 22f0b46, 3 Nov 2026 | 15 | sekitar 580 | sekitar 35.600 | sekitar 1.930 token |
| ComposioHQ/awesome-claude-skills (koleksi komunitas besar) | be2a406, 24 Jul 2026 | 864 | sekitar 23.600 | sekitar 743.000 | sekitar 740 token |

Rata-rata deskripsi per skill pada tiga repo itu berkisar 109 sampai 334 karakter. Pengguna yang menyinkronkan beberapa repo rekomendasi sekaligus mudah mencapai ratusan skill, dan pada skala itu deskripsinya saja sudah puluhan ribu token. Memuat semua isi skill sekaligus mustahil di jendela konteks mana pun.

Catatan jujur: ketiga repo contoh ini semua skill-nya punya deskripsi frontmatter. Repo lain di GitHub tidak selalu serapi itu; kualitas metadata memang tidak seragam. Router harus tahan terhadap skill tanpa deskripsi (lihat bagian 4.1).

### Skenario hemat token

Dengan skala repo publik di atas:

- Cara umum (semua deskripsi selalu di konteks): pada koleksi 864 skill, sekitar 23.600 token terpakai terus sebelum tugas apa pun dikerjakan, dan agen masih harus membaca isi skill yang dipilih di atas itu. Pada perpustakaan 100 skill pun deskripsinya sudah ribuan token permanen.
- Cara router: biaya tetap di konteks mendekati nol (hanya deskripsi tool MCP router yang kecil). Saat tugas datang, router memuat 1 sampai 3 skill yang cocok. Untuk skill ukuran median repo contoh, itu sekitar 740 sampai 7.000 token, tergantung repo asal dan jumlah skill terpilih. Skill yang tidak relevan tidak pernah masuk konteks.

Jadi penghematannya ada di dua tempat: deskripsi ratusan skill tidak lagi menempati konteks secara permanen, dan isi skill yang dimuat hanya yang benar-benar dipakai. Konteks yang lebih bersih juga membuat agen lebih fokus pada aturan yang relevan.

Batas jujur klaim ini: prompt caching di beberapa penyedia model membuat prefix konteks yang statis lebih murah dari harga token penuh, jadi penghematan biaya uang tidak selalu sebesar penghematan token. Yang tetap nyata adalah jendela konteks yang bebas dan fokus agen. Klaim publik proyek harus menyebut ini apa adanya (lihat bagian 13).

### Nilai adopsi

1. Hemat token dan konteks bersih, seperti dihitung di atas.
2. Pengguna tidak perlu ingat nama skill. Skill yang tepat datang sendiri mengikuti tugas dan proyek.
3. Gerbang keamanan wajib: setiap skill dari GitHub dipindai NVIDIA SkillSpector sebelum boleh dimuat. Skill yang gagal masuk karantina dan tidak pernah dipilih router. Ini pembeda produk, karena mengambil skill dari repo sembarangan memang berisiko (lihat bagian 6).
4. Kurasi daftar repo: pengguna tidak perlu berburu repo skill sendiri. Daftar repo rekomendasi per profesi sudah ditinjau pengelola proyek, lengkap dengan catatan lisensi tiap repo. Yang ditawarkan proyek ini adalah router-nya, gerbang keamanannya, hemat tokennya, dan kurasi daftar repo ini, bukan koleksi skill siapa pun.
5. Mandiri dan terbuka: open source, gratis dipakai, jalan di mesin pengguna, offline setelah sinkronisasi, tanpa langganan, tanpa akun, dan tanpa data yang dikirim ke server siapa pun. Siapa pun bisa membaca kodenya, memeriksa gerbang keamanannya, dan ikut berkontribusi.

## 2. Bentuk produk

- Repo publik di GitHub berisi kode sumber, dokumentasi, daftar repo rekomendasi, dan file petunjuk install untuk agen (bagian 10). Rilis GitHub menyediakan satu binary untuk Windows, macOS, dan Linux, lengkap dengan checksum. Tanpa Docker, tanpa Node, tanpa akun.
- Di dalam binary yang sama ada dua peran:
  - MCP server: cara utama agen memakai router. Klien MCP seperti Claude Code dan Cursor memanggil tool router saat menerima tugas.
  - CLI pendamping: untuk sinkronisasi repo, melihat daftar skill, hasil pindai, karantina, dan pengaturan, dari terminal.
- Produk tidak membawa skill apa pun di dalamnya, termasuk skill buatan pengelola proyek. Yang dibawa produk hanya daftar alamat repo GitHub rekomendasi. Semua isi skill diambil pengguna langsung dari GitHub ke mesinnya (bagian 3), jadi produk tidak mendistribusikan ulang skill siapa pun.
- Tidak ada kunci lisensi dan tidak ada aktivasi. Produk open source; siapa pun boleh memakai, mengubah, dan menyebarkannya sesuai lisensi proyek (bagian 11).

## 3. Sumber skill: GitHub

Skill bukan bawaan produk sama sekali. Satu-satunya sumbernya repositori GitHub:

1. Daftar repo rekomendasi (starter list) disediakan supaya pengguna langsung jalan setelah instalasi. Isinya alamat repo skill publik yang sudah ditinjau pengelola proyek, lengkap dengan catatan lisensi tiap repo, bukan isi skill-nya. Kurasi pengelola proyek berhenti di daftar alamat ini.
2. Pengguna bisa menambah repo GitHub sendiri: repo publik langsung, repo privat dengan token GitHub milik pengguna sendiri. Token itu disimpan lokal di mesin pengguna dan hanya dipakai untuk mengambil repo tersebut.
3. Sinkronisasi: router mengambil skill dari repo (clone atau pull), menyimpannya sebagai cache lokal di mesin pengguna, lalu semua routing berjalan offline dari cache. Sinkronisasi ulang hanya atas permintaan pengguna atau terjadwal (misalnya mingguan), bukan setiap tugas. Satu-satunya pihak yang dihubungi saat sinkronisasi adalah GitHub. Tidak ada koneksi ke server pengelola proyek.
4. Setiap skill yang masuk cache wajib melewati gerbang keamanan SkillSpector sebelum diindeks (bagian 6). Skill yang belum lolos pindai tidak pernah dipilih router, apa pun alasannya.
5. Lisensi tiap skill ditampilkan dari repo asalnya di daftar skill, supaya pengguna tahu hak pakainya. Karena skill diambil langsung dari GitHub ke mesin pengguna, produk tidak mendistribusikan ulang skill pihak ketiga.

Struktur repo yang didukung: repo berisi satu skill (SKILL.md di akar) atau banyak skill (folder `skills/` berisi subfolder per skill). Router mendeteksi keduanya saat sinkronisasi.

## 4. Arsitektur komponen

### 4.1 Format skill

Skill adalah folder berisi `SKILL.md` dengan frontmatter YAML. Format yang sudah umum dipakai repo skill publik di GitHub, contohnya:

```yaml
---
name: frontend-design
description: "Guidance for distinctive, intentional visual design when building new UI or reshaping an existing one."
allowed-tools: Read Write Edit Glob Grep
---
```

Router membaca frontmatter itu dan menambahkan metadata hasil olahannya sendiri di indeks lokal, tanpa mengubah file skill:

- nama, deskripsi, allowed-tools dari frontmatter;
- pemicu (trigger): kata dan frasa yang menandakan skill ini relevan, diambil dari deskripsi dan, bila ada, field pemicu eksplisit;
- tag: kategori seperti ui, copywriting, keamanan, data;
- estimasi token isi skill, dihitung saat pengindeksan;
- asal: repo GitHub, commit, tanggal sinkronisasi, lisensi repo;
- status keamanan: skor risiko SkillSpector, label keparahan, tanggal pindai, lolos atau karantina.

Skill tanpa deskripsi frontmatter tetap diindeks dari judul dan paragraf pertama isinya, dengan tanda metadata tidak lengkap. Skill seperti itu skor pencocokannya lebih rendah secara alami.

### 4.2 Komponen

1. Penyinkron (syncer): mengambil repo GitHub ke cache lokal, mendeteksi skill baru, berubah, dan hilang. Perubahan dideteksi dari hash isi, bukan hanya tanggal.
2. Pemindai keamanan: menjalankan NVIDIA SkillSpector pada setiap skill baru atau berubah, menyimpan laporan, dan menentukan lolos atau karantina (bagian 6).
3. Pengindeks (indexer): membangun indeks lokal dari skill yang lolos: metadata, pemicu, tag, estimasi token, dan vektor embedding deskripsi yang dihitung lokal.
4. Pencocok (matcher): menerima tugas dan konteks proyek, memberi skor ke skill yang lolos, memilih yang terbaik dalam batas anggaran token (bagian 5 dan 7).
5. Pemuat (loader): mengembalikan isi skill terpilih ke agen lewat MCP, bertahap: ringkasan dulu, isi penuh saat agen memintanya.
6. Penyimpan umpan balik lokal: mencatat pilihan pengguna (skill yang diterima, ditolak, atau diganti manual) di mesin pengguna, untuk memperbaiki pencocokan berikutnya. Data ini tidak pernah dikirim keluar.

Semua komponen jalan lokal. Satu-satunya akses jaringan adalah sinkronisasi ke GitHub dan, bila pengguna mengaktifkannya sendiri, tahap pindai LLM opsional dengan kunci API milik pengguna (bagian 6.3).


## 5. Cara kerja langkah demi langkah

1. Tugas masuk. Pengguna memberi tugas ke agen, misalnya "buatkan landing page untuk produk ini". Agen memanggil tool MCP router dengan teks tugas dan, bila tersedia, ringkasan konteks proyek.
2. Baca konteks proyek. Router menggabungkan teks tugas dengan profil proyek yang sudah dibuat sebelumnya (bagian 8): jenis proyek, bahasa dan framework, folder yang sedang dikerjakan. Bila profil belum ada, router membuat profil ringan dari struktur folder saat itu juga.
3. Pencocokan. Matcher memberi skor ke semua skill yang lolos pindai keamanan. Skill karantina tidak ikut dinilai sama sekali.
4. Skor keyakinan. Bila skill teratas melewati ambang yakin dan jaraknya jelas dari peringkat berikutnya, skill itu langsung dipilih. Bila ragu (skor rendah atau beberapa skill berdekatan), router mengembalikan usul 2 sampai 3 pilihan beserta alasan singkatnya, dan pengguna atau agen yang memutuskan. Tidak ada skill yang nyelonong masuk saat router ragu.
5. Pemuatan bertahap. Yang dikembalikan pertama adalah nama, deskripsi, alasan dipilih, dan estimasi token. Isi penuh skill dimuat saat agen memintanya untuk mulai bekerja. Dengan begitu tugas yang ternyata tidak butuh skill tidak membayar token isi skill.
6. Batas anggaran token per tugas. Router punya batas bawaan jumlah skill dan total token isi per tugas (misalnya maksimal 3 skill dan maksimal sekitar 6.000 token, bisa diatur pengguna). Bila skill terbaik saja sudah melewati batas, router memberi tahu dan menawarkan pilihan, bukan memuat diam-diam.
7. Umpan balik. Pilihan akhir pengguna dicatat lokal: skill yang dipakai, usul yang ditolak, skill yang dimuat manual. Catatan ini menggeser skor pencocokan berikutnya untuk tugas dan proyek serupa (bagian 7.4).

Contoh alur: tugas "buatkan landing page" pada proyek web. Router membaca profil proyek (web, frontend), mencocokkan, dan memilih skill desain frontend dari repo yang tersinkron. Agen menerima skill itu saja, bukan ratusan deskripsi. Tugas berikutnya "tulis caption promo" memilih skill copywriting, dan skill desain tidak ikut dimuat.

## 6. Gerbang keamanan: NVIDIA SkillSpector

Mengambil skill dari GitHub berarti menjalankan instruksi dari orang asing di dalam agen. Risikonya nyata: riset yang dikutip dokumentasi SkillSpector menemukan 26,1% skill mengandung kerentanan dan 5,2% menunjukkan niat jahat, dari studi 42.447 skill. Studi Snyk ToxicSkills menemukan 36% skill bermasalah. Angka ini dikutip apa adanya dari sumbernya dan tidak dibesar-besarkan.

Karena itu pemindaian keamanan adalah syarat wajib, bukan fitur tambahan.

### 6.1 Alatnya

NVIDIA SkillSpector adalah pemindai keamanan open-source berlisensi Apache 2.0 untuk skill agen AI (repo github.com/NVIDIA/SkillSpector, dokumentasi docs.nvidia.com/skills/scanning-agent-skills). Lisensi Apache 2.0 mengizinkan pemakaian dan penyebaran ulang, jadi alat ini boleh dibundel atau dipanggil dari proyek open source ini.

Cakupannya 64 sampai 68 pola kerentanan di 16 sampai 17 kategori, antara lain prompt injection, data exfiltration, privilege escalation, supply chain, excessive agency, system prompt leakage, memory poisoning, tool misuse, rogue-agent behavior, trigger abuse, pola kode berbahaya, taint tracking, tanda tangan YARA, MCP least privilege, dan MCP tool poisoning. Ada lookup CVE langsung lewat OSV.dev dengan cadangan offline.

SkillSpector memindai repo Git, URL, zip, direktori, atau satu file SKILL.md, termasuk mode rekursif untuk folder skills. Contoh perintah: `skillspector scan ./my-skill/` dan `skillspector scan https://github.com/user/my-skill`.

### 6.2 Alur gerbang

1. Skill diambil dari GitHub ke area penampung (staging) di cache lokal. Belum diindeks, belum bisa dipilih.
2. SkillSpector memindai skill itu. Hasilnya skor risiko 0 sampai 100 dengan label keparahan, plus daftar temuan.
3. Yang lolos ambang kebijakan (6.4) masuk indeks dan boleh dipilih router.
4. Yang gagal masuk karantina: tidak diindeks, tidak pernah dimuat, dan pengguna melihat laporan alasannya dalam bahasa jelas di CLI, termasuk temuan apa yang menyebabkan penolakan dan dari repo mana skill itu berasal.
5. Pemindaian ulang wajib setiap skill diperbarui dari GitHub. Hasil pindai versi lama tidak berlaku untuk versi baru. Skill yang berubah kembali ke penampung sampai lolos pindai ulang, dan selama itu router tidak memilihnya.

### 6.3 Mode pindai

- Bawaan: analisis statis cepat dan deterministik dengan `--no-llm`, tanpa kunci API. Mode ini jalan offline dan tanpa biaya, sesuai janji proyek.
- Opsional: analisis semantik LLM untuk temuan yang meragukan, hanya bila pengguna mengaktifkannya dengan kunci API milik pengguna sendiri. Produk tidak menyediakan kunci dan tidak menagih biaya pindai.
- Lookup CVE lewat OSV.dev adalah akses jaringan tambahan saat pindai; bila pengguna mematikan jaringan, cadangan offline dipakai dan laporan menyebut bahwa data CVE mungkin tidak terbaru.

### 6.4 Kebijakan ambang dan override

Putusan pengelola: setiap skill harus melewati pemindaian. Artinya tidak ada lolos diam-diam.

- Skor risiko rendah dengan label keparahan paling ringan: lolos.
- Skor risiko menengah atau ada temuan kategori berat (misalnya prompt injection, exfiltration, privilege escalation): ditahan di karantina, tidak lolos otomatis.
- Override manual hanya untuk skill yang ditahan, dan harus eksplisit: pengguna menjalankan perintah override sendiri, membaca peringatan yang menyebut temuan spesifiknya, mengonfirmasi, dan keputusan itu tercatat di log lokal beserta tanggal dan alasannya. Router tidak pernah meng-override sendiri, dan skill hasil override ditandai jelas di daftar skill.
- Ambang angka persisnya (batas skor lolos dan tahan) ditetapkan saat validasi (bagian 11) berdasarkan distribusi skor pada repo rekomendasi, lalu ditulis di dokumentasi produk. Desain ini sengaja tidak mengarang angka ambang sebelum ada data.

### 6.5 Integrasi teknis dan kegagalan

- Cara pemanggilan: subproses CLI SkillSpector dengan keluaran JSON. Ini pilihan aman karena tidak mengikat produk ke API internal alat lain, dan laporan JSON mudah disimpan serta ditampilkan ulang.
- SkillSpector dibundel bersama binary produk atau diunduh sekali saat instalasi pertama dari sumber resminya, dengan verifikasi checksum. Cara persisnya diputuskan saat pembangunan, dengan syarat pengalaman pengguna tetap sederhana: install lewat link ke agen, atau satu kali download dan jalan.
- Gagal tertutup (fail closed): bila SkillSpector tidak tersedia, rusak, atau pindai gagal jalan, skill tidak dimuat dan tidak diindeks. Bukan lolos. Pengguna melihat pesan jelas tentang apa yang gagal dan apa yang bisa dilakukan.
- Batas jujur: pemindai statis bisa false positive (skill baik ditahan) dan false negative (skill jahat lolos). Lolos pindai bukan jaminan mutlak aman. Produk harus menyebut ini di dokumentasi dan di laporan pindai, tanpa melemahkan gerbangnya.

## 7. Algoritma pencocokan

### 7.1 Tiga lapis pencocokan

1. Aturan pemicu: kata dan frasa pemicu dari metadata skill dicocokkan ke teks tugas dan konteks proyek. Cepat, bisa dijelaskan alasannya, dan menangkap kasus yang jelas (misalnya tugas menyebut landing page, skill UI naik).
2. Embedding lokal: deskripsi skill dan teks tugas diubah jadi vektor oleh model embedding kecil yang jalan lokal di mesin pengguna, lalu dihitung kemiripannya. Lapis ini menangkap kecocokan makna yang tidak tertangkap kata persis. Model embedding dibundel dengan produk supaya tetap offline.
3. Kata kunci sebagai cadangan: bila dua lapis di atas tidak menghasilkan kandidat yang cukup yakin, pencocokan kata kunci biasa atas nama, deskripsi, dan tag dipakai, dan hasilnya ditandai keyakinan rendah.

### 7.2 Skor

Skor akhir tiap skill adalah gabungan berbobot dari: kekuatan pemicu, kemiripan embedding, kecocokan tag dengan profil proyek, dan riwayat pilihan pengguna untuk tugas serupa. Bobot awal ditetapkan dari hasil validasi (bagian 11), bukan tebakan, dan ditulis di dokumentasi internal supaya bisa diaudit.

Setiap pilihan yang dikembalikan router menyertakan alasan singkat yang bisa dibaca manusia, misalnya "dipilih karena tugas menyebut landing page dan proyek ini frontend web". Alasan ini penting untuk kepercayaan dan untuk umpan balik.

### 7.3 Konflik antar skill

- Skill yang isinya bertentangan (misalnya dua skill desain dengan aturan berlawanan) tidak dimuat bersamaan secara diam-diam. Router memilih yang skornya tertinggi dan menyebut skill lain yang disisihkan beserta alasannya, atau mengusulkan pilihan bila skornya berdekatan.
- Skill yang saling melengkapi (misalnya skill desain plus skill aksesibilitas) boleh dimuat bersama dalam batas anggaran token.
- Urutan pemuatan mengikuti skor, dan total token selalu dihitung sebelum isi dikembalikan ke agen.

### 7.4 Belajar dari pilihan pengguna

Umpan balik disimpan lokal per mesin: skill yang diterima, ditolak, atau dimuat manual, dikaitkan dengan jenis tugas dan profil proyek. Pengaruhnya berupa penyesuaian skor kecil yang dibatasi, supaya satu pilihan aneh tidak merusak pencocokan seterusnya. Pengguna bisa melihat dan menghapus riwayat belajar ini dari CLI. Tidak ada data yang dikirim keluar untuk "melatih model" di server mana pun.

## 8. Profil proyek

Saat pertama kali router dipakai di sebuah folder proyek, router membaca struktur proyek sekali: bahasa dan framework dari file penanda (misalnya package.json, pubspec.yaml, Cargo.toml), jenis proyek (web, mobile, backend, data, dokumen), dan folder kerja utama. Hasilnya disimpan sebagai profil proyek lokal.

Profil ini dipakai di setiap pencocokan, sehingga skill yang relevan dengan proyek selalu siap sebelum pengguna minta, dan skill yang jelas tidak relevan (misalnya skill Android di proyek web) turun skornya. Profil diperbarui bila struktur proyek berubah besar, atau atas permintaan pengguna. Isi file proyek tidak dikirim ke mana pun; yang disimpan hanya ringkasan jenis proyek.

## 9. Paket per profesi dan skill buatan pengguna

- Paket per profesi: developer, desainer, marketer, penulis. Paket bukan bundel file skill. Paket adalah daftar alamat repo GitHub rekomendasi yang dikurasi pengelola proyek untuk profesi itu, lengkap dengan catatan lisensi dan alasan tiap repo masuk daftar. Pengguna memilih paket saat instalasi pertama, router menyinkronkan skill-nya langsung dari GitHub, dan pengguna bisa menambah paket lain kapan saja. Router-nya sama untuk semua paket.
- Skill buatan pengguna: pengguna bisa menunjuk folder skill lokal atau repo GitHub sendiri, publik maupun privat. Skill dari sumber mana pun tetap melewati gerbang SkillSpector yang sama, termasuk skill buatan pengguna sendiri, supaya aturannya satu dan tidak ada jalur belakang.
- Lisensi tiap skill ditampilkan dari repo asalnya. Karena produk tidak membawa dan tidak mendistribusikan ulang skill apa pun, tidak ada persoalan lisensi distribusi ulang; hak pakai skill adalah urusan pengguna dengan lisensi repo asalnya, dan produk membantu menampilkannya dengan jelas.

## 10. Instalasi dan pengalaman pengguna

Target pengalaman: pengguna cukup membagikan link repo GitHub proyek ini ke agen AI-nya dan menyuruh agen meng-install-nya. Tanpa Docker, tanpa Node, tanpa akun, tanpa konfigurasi manual yang rumit. Cara manual tetap didukung sebagai jalur kedua.

### Jalur utama: install lewat link ke agen

1. Pengguna menempel link repo ke agennya (Claude Code, OpenCode, Hermes, atau agen lain yang bisa membaca repo dan menjalankan perintah) dengan perintah sederhana, misalnya "install skill router dari link ini".
2. Agen membaca file petunjuk install di repo, `INSTALL.md` (dan `AGENTS.md` yang menunjuk ke file yang sama). File itu berisi langkah persis yang harus dijalankan agen, ditulis untuk dibaca mesin dan manusia: unduh binary rilis yang sesuai sistem operasi dari halaman rilis GitHub proyek, verifikasi checksum-nya terhadap checksum resmi di rilis yang sama, tempatkan binary di lokasi yang jelas, daftarkan router sebagai MCP server ke konfigurasi agen, jalankan sinkronisasi pertama, dan laporkan hasilnya.
3. Sebelum menjalankan apa pun, agen menunjukkan langkah yang akan dijalankannya kepada pengguna dan menunggu persetujuan, sesuai aturan agen itu sendiri. Petunjuk install secara eksplisit memerintahkan agen untuk tidak menjalankan perintah di luar daftar langkah itu, dan berhenti serta melapor bila checksum tidak cocok.
4. Sinkronisasi pertama: router mengambil repo rekomendasi dari GitHub, memindai setiap skill dengan SkillSpector, mengindeks yang lolos, dan melaporkan ringkasannya: berapa skill masuk, berapa dikarantina dan kenapa. Langkah ini butuh internet sekali. Sesudah itu routing jalan offline.
5. Uji cepat bawaan: sesudah install, agen menjalankan satu tugas contoh dan menunjukkan skill yang dipilih router beserta alasannya, supaya pengguna langsung melihat router-nya bekerja.

Keamanan jalur ini penting karena agen yang mengikuti petunjuk dari link adalah pola yang juga dipakai serangan. Karena itu petunjuk install harus: hanya menunjuk ke rilis resmi repo proyek, mewajibkan verifikasi checksum sebelum binary dijalankan, mendaftarkan MCP server hanya ke konfigurasi agen pengguna sendiri, dan tidak pernah meminta kunci API, token, atau kata sandi apa pun. Token GitHub untuk repo privat hanya dimasukkan pengguna sendiri lewat CLI, tidak pernah lewat agen atau petunjuk install.

### Jalur kedua: install manual

1. Pengguna mengunduh satu binary untuk sistem operasinya dari rilis GitHub dan memverifikasi checksum-nya. Perintah pertama yang disarankan adalah perintah setup.
2. Setup menanyakan dua hal saja: paket profesi yang diinginkan (daftar repo rekomendasi untuk profesi itu) dan apakah memakai daftar repo rekomendasi tersebut. Semua bisa diubah nanti dari CLI.
3. Sinkronisasi pertama sama seperti jalur utama: ambil repo dari GitHub, pindai SkillSpector, indeks yang lolos, laporkan ringkasannya.
4. Setup menulis konfigurasi MCP untuk klien yang terdeteksi atau dipilih pengguna (Claude Code, OpenCode, Hermes, Cursor, dan klien MCP umum lainnya), dengan persetujuan pengguna sebelum mengubah file konfigurasi klien. Bila penulisan otomatis gagal, setup menampilkan potongan konfigurasi yang tinggal ditempel, dalam bahasa jelas.
5. Uji cepat bawaan yang sama: satu tugas contoh, skill terpilih beserta alasannya.

### Pengalaman harian

- Routing terjadi lewat MCP saat agen menerima tugas. Pengguna tidak menjalankan perintah apa pun.
- CLI dipakai sesekali: sinkronisasi ulang, menambah repo, melihat daftar skill dan status pindainya, melihat karantina dan laporan alasannya, override eksplisit, menghapus riwayat belajar.
- Pesan galat berbahasa jelas: menyebut apa yang gagal, kenapa, dan langkah berikutnya. Contohnya repo tidak ditemukan, token GitHub ditolak, SkillSpector tidak tersedia (skill ditahan, bukan diloloskan), atau checksum binary tidak cocok. Tidak ada pesan galat berupa kode mentah tanpa penjelasan.
- Pembaruan: pengguna atau agennya mengunduh binary rilis baru dari GitHub dan mengganti yang lama, dengan verifikasi checksum yang sama. Cache skill, indeks, dan riwayat belajar tetap dipakai. Tidak ada pembaruan paksa dan tidak ada phone-home untuk memeriksa versi, kecuali pengguna sendiri yang menjalankan perintah cek versi.

## 11. Model open source dan keberlanjutan

- Proyek ini tidak dijual. Kode sumbernya publik di GitHub, binary rilisnya gratis diunduh, dan tidak ada kunci lisensi, aktivasi, atau langganan. Daftar repo rekomendasi per profesi adalah bagian dari repo publik, dan pengguna selalu bebas menambah repo GitHub sendiri.
- Rekomendasi lisensi: Apache 2.0. Alasannya, lisensi ini permisif seperti MIT tetapi menyertakan pemberian hak paten yang eksplisit, dan selaras dengan lisensi NVIDIA SkillSpector yang menjadi gerbang keamanan proyek ini, sehingga penggabungan dan penyebaran ulang tidak menimbulkan pertanyaan lisensi. MIT adalah alternatif yang lebih sederhana bila pengelola mengutamakan kesederhanaan teks lisensi. Putusan akhir lisensi ada di pengelola proyek sebelum repo dipublikasikan.
- Kontribusi komunitas diterima lewat issue dan pull request di GitHub: perbaikan pencocokan, daftar repo rekomendasi baru, dukungan klien MCP lain, dan terjemahan dokumentasi. Kontribusi yang menyentuh gerbang keamanan wajib disertai pengujian, dan aturan mainnya ditulis di file kontribusi repo.
- Keberlanjutan: proyek dirawat pengelola dan kontributor secara sukarela. Di masa depan, sponsor atau dukungan berbayar opsional untuk tim yang membutuhkannya adalah kemungkinan, bukan janji dan bukan syarat memakai proyek. Fitur inti, termasuk gerbang keamanan, tidak akan dikunci di balik pembayaran.

## 12. Ruang lingkup MVP vs nanti

### Masuk MVP (rilis pertama: repo publik plus binary rilis)

1. Sinkronisasi skill dari GitHub: daftar repo rekomendasi, tambah repo sendiri publik dan privat dengan token pengguna, cache lokal, sinkronisasi ulang manual.
2. Gerbang keamanan SkillSpector: pindai statis `--no-llm`, karantina, laporan alasan, override eksplisit tercatat, gagal tertutup. Ini masuk MVP karena sumber skill-nya GitHub; merilis router tanpa gerbang ini berarti menyebarkan risiko ke pengguna.
3. Pengindeks dan pencocok: aturan pemicu plus embedding lokal, skor keyakinan dengan usul 2 sampai 3 pilihan saat ragu, alasan pilihan, batas anggaran token per tugas.
4. MCP server sebagai jalur utama, CLI pendamping untuk setup dan pengelolaan.
5. Profil proyek ringan dan umpan balik lokal sederhana.
6. Repo publik di GitHub dengan `INSTALL.md` dan `AGENTS.md` untuk install lewat link ke agen, binary rilis untuk tiga sistem operasi lengkap dengan checksum, konfigurasi MCP terbantu untuk klien umum, dan pesan galat berbahasa jelas.

### Ditunda, dengan alasan

- Analisis semantik LLM pada pindai: berguna, tapi menambah ketergantungan kunci API dan biaya. Statis dulu; LLM jadi opsi setelah MVP terbukti.
- Sinkronisasi terjadwal otomatis: manual dulu supaya perilaku jaringan produk jelas dan bisa dipercaya. Terjadwal menyusul sebagai opsi yang dimatikan secara bawaan.
- Aplikasi desktop bergrafis: CLI dan MCP cukup untuk pengguna awal yang developer dan power user. GUI mahal dirawat di tiga sistem operasi.
- Versi tim self-hosted: kebutuhan katalog internal dan hak akses menambah ruang lingkup. Setelah versi perorangan terbukti dipakai orang.
- Marketplace atau katalog skill di dalam produk: menyentuh lisensi dan moderasi skill pihak ketiga. Model sekarang, pengguna mengambil langsung dari GitHub, lebih bersih secara lisensi.
- Belajar yang lebih canggih (misalnya penyesuaian bobot otomatis per pengguna): mulai dari penyesuaian skor sederhana yang bisa diaudit.

## 13. Rencana validasi sebelum rilis publik

Produk ini belum terbukti orang mau mengadopsinya. Validasi dilakukan sebelum klaim publik apa pun dipakai di README atau pengumuman rilis.

### Yang diukur

1. Hemat token nyata: sinkronkan repo skill publik dari daftar rekomendasi sebagai bahan uji, lalu pada sekumpulan tugas nyata bandingkan token konteks cara umum (semua deskripsi dimuat, lalu isi skill pilihan) melawan cara router (isi 1 sampai 3 skill terpilih saja). Ukur dengan tokenizer model yang umum dipakai, bukan hanya aturan 4 karakter per token. Bahan uji adalah repo publik, bukan koleksi pengelola proyek.
2. Ketepatan pilihan skill: pada tugas uji yang sudah diberi label skill yang benar oleh manusia, ukur berapa persen pilihan teratas router yang benar, dan berapa persen kasus ragu yang usulnya memuat skill yang benar. Pisahkan hasil per jenis tugas (UI, copywriting, backend, data, dan lain-lain).
3. Gerbang keamanan: jalankan sinkronisasi pada daftar repo rekomendasi dan repo uji yang sengaja berisi pola berbahaya yang dikenal, lalu periksa: skill berbahaya tertahan, skill baik tidak tertahan berlebihan (false positive), dan laporan alasannya bisa dipahami. Dari distribusi skor inilah ambang lolos dan tahan ditetapkan.
4. Pengalaman instalasi: orang yang belum pernah melihat produk membagikan link repo ke agennya dan menyuruh agen meng-install-nya; install sampai routing pertama harus jalan tanpa dibantu, dan waktunya dicatat. Jalur manual diuji juga dengan cara yang sama.

### Ambang lulus yang jujur

Angka ambang ditetapkan sebelum pengujian dimulai dan ditulis, supaya hasil tidak ditafsirkan sesuka hati sesudahnya. Usulan awal untuk ditetapkan pengelola:

- Ketepatan pilihan teratas minimal 80% pada tugas uji berlabel, dan skill yang benar ada di usul 2 sampai 3 pilihan pada minimal 95% kasus ragu.
- Penghematan token konteks minimal 50% dibanding cara semua deskripsi, pada skala perpustakaan 100 skill atau lebih dari repo publik yang tersinkron.
- Nol skill uji berbahaya yang lolos gerbang, dan false positive pada repo rekomendasi di bawah 10%.
- Install lewat link ke agen selesai di bawah 10 menit termasuk sinkronisasi pertama, tanpa bantuan, dan agen menunjukkan langkahnya sebelum menjalankan.

Bila ambang tidak tercapai, produk diperbaiki atau dirilis tanpa klaim itu. Ambang boleh diubah sebelum pengujian, tidak sesudah melihat hasil.

### Klaim publik: boleh dan tidak boleh

Boleh, setelah terbukti di validasi:

- Angka hemat token hasil pengukuran, dengan menyebut skala perpustakaan dan metode ukurnya.
- Ketepatan pilihan skill hasil uji berlabel, dengan menyebut jumlah dan jenis tugas uji.
- Setiap skill dipindai SkillSpector sebelum dimuat, dengan menyebut mode statis dan batasnya.

Tidak boleh, sebelum atau sesudah validasi:

- Klaim persen hemat biaya uang tanpa menyebut pengaruh prompt caching.
- Klaim skill yang lolos pindai pasti aman. Yang benar: lolos pemindaian statis, bukan jaminan mutlak.
- Testimoni atau jumlah pengguna yang belum ada.
- Klaim mengalahkan routing bawaan platform tertentu tanpa pengujian pembanding yang adil.

## 14. Risiko dan batas jujur

1. Pasar awal. Ekosistem skill agen AI masih tumbuh; belum terbukti cukup banyak orang mau mengadopsi router. Mitigasi: model open source menghilangkan hambatan harga dan kepercayaan karena kodenya bisa diperiksa siapa pun, validasi dilakukan sebelum klaim publik, dan kurasi daftar repo plus gerbang keamanan memberi nilai langsung selain pencocokannya.
2. Platform besar bisa bikin routing bawaan. Bila itu terjadi, nilai produk bergeser ke gerbang keamanan, kurasi daftar repo, dan kemandirian offline. Desain ini sengaja menaruh gerbang SkillSpector dan cache lokal sebagai pembeda, bukan hanya pencocokan.
3. Repo hilang atau berubah. Repo rekomendasi bisa dihapus, diganti nama, atau isinya berubah jadi berbahaya. Mitigasi: cache lokal tetap jalan, pindai ulang wajib untuk versi baru, dan daftar rekomendasi ditinjau berkala. Skill yang repo-nya hilang tetap bisa dipakai dari cache sampai pengguna menghapusnya, dengan tanda asal yang jelas.
4. Skill jahat dari repo sembarangan. Ini risiko utama model sumber GitHub. Mitigasi: gerbang SkillSpector wajib, karantina, gagal tertutup, override eksplisit tercatat, dan peringatan jelas saat menambah repo di luar daftar rekomendasi. Batasnya tetap ada: pemindai statis bisa false negative.
5. Rate limit GitHub. Sinkronisasi banyak repo bisa kena batas API GitHub, terutama tanpa token. Mitigasi: sinkronisasi memakai clone atau pull git, bukan panggilan API per file; token pengguna sendiri dipakai bila tersedia; sinkronisasi ulang hanya atas permintaan atau terjadwal, bukan setiap tugas; pesan galat rate limit menyebut kapan bisa dicoba lagi.
6. Metadata skill tidak seragam. Repo contoh di bagian 1 rapi, tapi repo GitHub lain bisa berisi skill tanpa deskripsi frontmatter, dan pencocokan untuk skill seperti itu lebih lemah. Mitigasi: indeks dari judul dan paragraf pertama, tanda metadata tidak lengkap, dan daftar rekomendasi memilih repo bermetadata rapi.
7. Embedding lokal menambah ukuran binary dan beban CPU saat pengindeksan. Mitigasi: model kecil, pengindeksan hanya saat sinkronisasi, dan pencocokan aturan pemicu tetap jalan bila embedding dimatikan pengguna.
8. Dukungan klien MCP berubah. Klien MCP dan format skill bisa berubah mengikuti ekosistem. Mitigasi: format skill mengikuti konvensi SKILL.md yang sudah umum, dan lapisan MCP dibuat tipis supaya mudah disesuaikan.

## 15. Keputusan desain terpenting

1. Sumber skill murni dari GitHub, produk tidak membawa skill apa pun. Skill pengelola proyek sendiri pun tidak dipakai. Pengguna mengambil langsung dari repo ke mesinnya; produk menyediakan kurasi daftar alamat repo, sinkronisasi, cache, gerbang keamanan, dan routing. Ini bersih secara lisensi dan membuat perpustakaan pengguna selalu segar.
2. Gerbang SkillSpector wajib dan gagal tertutup, masuk MVP. Tidak ada skill yang dimuat tanpa lolos pindai, dan override hanya eksplisit serta tercatat.
3. Offline setelah sinkronisasi, tanpa phone-home. Satu-satunya jaringan adalah GitHub saat sinkronisasi, plus opsi pindai LLM dengan kunci pengguna sendiri bila diaktifkan.
4. Pemuatan bertahap dengan batas anggaran token. Inilah mekanisme hemat tokennya: deskripsi semua skill tidak lagi menempati konteks, isi hanya dimuat untuk skill terpilih.
5. Ragu berarti mengusul, bukan menebak. Skor keyakinan rendah menghasilkan 2 sampai 3 pilihan beralasan, bukan pemuatan diam-diam.
6. Open source di GitHub, tidak dijual, install utama cukup membagikan link repo ke agen. Konsisten dengan tema proyek pengelola lain: hemat token, mandiri, ramah pengguna.
