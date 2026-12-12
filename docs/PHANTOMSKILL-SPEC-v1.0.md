# PhantomSkill

Final Product Specification — v1.0

Status: Brainstorming selesai · Siap masuk desain teknis
Lisensi: Apache 2.0
Bahasa utama: Rust

## 1. Identitas Produk

PhantomSkill adalah Universal AI Skill Router dengan pendekatan Developer Tool, AI Infrastructure, dan Security-First.

Filosofi:

- Invisible Intelligence
- Security Without Compromise
- Context Efficiency
- User Sovereignty

## 2. Arsitektur

- Satu executable dengan modul internal.
- Rust sebagai bahasa utama.
- Tokio untuk jaringan dan asynchronous tasks.
- Synchronous untuk operasi lokal sederhana.
- Blocking workers untuk pekerjaan berat.
- MCP SDK dengan abstraction layer.
- Transport modular: STDIO sebagai prioritas MVP, HTTP sebagai pengembangan berikutnya.

## 3. Modul Utama

1. MCP Server
2. CLI Interface
3. Routing Engine
4. Security Engine
5. Skill Indexer
6. Embedding Engine
7. Local Cache
8. Adapter System

## 4. Penyimpanan dan Konfigurasi

- SQLite + File System.
- TOML + CLI Flags.
- Lokasi data mengikuti standar OS, dengan opsi custom.
- Logging terstruktur dan lokal.
- Tidak ada telemetry default.
- Analytics lokal opsional.

## 5. Skill Discovery dan Routing

- Tiga lapisan pencarian: triggers, embeddings, keyword fallback.
- FastEmbed dengan model kecil.
- Profil proyek dideteksi otomatis dan dapat diedit.
- Local Learning dengan kendali pengguna.
- GitHub sebagai sumber utama MVP.
- Adapter sumber modular untuk pengembangan berikutnya.
- Maksimal 3 skill dimuat pada MVP.
- Token budget adaptif dengan default sekitar 6.000 token dan dapat dikonfigurasi.

## 6. Keamanan

- NVIDIA SkillSpector wajib untuk pemeriksaan keamanan.
- Arsitektur multi-scanner.
- Pemindaian menggunakan mode tanpa LLM.
- Gagal pemeriksaan berarti skill dikarantina.
- Manual override harus tercatat.
- Tidak menjalankan skill yang belum lolos pemeriksaan secara default.

## 7. Sinkronisasi dan Pembaruan

- GitHub Hybrid Sync: manual, startup opsional, terjadwal.
- Cache lokal agar routing tetap berjalan offline setelah sinkronisasi.
- Update PhantomSkill melalui notifikasi dan pembaruan manual.
- Auto-update opsional.
- Starter repository berupa daftar kurasi resmi tanpa membundel skill.

## 8. Distribusi

- Windows, Linux, dan macOS.
- GitHub Releases.
- Package manager.
- Cargo.
- Semantic Versioning.
- Compatibility Matrix.

## 9. Kualitas dan Pengujian

- Unit Testing.
- Integration Testing.
- End-to-End Testing.
- Security Testing.
- Cross-platform Testing.
- GitHub Actions untuk CI/CD.
- Target MVP: Production-Ready.

## 10. Dokumentasi

- README.
- CLI Help.
- Dokumentasi website.

## 11. Batasan MVP

Prioritas implementasi:

1. Single binary.
2. MCP melalui STDIO.
3. Routing tiga lapisan.
4. GitHub sync dan local cache.
5. NVIDIA SkillSpector wajib.
6. Karantina dan audit manual override.
7. Token budget adaptif dengan batas awal yang aman.
8. Kompatibilitas lintas platform.

HTTP transport, sumber Git tambahan, scanner tambahan, dan fitur lanjutan dapat dikembangkan bertahap.

## 12. Prinsip Produk

PhantomSkill harus:

- Ringan dan dapat berjalan lokal.
- Berfungsi offline setelah sinkronisasi.
- Aman secara default.
- Tidak mengirim telemetry.
- Tidak membutuhkan akun pengguna.
- Tidak membutuhkan Docker atau runtime tambahan.
- Memberikan kendali kepada pengguna.

Tahap berikutnya: Technical Architecture & Implementation Blueprint.
