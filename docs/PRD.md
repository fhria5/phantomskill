# Skill Router: Product Requirements Document (PRD)

Status: PRD, belum dibangun. Tanggal: 12 Desember 2026.
Sumber kebenaran: `docs/DESIGN.md` di repo yang sama. Dokumen ini tidak menambah keputusan baru yang bertentangan dengan dokumen desain.

## 1. Ringkasan produk dan masalah yang diselesaikan

Skill Router adalah router skill untuk agen AI, berbentuk satu binary yang berperan sebagai MCP server dan CLI pendamping. Saat pengguna memberi tugas ke agennya, router membaca tugas dan konteks proyek, lalu memuat hanya 1 sampai 3 skill yang cocok ke agen. Skill diambil pengguna langsung dari repositori GitHub, dipindai keamanannya dengan NVIDIA SkillSpector, disimpan sebagai cache lokal, dan routing berjalan offline dari cache itu.

Model produk: open source di GitHub, tidak dijual. Tidak ada harga, kunci lisensi, aktivasi, akun, atau langganan. Jalan penuh di mesin pengguna, tanpa phone-home ke server siapa pun.

Masalah yang diselesaikan:

1. Perpustakaan skill agen AI tumbuh cepat, dan pengguna yang serius bisa punya ratusan skill. Cara umum sekarang memuat semua deskripsi skill ke konteks agen di setiap sesi. Deskripsi itu memakan jendela konteks terus-menerus, termasuk untuk skill yang tidak pernah dipakai pada tugas itu.
2. Pilihan lain yang sama buruknya: pengguna mengingat dan menyebut nama skill sendiri setiap kali. Cara ini tidak scalable, dan skill yang bagus jadi tidak terpakai karena terlupa.
3. Mengambil skill dari repo GitHub sembarangan berisiko keamanan. Skill adalah instruksi yang dijalankan agen, dan sebagian skill di ekosistem terbukti mengandung kerentanan atau niat jahat (angka riset di bagian 8). Tanpa gerbang keamanan, pengguna memasang instruksi orang asing ke dalam agennya tanpa penyaringan.

Angka skala hasil pengukuran dokumen desain (12 Desember 2026, clone dangkal repo publik, token diestimasi 4 karakter per token):

| Repo publik | Jumlah skill | Estimasi token semua deskripsi | Estimasi token semua isi | Isi per skill, median |
|---|---|---|---|---|
| anthropics/skills (resmi Anthropic) | 19 | sekitar 1.600 | sekitar 77.000 | sekitar 2.340 token |
| obra/superpowers (komunitas) | 15 | sekitar 580 | sekitar 35.600 | sekitar 1.930 token |
| ComposioHQ/awesome-claude-skills (koleksi besar) | 864 | sekitar 23.600 | sekitar 743.000 | sekitar 740 token |

Pada koleksi 864 skill, cara umum membebani konteks sekitar 23.600 token deskripsi secara permanen sebelum tugas apa pun dikerjakan. Cara router: biaya tetap di konteks mendekati nol, lalu hanya isi 1 sampai 3 skill terpilih yang dimuat, sekitar 740 sampai 7.000 token untuk ukuran median repo contoh.

Nilai utama produk:

1. Hemat token dan konteks bersih. Deskripsi ratusan skill tidak lagi menempati konteks, dan isi skill yang dimuat hanya yang benar-benar dipakai.
2. Pengguna tidak perlu ingat nama skill. Skill yang tepat datang sendiri mengikuti tugas dan proyek.
3. Gerbang keamanan wajib. Setiap skill dari GitHub dipindai NVIDIA SkillSpector sebelum boleh dimuat; yang gagal masuk karantina dan tidak pernah dipilih router.
4. Kurasi daftar repo. Daftar alamat repo GitHub rekomendasi per profesi yang sudah ditinjau, lengkap dengan catatan lisensi tiap repo.
5. Mandiri dan terbuka. Open source, gratis dipakai, offline setelah sinkronisasi, tanpa data yang dikirim ke server siapa pun.

Produk tidak membawa skill apa pun di dalamnya, termasuk skill buatan pengelola proyek. Yang dibawa produk hanya daftar alamat repo GitHub rekomendasi. Semua isi skill diambil pengguna langsung dari GitHub ke mesinnya, jadi produk tidak mendistribusikan ulang skill siapa pun.

## 2. Target pengguna dan persona singkat

Target pengguna: pengguna agen AI di pasar global yang memakai banyak skill, terutama developer dan power user yang bekerja dengan agen seperti Claude Code, OpenCode, Hermes, dan Cursor.

Persona singkat:

1. Developer solo dengan agen harian. Memakai Claude Code atau OpenCode setiap hari, sudah memasang puluhan sampai ratusan skill dari berbagai repo, dan merasakan konteks cepat penuh serta biaya token naik. Ingin skill yang tepat muncul sendiri tanpa menyebut nama, dan tidak mau memeriksa keamanan tiap skill satu per satu.
2. Power user lintas profesi. Desainer, marketer, atau penulis yang memakai agen AI untuk pekerjaan kreatif dan konten, punya koleksi skill campuran, dan tidak nyaman mengedit file konfigurasi. Install lewat link ke agen adalah jalur yang masuk akal untuk persona ini.
3. Pengguna sadar keamanan. Bekerja di mesin yang berisi kode dan kredensial penting, sadar skill dari GitHub adalah instruksi orang asing, dan menolak memasang skill tanpa pemindaian. Gerbang SkillSpector dan kode yang terbuka adalah alasan persona ini mengadopsi.

Di luar target awal: tim yang butuh katalog skill internal bersama dan hak akses (versi tim ditunda), dan pengguna yang tidak memakai agen AI sama sekali.

## 3. Tujuan dan bukan tujuan

### Tujuan

1. Memuat hanya skill yang relevan untuk tugas yang sedang dikerjakan, sehingga token konteks yang terpakai turun nyata dibanding cara semua deskripsi dimuat.
2. Menghilangkan kebutuhan pengguna mengingat dan menyebut nama skill, tanpa mengorbankan kendali: saat router ragu, pengguna yang memutuskan.
3. Menjamin tidak ada skill dari GitHub yang dimuat ke agen tanpa lolos pemindaian NVIDIA SkillSpector, dengan kegagalan yang selalu tertutup (fail closed).
4. Berjalan penuh di mesin pengguna: offline setelah sinkronisasi, tanpa phone-home, tanpa akun, tanpa langganan.
5. Install semudah membagikan link repo ke agen AI dan menyuruh agen meng-install-nya, dengan langkah yang ditunjukkan dulu dan checksum binary yang diverifikasi.
6. Terbuka dan bisa diaudit: kode sumber publik, gerbang keamanan bisa diperiksa siapa pun, kontribusi komunitas diterima.

### Bukan tujuan

1. Bukan marketplace atau katalog skill di dalam produk. Pengguna mengambil skill langsung dari GitHub; produk tidak menghosting, menjual, atau mendistribusikan ulang skill pihak ketiga.
2. Bukan koleksi skill. Produk tidak membawa skill apa pun, termasuk skill buatan pengelola proyek.
3. Bukan pengganti agen AI. Router menempel di samping agen yang sudah ada lewat MCP; agen tetap yang bekerja.
4. Bukan layanan cloud atau SaaS. Tidak ada server pengelola yang menerima data pengguna, tugas, atau isi proyek.
5. Bukan jaminan keamanan mutlak. Lolos pemindaian statis bukan berarti pasti aman; produk menyatakan batas ini apa adanya.
6. Bukan alat manajemen tim pada rilis pertama. Katalog internal tim dan hak akses ditunda sampai versi perorangan terbukti dipakai.

## 4. Cerita pengguna

### US-01: Install lewat link ke agen

Sebagai pengguna agen AI, saya menempel link repo Skill Router ke agen saya dan menyuruhnya meng-install, supaya saya tidak perlu mengunduh dan mengonfigurasi apa pun secara manual.

Kriteria terima: agen membaca petunjuk install di repo, menunjukkan langkah yang akan dijalankan dan menunggu persetujuan saya, mengunduh binary rilis yang sesuai sistem operasi, memverifikasi checksum sebelum menjalankan, mendaftarkan router sebagai MCP server ke konfigurasi agen, menjalankan sinkronisasi pertama, lalu menunjukkan hasil uji cepat berupa satu tugas contoh dan skill yang dipilih router beserta alasannya. Petunjuk install tidak pernah meminta kunci API, token, atau kata sandi.

### US-02: Sinkronisasi pertama

Sebagai pengguna baru, saya memilih paket profesi saat setup pertama, supaya skill yang relevan dengan pekerjaan saya langsung tersedia tanpa saya berburu repo sendiri.

Kriteria terima: router menyinkronkan repo dari daftar rekomendasi paket profesi terpilih, memindai setiap skill dengan SkillSpector, mengindeks yang lolos, dan melaporkan ringkasan: berapa skill masuk, berapa dikarantina dan kenapa. Sesudah sinkronisasi ini, routing berjalan offline.

### US-03: Tugas harian dengan routing otomatis

Sebagai developer, saya memberi tugas ke agen seperti biasa, misalnya "buatkan landing page untuk produk ini", supaya skill yang cocok dimuat otomatis tanpa saya menyebut nama skill.

Kriteria terima: agen memanggil router lewat MCP, router memilih 1 sampai 3 skill yang cocok dari yang lolos pindai, mengembalikan nama, deskripsi, alasan dipilih, dan estimasi token lebih dulu, lalu isi penuh skill dimuat saat agen memintanya. Skill yang tidak relevan tidak masuk konteks. Bila router ragu, ia mengusul 2 sampai 3 pilihan beralasan dan saya atau agen yang memutuskan; tidak ada skill yang dimuat diam-diam.

### US-04: Skill berbahaya ditolak

Sebagai pengguna sadar keamanan, saya ingin skill yang mengandung pola berbahaya ditolak sebelum pernah dimuat ke agen saya, supaya instruksi jahat dari repo sembarangan tidak masuk ke sesi kerja saya.

Kriteria terima: skill yang gagal pemindaian SkillSpector masuk karantina, tidak diindeks, tidak pernah dipilih router, dan saya bisa membaca laporan alasannya dalam bahasa jelas di CLI, termasuk temuan penyebab penolakan dan repo asalnya. Bila pemindai tidak tersedia atau gagal jalan, skill tetap ditahan, bukan diloloskan.

### US-05: Tambah repo sendiri

Sebagai pengguna, saya menambahkan repo GitHub skill pilihan saya sendiri, publik atau privat, supaya perpustakaan saya tidak terbatas daftar rekomendasi.

Kriteria terima: repo publik bisa ditambah langsung; repo privat memakai token GitHub milik saya sendiri yang saya masukkan lewat CLI dan tersimpan lokal. Skill dari repo mana pun, termasuk buatan saya sendiri, melewati gerbang SkillSpector yang sama. Menambah repo di luar daftar rekomendasi memunculkan peringatan jelas.

### US-06: Update skill

Sebagai pengguna, saya menyinkronkan ulang repo untuk mendapatkan versi skill terbaru, supaya perbaikan dan skill baru dari repo asal ikut terpakai.

Kriteria terima: sinkronisasi ulang hanya terjadi atas permintaan saya (atau terjadwal bila saya mengaktifkannya sesudah MVP), perubahan dideteksi dari hash isi, dan setiap skill yang berubah wajib dipindai ulang sebelum boleh dipilih lagi. Selama menunggu pindai ulang, router tidak memilih skill versi baru itu. Cache, indeks, dan riwayat belajar saya tetap dipakai sesudah pembaruan binary maupun skill.

## 5. Kebutuhan fungsional

Setiap kebutuhan ditulis supaya bisa diuji. "Router" berarti binary Skill Router; "skill" berarti folder berisi `SKILL.md` dengan frontmatter YAML, sesuai konvensi repo skill publik.

### Sumber skill dan sinkronisasi GitHub

- FR-01: Router menyinkronkan skill dari repositori GitHub ke cache lokal di mesin pengguna, dengan clone atau pull git. Satu-satunya pihak yang dihubungi saat sinkronisasi adalah GitHub.
- FR-02: Router mendukung dua struktur repo: satu skill dengan `SKILL.md` di akar repo, dan banyak skill dengan folder `skills/` berisi subfolder per skill. Keduanya terdeteksi otomatis saat sinkronisasi.
- FR-03: Router menyediakan daftar repo rekomendasi (starter list) berisi alamat repo skill publik yang sudah ditinjau, lengkap dengan catatan lisensi dan alasan tiap repo masuk daftar. Daftar ini adalah kurasi alamat, bukan isi skill.
- FR-04: Pengguna bisa menambah repo GitHub sendiri, publik langsung dan privat dengan token GitHub milik pengguna sendiri. Token disimpan lokal, hanya dipakai untuk mengambil repo tersebut, dan tidak pernah diminta lewat agen atau petunjuk install.
- FR-05: Sinkronisasi ulang hanya atas permintaan pengguna pada MVP. Router mendeteksi skill baru, berubah, dan hilang dari hash isi, bukan hanya tanggal.
- FR-06: Produk tidak membawa skill apa pun di dalam binary maupun repo, termasuk skill buatan pengelola proyek. Uji: instalasi bersih tanpa sinkronisasi memiliki nol skill terindeks.
- FR-07: Lisensi tiap skill ditampilkan dari repo asalnya di daftar skill.
- FR-08: Bila repo rekomendasi hilang atau berganti nama, skill dari cache lokal tetap bisa dipakai dengan tanda asal yang jelas sampai pengguna menghapusnya, dan kegagalan sinkronisasi dilaporkan dalam bahasa jelas.

### Gerbang keamanan SkillSpector

- FR-09: Setiap skill yang masuk cache wajib dipindai NVIDIA SkillSpector sebelum diindeks. Skill yang belum lolos pindai tidak pernah dipilih router, apa pun alasannya.
- FR-10: Skill yang lolos ambang kebijakan masuk indeks dan boleh dipilih. Skill yang gagal masuk karantina: tidak diindeks, tidak pernah dimuat.
- FR-11: Laporan karantina bisa dibaca pengguna di CLI dalam bahasa jelas, mencakup temuan penyebab penolakan, skor risiko, label keparahan, dan repo asal skill.
- FR-12: Mode pindai bawaan adalah analisis statis `--no-llm`, tanpa kunci API, jalan offline. Analisis semantik LLM hanya bila pengguna mengaktifkannya dengan kunci API miliknya sendiri; produk tidak menyediakan kunci dan tidak menagih biaya pindai. (Analisis LLM ditunda sesudah MVP, lihat bagian 7.)
- FR-13: Pemindaian ulang wajib setiap skill diperbarui dari GitHub. Hasil pindai versi lama tidak berlaku untuk versi baru; skill yang berubah kembali ke penampung dan tidak dipilih router sampai lolos pindai ulang.
- FR-14: Gagal tertutup. Bila SkillSpector tidak tersedia, rusak, atau pindai gagal jalan, skill tidak diindeks dan tidak dimuat, dan pengguna melihat pesan jelas tentang kegagalan dan langkah berikutnya.
- FR-15: Override manual hanya untuk skill yang ditahan, harus eksplisit: pengguna menjalankan perintah override sendiri, membaca peringatan yang menyebut temuan spesifiknya, mengonfirmasi, dan keputusan tercatat di log lokal beserta tanggal dan alasan. Router tidak pernah meng-override sendiri, dan skill hasil override ditandai jelas di daftar skill.
- FR-16: Skill dari sumber mana pun melewati gerbang yang sama, termasuk repo pilihan pengguna dan skill buatan pengguna sendiri. Tidak ada jalur belakang.
- FR-17: Integrasi SkillSpector lewat subproses CLI dengan keluaran JSON; laporan disimpan lokal dan bisa ditampilkan ulang. SkillSpector dibundel bersama binary atau diunduh sekali saat instalasi pertama dari sumber resminya dengan verifikasi checksum, tanpa mengorbankan kesederhanaan install.
- FR-18: Dokumentasi dan laporan pindai menyatakan batas jujur pemindaian: pemindai statis bisa false positive dan false negative, dan lolos pindai bukan jaminan mutlak aman.

### Pengindeks

- FR-19: Pengindeks membangun indeks lokal hanya dari skill yang lolos pindai, berisi nama, deskripsi, allowed-tools, pemicu, tag, estimasi token isi, asal (repo, commit, tanggal sinkronisasi, lisensi), status keamanan, dan vektor embedding deskripsi yang dihitung lokal.
- FR-20: Pengindeks tidak mengubah file skill pengguna; metadata olahan disimpan di indeks lokal terpisah.
- FR-21: Skill tanpa deskripsi frontmatter tetap diindeks dari judul dan paragraf pertama isinya, ditandai metadata tidak lengkap, dan skor pencocokannya lebih rendah secara alami.

### Pencocok tiga lapis, skor keyakinan, dan usul pilihan

- FR-22: Pencocokan lapis pertama memakai aturan pemicu: kata dan frasa pemicu dari metadata skill dicocokkan ke teks tugas dan konteks proyek.
- FR-23: Pencocokan lapis kedua memakai embedding lokal: deskripsi skill dan teks tugas diubah jadi vektor oleh model embedding kecil yang dibundel dan jalan lokal, lalu dihitung kemiripannya. Pengguna bisa mematikan lapis embedding, dan lapis pemicu tetap jalan.
- FR-24: Pencocokan lapis ketiga adalah kata kunci biasa atas nama, deskripsi, dan tag, dipakai sebagai cadangan bila dua lapis di atas tidak menghasilkan kandidat cukup yakin, dan hasilnya ditandai keyakinan rendah.
- FR-25: Skor akhir tiap skill adalah gabungan berbobot dari kekuatan pemicu, kemiripan embedding, kecocokan tag dengan profil proyek, dan riwayat pilihan pengguna. Bobot ditetapkan dari hasil validasi dan ditulis di dokumentasi internal supaya bisa diaudit.
- FR-26: Skill karantina tidak ikut dinilai pencocok sama sekali.
- FR-27: Bila skill teratas melewati ambang yakin dan jaraknya jelas dari peringkat berikutnya, skill itu langsung dipilih. Bila ragu, router mengembalikan usul 2 sampai 3 pilihan beserta alasan singkat, dan pengguna atau agen yang memutuskan.
- FR-28: Setiap pilihan dan usul menyertakan alasan singkat yang bisa dibaca manusia, misalnya tugas menyebut landing page dan proyek ini frontend web.
- FR-29: Skill yang isinya bertentangan tidak dimuat bersamaan secara diam-diam. Router memilih skor tertinggi dan menyebut skill lain yang disisihkan beserta alasannya, atau mengusulkan pilihan bila skor berdekatan. Skill yang saling melengkapi boleh dimuat bersama dalam batas anggaran token.

### Pemuatan bertahap dan batas anggaran token

- FR-30: Pemuatan bertahap: yang dikembalikan pertama adalah nama, deskripsi, alasan dipilih, dan estimasi token. Isi penuh skill dimuat hanya saat agen memintanya.
- FR-31: Router menegakkan batas anggaran token per tugas: jumlah skill dan total token isi maksimum, dengan nilai bawaan maksimal 3 skill dan sekitar 6.000 token, bisa diatur pengguna.
- FR-32: Bila skill terbaik saja melewati batas anggaran, router memberi tahu dan menawarkan pilihan, bukan memuat diam-diam. Total token selalu dihitung sebelum isi dikembalikan ke agen.

### Profil proyek

- FR-33: Saat pertama dipakai di folder proyek, router membaca struktur proyek sekali (bahasa dan framework dari file penanda seperti package.json, pubspec.yaml, Cargo.toml; jenis proyek; folder kerja utama) dan menyimpannya sebagai profil proyek lokal.
- FR-34: Profil proyek dipakai di setiap pencocokan: skill relevan dengan proyek naik skornya, skill yang jelas tidak relevan turun. Profil diperbarui bila struktur proyek berubah besar atau atas permintaan pengguna.
- FR-35: Yang disimpan hanya ringkasan jenis proyek. Isi file proyek tidak dikirim ke mana pun.

### MCP server dan CLI

- FR-36: Binary yang sama berperan sebagai MCP server: klien MCP seperti Claude Code dan Cursor memanggil tool router dengan teks tugas dan, bila tersedia, ringkasan konteks proyek, dan menerima pilihan atau usul skill.
- FR-37: CLI pendamping menyediakan perintah untuk setup, sinkronisasi dan sinkronisasi ulang, menambah repo, melihat daftar skill dan status pindainya, melihat karantina dan laporan alasan, override eksplisit, dan menghapus riwayat belajar.
- FR-38: Setup menulis konfigurasi MCP untuk klien yang terdeteksi atau dipilih pengguna (Claude Code, OpenCode, Hermes, Cursor, dan klien MCP umum lainnya) hanya dengan persetujuan pengguna sebelum mengubah file konfigurasi klien. Bila penulisan otomatis gagal, setup menampilkan potongan konfigurasi yang tinggal ditempel, dalam bahasa jelas.
- FR-39: Pesan galat berbahasa jelas: menyebut apa yang gagal, kenapa, dan langkah berikutnya. Berlaku untuk repo tidak ditemukan, token GitHub ditolak, rate limit GitHub (termasuk kapan bisa dicoba lagi), SkillSpector tidak tersedia, dan checksum binary tidak cocok. Tidak ada pesan galat berupa kode mentah tanpa penjelasan.

### Daftar repo rekomendasi per profesi

- FR-40: Paket per profesi (developer, desainer, marketer, penulis) berbentuk daftar alamat repo GitHub rekomendasi yang dikurasi untuk profesi itu, lengkap dengan catatan lisensi dan alasan tiap repo masuk daftar. Paket bukan bundel file skill.
- FR-41: Pengguna memilih paket saat instalasi pertama dan bisa menambah paket lain kapan saja. Router-nya sama untuk semua paket.
- FR-42: Menambah repo di luar daftar rekomendasi memunculkan peringatan jelas bahwa repo itu belum ditinjau pengelola proyek.

### Belajar dari pilihan pengguna secara lokal

- FR-43: Router mencatat pilihan akhir pengguna secara lokal: skill yang dipakai, usul yang ditolak, skill yang dimuat manual, dikaitkan dengan jenis tugas dan profil proyek.
- FR-44: Pengaruh riwayat berupa penyesuaian skor kecil yang dibatasi, supaya satu pilihan aneh tidak merusak pencocokan seterusnya.
- FR-45: Pengguna bisa melihat dan menghapus riwayat belajar dari CLI. Data ini tidak pernah dikirim keluar untuk melatih model di server mana pun.

### Instalasi

- FR-46: Repo publik menyediakan `INSTALL.md` berisi langkah install persis untuk dibaca agen dan manusia, dan `AGENTS.md` yang menunjuk ke file yang sama.
- FR-47: Petunjuk install memerintahkan agen: unduh binary rilis sesuai sistem operasi dari halaman rilis GitHub proyek, verifikasi checksum terhadap checksum resmi di rilis yang sama sebelum menjalankan, tempatkan binary di lokasi yang jelas, daftarkan router sebagai MCP server ke konfigurasi agen, jalankan sinkronisasi pertama, dan laporkan hasilnya.
- FR-48: Petunjuk install secara eksplisit memerintahkan agen menunjukkan langkah dan menunggu persetujuan pengguna sebelum menjalankan apa pun, tidak menjalankan perintah di luar daftar langkah, dan berhenti serta melapor bila checksum tidak cocok.
- FR-49: Petunjuk install tidak pernah meminta kunci API, token, atau kata sandi apa pun. Token GitHub untuk repo privat hanya dimasukkan pengguna sendiri lewat CLI.
- FR-50: Jalur manual didukung penuh: pengguna mengunduh satu binary dari rilis GitHub, memverifikasi checksum, dan menjalankan perintah setup yang menanyakan paket profesi dan pemakaian daftar repo rekomendasi. Semua pilihan bisa diubah nanti dari CLI.
- FR-51: Sesudah install, uji cepat bawaan menjalankan satu tugas contoh dan menunjukkan skill terpilih beserta alasannya, pada kedua jalur install.
- FR-52: Pembaruan binary dilakukan pengguna atau agennya dengan mengunduh rilis baru dan mengganti yang lama, dengan verifikasi checksum yang sama. Cache skill, indeks, dan riwayat belajar tetap dipakai. Tidak ada pembaruan paksa dan tidak ada phone-home untuk memeriksa versi, kecuali pengguna menjalankan perintah cek versi sendiri.

## 6. Kebutuhan non-fungsional

### Kinerja

- NFR-01: Pencocokan satu tugas selesai cukup cepat untuk tidak terasa mengganggu alur agen; target ukur ditetapkan saat validasi dan dicatat di dokumentasi internal. Pengindeksan dan perhitungan embedding hanya terjadi saat sinkronisasi, bukan setiap tugas.
- NFR-02: Biaya tetap router di konteks agen mendekati nol: hanya deskripsi tool MCP router yang kecil. Deskripsi skill tidak dimuat ke konteks secara permanen.
- NFR-03: Ukuran binary dan beban CPU pengindeksan dijaga kecil: model embedding kecil yang dibundel, dan pencocokan aturan pemicu tetap jalan bila embedding dimatikan pengguna.

### Offline dan privasi

- NFR-04: Sesudah sinkronisasi pertama, routing berjalan penuh offline dari cache lokal.
- NFR-05: Tanpa phone-home. Satu-satunya akses jaringan adalah sinkronisasi ke GitHub, lookup CVE OSV.dev saat pindai (dengan cadangan offline dan catatan di laporan bila data CVE mungkin tidak terbaru), dan tahap pindai LLM opsional dengan kunci pengguna sendiri bila diaktifkan sesudah MVP.
- NFR-06: Teks tugas, isi proyek, riwayat belajar, dan token GitHub pengguna tidak pernah dikirim ke server pengelola proyek, karena server seperti itu tidak ada. Token GitHub tersimpan lokal dan hanya dipakai mengambil repo pengguna.
- NFR-07: Tidak ada akun, aktivasi, telemetri, atau pelacakan penggunaan.

### Keamanan

- NFR-08: Gagal tertutup di semua jalur keamanan: pemindai tidak tersedia, pindai gagal, atau checksum binary tidak cocok berarti berhenti dan melapor, bukan lanjut.
- NFR-09: Binary rilis selalu disertai checksum resmi di halaman rilis yang sama, dan kedua jalur install mewajibkan verifikasi checksum sebelum binary dijalankan.
- NFR-10: Petunjuk install hanya menunjuk ke rilis resmi repo proyek, mendaftarkan MCP server hanya ke konfigurasi agen pengguna sendiri, dan tidak pernah meminta kredensial apa pun.
- NFR-11: Override karantina selalu eksplisit, diperingatkan dengan temuan spesifik, dan tercatat di log lokal. Tidak ada override diam-diam atau otomatis.
- NFR-12: Kontribusi yang menyentuh gerbang keamanan wajib disertai pengujian; aturan ini ditulis di file kontribusi repo.

### Kompatibilitas

- NFR-13: Binary rilis tersedia untuk Windows, macOS, dan Linux. Tanpa Docker, tanpa Node, tanpa runtime tambahan yang harus dipasang pengguna.
- NFR-14: Bekerja dengan klien MCP umum, minimal Claude Code, OpenCode, Hermes, dan Cursor untuk konfigurasi terbantu. Lapisan MCP dibuat tipis supaya mudah disesuaikan bila dukungan klien berubah.
- NFR-15: Format skill mengikuti konvensi `SKILL.md` berfrontmatter YAML yang sudah umum di repo skill publik, dan router tahan terhadap metadata yang tidak seragam, termasuk skill tanpa deskripsi.

### Kemudahan install dan pakai

- NFR-16: Install utama cukup dengan membagikan link repo ke agen; target selesai di bawah 10 menit termasuk sinkronisasi pertama, tanpa bantuan, dengan agen menunjukkan langkahnya dulu (diuji pada validasi, bagian 8).
- NFR-17: Setup manual menanyakan paling banyak dua hal di awal: paket profesi dan pemakaian daftar repo rekomendasi.
- NFR-18: Semua pesan galat dan laporan karantina berbahasa jelas, menyebut penyebab dan langkah berikutnya, tanpa kode mentah tanpa penjelasan.
- NFR-19: Pengguna harian tidak perlu menjalankan perintah apa pun; routing terjadi lewat MCP saat agen menerima tugas. CLI hanya untuk pengelolaan sesekali.

## 7. Ruang lingkup MVP vs sesudah MVP

### Masuk MVP (rilis pertama: repo publik plus binary rilis)

1. Sinkronisasi skill dari GitHub: daftar repo rekomendasi, tambah repo sendiri publik dan privat dengan token pengguna, cache lokal, sinkronisasi ulang manual. (FR-01 sampai FR-08)
2. Gerbang keamanan SkillSpector: pindai statis `--no-llm`, karantina, laporan alasan, override eksplisit tercatat, gagal tertutup. Masuk MVP karena sumber skill-nya GitHub; merilis router tanpa gerbang ini berarti menyebarkan risiko ke pengguna. (FR-09 sampai FR-18, kecuali analisis LLM)
3. Pengindeks dan pencocok tiga lapis: aturan pemicu, embedding lokal, kata kunci cadangan; skor keyakinan dengan usul 2 sampai 3 pilihan saat ragu; alasan pilihan; pemuatan bertahap; batas anggaran token per tugas. (FR-19 sampai FR-32)
4. Profil proyek ringan dan umpan balik lokal sederhana. (FR-33 sampai FR-35, FR-43 sampai FR-45)
5. MCP server sebagai jalur utama dan CLI pendamping untuk setup dan pengelolaan, termasuk konfigurasi MCP terbantu untuk klien umum dan pesan galat berbahasa jelas. (FR-36 sampai FR-39)
6. Paket per profesi berupa daftar repo rekomendasi. (FR-40 sampai FR-42)
7. Repo publik di GitHub dengan `INSTALL.md` dan `AGENTS.md` untuk install lewat link ke agen, binary rilis tiga sistem operasi lengkap dengan checksum, dan uji cepat bawaan. (FR-46 sampai FR-52)

### Ditunda sesudah MVP, dengan alasan

- Analisis semantik LLM pada pindai SkillSpector: berguna untuk temuan meragukan, tapi menambah ketergantungan kunci API dan biaya. Statis dulu; LLM jadi opsi dengan kunci pengguna sendiri setelah MVP terbukti.
- Sinkronisasi terjadwal otomatis: manual dulu supaya perilaku jaringan produk jelas dan bisa dipercaya. Terjadwal menyusul sebagai opsi yang dimatikan secara bawaan.
- Aplikasi desktop bergrafis: CLI dan MCP cukup untuk pengguna awal yang developer dan power user. GUI mahal dirawat di tiga sistem operasi.
- Versi tim self-hosted: kebutuhan katalog internal dan hak akses menambah ruang lingkup. Setelah versi perorangan terbukti dipakai orang.
- Marketplace atau katalog skill di dalam produk: menyentuh lisensi dan moderasi skill pihak ketiga. Model sekarang, pengguna mengambil langsung dari GitHub, lebih bersih secara lisensi.
- Belajar yang lebih canggih, misalnya penyesuaian bobot otomatis per pengguna: mulai dari penyesuaian skor sederhana yang bisa diaudit.

## 8. Metrik keberhasilan dan ambang validasi sebelum rilis publik

Produk ini belum terbukti orang mau mengadopsinya. Validasi dilakukan sebelum klaim publik apa pun dipakai di README atau pengumuman rilis. Angka ambang ditetapkan sebelum pengujian dimulai dan ditulis, supaya hasil tidak ditafsirkan sesuka hati sesudahnya. Ambang boleh diubah sebelum pengujian, tidak sesudah melihat hasil. Bila ambang tidak tercapai, produk diperbaiki atau dirilis tanpa klaim itu.

### Yang diukur

1. Hemat token nyata: sinkronkan repo skill publik dari daftar rekomendasi sebagai bahan uji, lalu pada sekumpulan tugas nyata bandingkan token konteks cara umum (semua deskripsi dimuat, lalu isi skill pilihan) melawan cara router (isi 1 sampai 3 skill terpilih saja). Diukur dengan tokenizer model yang umum dipakai, bukan hanya aturan 4 karakter per token. Bahan uji adalah repo publik, bukan koleksi pengelola proyek.
2. Ketepatan pilihan skill: pada tugas uji yang sudah diberi label skill yang benar oleh manusia, ukur berapa persen pilihan teratas router yang benar, dan berapa persen kasus ragu yang usulnya memuat skill yang benar. Hasil dipisahkan per jenis tugas, misalnya UI, copywriting, backend, dan data.
3. Gerbang keamanan: sinkronisasi pada daftar repo rekomendasi dan repo uji yang sengaja berisi pola berbahaya yang dikenal, lalu periksa skill berbahaya tertahan, skill baik tidak tertahan berlebihan (false positive), dan laporan alasannya bisa dipahami. Dari distribusi skor inilah ambang skor lolos dan tahan ditetapkan, lalu ditulis di dokumentasi produk.
4. Pengalaman instalasi: orang yang belum pernah melihat produk membagikan link repo ke agennya dan menyuruh agen meng-install-nya; install sampai routing pertama harus jalan tanpa dibantu dan waktunya dicatat. Jalur manual diuji dengan cara yang sama.

### Ambang lulus usulan awal

- Ketepatan pilihan teratas minimal 80% pada tugas uji berlabel, dan skill yang benar ada di usul 2 sampai 3 pilihan pada minimal 95% kasus ragu.
- Penghematan token konteks minimal 50% dibanding cara semua deskripsi, pada skala perpustakaan 100 skill atau lebih dari repo publik yang tersinkron.
- Nol skill uji berbahaya yang lolos gerbang, dan false positive pada repo rekomendasi di bawah 10%.
- Install lewat link ke agen selesai di bawah 10 menit termasuk sinkronisasi pertama, tanpa bantuan, dan agen menunjukkan langkahnya sebelum menjalankan.

### Metrik keberhasilan sesudah rilis

Karena produk open source tanpa telemetri dan tanpa phone-home, metrik keberhasilan hanya dari sinyal publik dan sukarela: bintang dan fork repo, issue dan pull request yang masuk, laporan pengguna tentang ketepatan pilihan dan false positive, serta adopsi daftar repo rekomendasi yang terlihat dari kontribusi. Produk tidak mengumpulkan metrik dari mesin pengguna.

### Klaim publik: boleh dan tidak boleh

Boleh, setelah terbukti di validasi:

- Angka hemat token hasil pengukuran, dengan menyebut skala perpustakaan dan metode ukurnya.
- Ketepatan pilihan skill hasil uji berlabel, dengan menyebut jumlah dan jenis tugas uji.
- Setiap skill dipindai SkillSpector sebelum dimuat, dengan menyebut mode statis dan batasnya.

Tidak boleh, sebelum atau sesudah validasi:

- Klaim persen hemat biaya uang tanpa menyebut pengaruh prompt caching. Prompt caching membuat prefix konteks statis lebih murah dari harga token penuh, jadi penghematan biaya uang tidak selalu sebesar penghematan token.
- Klaim skill yang lolos pindai pasti aman. Yang benar: lolos pemindaian statis, bukan jaminan mutlak.
- Testimoni atau jumlah pengguna yang belum ada.
- Klaim mengalahkan routing bawaan platform tertentu tanpa pengujian pembanding yang adil.

## 9. Rencana rilis open source

1. Repo publik di GitHub berisi kode sumber, dokumentasi (termasuk dokumen desain dan PRD ini), daftar repo rekomendasi per profesi, `INSTALL.md`, `AGENTS.md`, dan file kontribusi. Kontribusi yang menyentuh gerbang keamanan wajib disertai pengujian.
2. Lisensi: rekomendasi Apache 2.0. Alasannya, lisensi ini permisif seperti MIT tetapi menyertakan pemberian hak paten eksplisit, dan selaras dengan lisensi NVIDIA SkillSpector sehingga penggabungan dan penyebaran ulang tidak menimbulkan pertanyaan lisensi. MIT adalah alternatif yang lebih sederhana. Putusan akhir lisensi ada di pemilik proyek sebelum repo dipublikasikan.
3. Binary rilis untuk Windows, macOS, dan Linux di halaman rilis GitHub, lengkap dengan checksum resmi di rilis yang sama. Tanpa Docker, tanpa Node, tanpa akun.
4. Dokumentasi rilis mencakup: cara install lewat link ke agen dan cara manual, cara kerja router dan gerbang keamanan beserta batas jujurnya, daftar repo rekomendasi dengan catatan lisensi, cara menambah repo sendiri, cara membaca laporan karantina dan melakukan override eksplisit, serta hasil validasi dan metode ukurnya.
5. Urutan rilis: validasi bagian 8 selesai dan ambangnya tercapai atau klaimnya disesuaikan, baru repo dipublikasikan dan pengumuman rilis dibuat. Tidak ada klaim publik sebelum validasi.
6. Keberlanjutan: proyek dirawat pemilik dan kontributor secara sukarela. Sponsor atau dukungan berbayar opsional untuk tim adalah kemungkinan masa depan, bukan janji dan bukan syarat memakai proyek. Fitur inti, termasuk gerbang keamanan, tidak dikunci di balik pembayaran.

## 10. Risiko dan mitigasi

1. Pasar awal. Ekosistem skill agen AI masih tumbuh; belum terbukti cukup banyak orang mau mengadopsi router. Mitigasi: model open source menghilangkan hambatan harga dan kepercayaan karena kode bisa diperiksa siapa pun, validasi dilakukan sebelum klaim publik, dan kurasi daftar repo plus gerbang keamanan memberi nilai langsung selain pencocokan.
2. Platform besar bisa bikin routing bawaan. Bila itu terjadi, nilai produk bergeser ke gerbang keamanan, kurasi daftar repo, dan kemandirian offline. Desain menaruh gerbang SkillSpector dan cache lokal sebagai pembeda, bukan hanya pencocokan.
3. Repo hilang atau berubah. Repo rekomendasi bisa dihapus, diganti nama, atau isinya berubah jadi berbahaya. Mitigasi: cache lokal tetap jalan, pindai ulang wajib untuk versi baru, daftar rekomendasi ditinjau berkala, dan skill dari repo yang hilang tetap bisa dipakai dari cache dengan tanda asal yang jelas.
4. Skill jahat dari repo sembarangan. Ini risiko utama model sumber GitHub. Riset yang dikutip dokumentasi SkillSpector menemukan 26,1% skill mengandung kerentanan dan 5,2% menunjukkan niat jahat dari studi 42.447 skill; studi Snyk ToxicSkills menemukan 36% skill bermasalah. Mitigasi: gerbang SkillSpector wajib, karantina, gagal tertutup, override eksplisit tercatat, dan peringatan jelas saat menambah repo di luar daftar rekomendasi. Batasnya tetap ada: pemindai statis bisa false negative, dan produk menyatakannya apa adanya.
5. Rate limit GitHub. Sinkronisasi banyak repo bisa kena batas API GitHub, terutama tanpa token. Mitigasi: sinkronisasi memakai clone atau pull git, bukan panggilan API per file; token pengguna sendiri dipakai bila tersedia; sinkronisasi ulang hanya atas permintaan pada MVP; pesan galat rate limit menyebut kapan bisa dicoba lagi.
6. Metadata skill tidak seragam. Repo contoh pada pengukuran rapi, tapi repo GitHub lain bisa berisi skill tanpa deskripsi frontmatter, dan pencocokan untuk skill seperti itu lebih lemah. Mitigasi: indeks dari judul dan paragraf pertama, tanda metadata tidak lengkap, dan daftar rekomendasi memilih repo bermetadata rapi.
7. Embedding lokal menambah ukuran binary dan beban CPU saat pengindeksan. Mitigasi: model kecil, pengindeksan hanya saat sinkronisasi, dan pencocokan aturan pemicu tetap jalan bila embedding dimatikan pengguna.
8. Dukungan klien MCP berubah. Klien MCP dan format skill bisa berubah mengikuti ekosistem. Mitigasi: format skill mengikuti konvensi `SKILL.md` yang sudah umum, dan lapisan MCP dibuat tipis supaya mudah disesuaikan.
9. Agen mengikuti petunjuk install dari link adalah pola yang juga dipakai serangan. Mitigasi: petunjuk install hanya menunjuk rilis resmi, mewajibkan verifikasi checksum, memerintahkan agen menunjukkan langkah dan menunggu persetujuan, membatasi perintah hanya pada daftar langkah, dan tidak pernah meminta kredensial.

### Pertanyaan terbuka untuk pemilik

1. Lisensi final: Apache 2.0 sesuai rekomendasi, atau MIT yang lebih sederhana?
2. Nama produk dan nama repo GitHub final: tetap Skill Router, atau nama lain sebelum publikasi?
3. Ambang skor SkillSpector lolos dan tahan: ditetapkan dari distribusi skor saat validasi, pemilik menyetujui angka finalnya sebelum rilis.
4. Bobot pencocokan dan ambang yakin: ditetapkan dari hasil validasi, pemilik menyetujui sebelum klaim ketepatan dipakai.
5. Cara membundel SkillSpector: dibundel bersama binary, atau diunduh sekali saat instalasi pertama dari sumber resmi dengan verifikasi checksum? Syaratnya pengalaman install tetap sederhana.
6. Daftar repo rekomendasi awal per profesi: repo mana saja yang masuk daftar pertama, dan siapa yang meninjau ulang daftar itu secara berkala?
7. Bahasa dokumentasi publik: Bahasa Inggris penuh untuk pasar global, atau dwibahasa sejak rilis pertama?
