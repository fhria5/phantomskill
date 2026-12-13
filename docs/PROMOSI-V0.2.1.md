# Paket promosi PhantomSkill v0.2.1 — siap posting, belum diposting

Disiapkan 13 Des 2026. **Tidak ada yang diposting, dikirim, atau
didaftarkan ke kanal mana pun dari dokumen ini.** Setiap kanal butuh
persetujuan pemilik per kanal sebelum jalan.

Produk: https://github.com/fhria5/phantomskill
Rilis: https://github.com/fhria5/phantomskill/releases/tag/v0.2.1

## Angka yang boleh dipakai (dan yang dilarang)

Boleh, karena terukur:

- Hemat token konteks ~70% pada skala 239 skill yang lolos gerbang
  (7.368 token deskripsi permanen vs 412 token definisi tool MCP +
  rata-rata 1.795 token isi skill termuat per tugas, tokenizer asli).
- Top-1 routing 85,1% pada korpus uji Fase 3 (239 skill, 47 tugas
  Inggris + Indonesia).
- Kebutuhan murni (tanpa menyebut nama layanan) pada set tahan yang
  tidak dipakai menyetel: ~61% top-1 (Inggris 64,3%, Indonesia 57,1%).
  Ini angka kebutuhan murni yang jujur; jangan pakai 89,6% set terlihat.
- Karantina 0 bocor di semua set uji (skill gagal pindai tidak pernah
  di-route/dimuat).
- Ukuran unduhan pertama v0.2.1 per platform 71–96 MB (total 3 paket:
  linux-x64 96,2 MB, linux-arm64 90,7 MB, macos-arm64 70,7 MB,
  windows-x64 70,9 MB), SHA-256 diverifikasi sebelum ekstrak.
- Karantina starter 23,5% sesudah baseline kurasi (sekitar separuh
  tanpa baseline) — sebut apa adanya bila ditanya, jangan disembunyikan.

Dilarang mengklaim:

- Install di bawah 10 menit (sync pertama starter 35 skill terukur
  belasan menit; README menyebut kisaran 10–25 menit).
- False positive di bawah 10% (target itu tidak tercapai; lantai
  aturan keras saja 20,6% di repo starter).
- Keamanan mutlak / "skills are safe" (pindai statis, lolos bukan
  jaminan; README sendiri bilang begitu).
- Indonesia setara Inggris (57,1% vs 64,3% di set tahan).
- "Zero runtime dependencies" (bundle pemindai membawa runtime
  terisolasi sendiri, model membawa ONNX Runtime; yang benar:
  pengguna tidak perlu memasang Python/Node/Docker sendiri).
- Homebrew/crates.io sudah bisa dipakai (tap dan publish crates.io
  belum dilakukan pemilik; jangan arahkan orang ke sana dulu).

---

## 1. Draf posting launch (Inggris)

### 1a. Show HN

Judul:

> Show HN: PhantomSkill – load only the agent skills that match your
> task, after a security scan

Isi:

> Agent skills are great until you have a few hundred of them. Every
> skill description sits in your context permanently, whether the task
> needs it or not — and skills are instructions your agent will follow,
> so installing them unscanned is its own problem.
>
> PhantomSkill is a local skill router (single Rust binary, MCP over
> STDIO, Apache 2.0). You point it at GitHub skill repositories. It
> clones them into a local cache, runs every skill through a
> fail-closed security gate (NVIDIA SkillSpector in `--no-llm` mode
> plus our own rules for concealment-from-user instructions and
> credential-access-plus-transmission), and quarantines anything that
> fails, errors, or times out. Quarantined skills are never routed or
> loaded; a human can override with a mandatory reason, audit-logged.
>
> At task time it routes: trigger phrases, a local quantized embedding
> model (all-MiniLM-L6-v2), and keyword matching pick at most 3
> approved skills inside a token budget, exposed to your agent as four
> MCP tools (`phantom_route`, `phantom_load`, `phantom_search`,
> `phantom_status`). No account, no telemetry, offline after first sync.
>
> Measured on our validation corpus (239 public skills that passed the
> gate, 47 English/Indonesian tasks): top pick correct 85% of the
> time, and context use ~70% lower than loading all 239 descriptions
> permanently (7,368 tokens vs 412 tool tokens + ~1,795 average loaded
> content, real tokenizer). On a held-out set of "pure need" tasks that
> never name a service, top-1 is ~61% — that's the honest number for
> vague tasks, and routing Indonesian tasks (57%) still trails English
> (64%). Quarantined skills leaked 0 times across our tests.
>
> Honest limits: the scan is static analysis, so passing is not a
> safety guarantee. On the pinned starter repos, 23.5% of skills are
> quarantined even after curated baselines, mostly hard rules firing
> on skills that legitimately mention credentials or shell access —
> `phantomskill inspect` shows exactly which rule fired, with source
> snippets. First sync scans everything, so expect 10–25 minutes for
> the 35-skill starter set, not a 10-minute install. Download is
> 71–96 MB depending on platform, SHA-256-verified before extraction.
> Intel Macs are not supported (ONNX Runtime dropped them).
>
> Install (Linux/macOS; Windows PowerShell one-liner in the README):
>
> `curl -fsSL https://github.com/fhria5/phantomskill/releases/latest/download/install.sh | sh`
>
> Or hand the repo link to your coding agent — INSTALL.md is written
> for agents: show steps, wait for approval, verify checksums, stop on
> mismatch.
>
> Repo: https://github.com/fhria5/phantomskill
> Release: https://github.com/fhria5/phantomskill/releases/tag/v0.2.1
>
> I'd especially like feedback on the quarantine rate — is 23.5% with a
> clear inspect/override path acceptable, or is that a deal-breaker?

Catatan HN: posting Show HN harus dari akun pemilik, siap membalas
komentar teknis beberapa jam pertama. Jangan minta upvote ke siapa pun
(pelanggaran aturan HN, bisa kena flag). Judul tanpa klaim berlebihan.

### 1b. r/ClaudeAI (dan subreddit sejenis, cek aturan self-promo dulu)

Judul:

> I built a local router so Claude Code only loads the skills that
> match the task — and every skill gets security-scanned first

Isi (lebih pendek, nada komunitas):

> If you've installed a few skill packs, you've seen the problem:
> hundreds of skill descriptions permanently in context, and no idea
> what half of them instruct your agent to do.
>
> PhantomSkill (open source, Apache 2.0, single Rust binary) syncs
> skill repos from GitHub, scans every skill through a fail-closed
> gate (NVIDIA SkillSpector `--no-llm` + custom rules), quarantines
> failures, and at task time loads at most 3 matching approved skills
> via MCP. Works with Claude Code, Cursor, OpenCode, anything MCP.
>
> Numbers from our test corpus (239 skills, 47 EN/ID tasks): 85%
> top-1 routing, ~70% less context than loading all descriptions.
> Held-out "pure need" tasks: ~61%. First sync takes a while
> (10–25 min for the starter set — it scans everything), download is
> 71–96 MB, and ~23.5% of starter skills land in quarantine with an
> inspect/override path. Static scan, not a safety guarantee.
>
> https://github.com/fhria5/phantomskill
>
> Happy to answer questions, especially from people with big skill
> collections — how many skills are you carrying, and does routing
> solve a real problem for you or is manual selection fine?

Catatan: banyak subreddit membatasi self-promo (rasio 9:1, hari
tertentu, flair). Cek aturan r/ClaudeAI saat akan posting; jangan
cross-post teks identik ke banyak subreddit sekaligus.

### 1c. X thread pendek (5 post)

1. > Your AI agent is carrying hundreds of skill descriptions in
   > context for every task. Most of them are irrelevant to what
   > you're doing right now.
   >
   > I built PhantomSkill: a local router that loads only the skills
   > that match your task. 🧵
2. > Skills come from GitHub repos you choose. Before any skill can
   > load, it passes a fail-closed security gate (NVIDIA SkillSpector
   > + custom rules). Fail, error, or timeout = quarantined, never
   > routed. Override is human-only, reason required, audit-logged.
3. > Measured on 239 public skills / 47 tasks: 85% top-1 routing,
   > ~70% less context than loading every description permanently.
   > Held-out vague "pure need" tasks: ~61%. No inflated numbers —
   > full reports are in the repo.
4. > Single Rust binary, MCP over STDIO, no account, no telemetry,
   > offline after first sync. Linux x64/arm64, macOS Apple Silicon,
   > Windows x64. Download 71–96 MB, SHA-256-verified before extract.
5. > Open source (Apache 2.0):
   > https://github.com/fhria5/phantomskill
   >
   > Or just hand the repo link to your coding agent and ask it to
   > install — INSTALL.md is written for agents, checksums first.

Catatan X: lampirkan screenshot terminal `route` + `inspect` atau GIF
singkat; thread tanpa visual jauh lebih lemah. Jangan tag akun besar
tanpa alasan.

---

## 2. Entri direktori MCP

Teks entri siap pakai (sesuaikan batas karakter tiap direktori):

- Nama: PhantomSkill
- Deskripsi ≤100 karakter (Official Registry):
  `Local skill router: security-scans agent skills, loads only matches via MCP.`
- Deskripsi panjang:
  > PhantomSkill is a local AI skill router. It syncs agent-skill
  > repositories from GitHub, runs every skill through a fail-closed
  > security gate (NVIDIA SkillSpector `--no-llm` plus custom rules),
  > quarantines anything that fails, and loads at most 3 matching
  > approved skills per task into your agent over MCP — so context
  > stays clean instead of carrying hundreds of skill descriptions.
  > Single Rust binary, no account, no telemetry, offline after first
  > sync.
- Kategori: developer tools / productivity / agent infrastructure
  (pilih yang tersedia di direktori).
- Repo: https://github.com/fhria5/phantomskill
- Lisensi: Apache-2.0
- Transport: STDIO lokal. Perintah server: `phantomskill mcp serve`
- Install:
  `curl -fsSL https://github.com/fhria5/phantomskill/releases/latest/download/install.sh | sh`
  (Windows: `irm https://github.com/fhria5/phantomskill/releases/latest/download/install.ps1 | iex`)
- Tool: `phantom_route`, `phantom_load`, `phantom_search`,
  `phantom_status`

Direktori terverifikasi ada (riset web 13 Des 2026; cek ulang syarat
saat submit, harga/antrean bisa berubah):

| Direktori | Cara submit | Syarat/catatan | Risiko |
|---|---|---|---|
| Official MCP Registry — https://modelcontextprotocol.io/registry/quickstart | CLI `mcp-publisher`: `server.json`, login GitHub (namespace `io.github.fhria5/...`), publish | Jalur MCPB (bundle `.mcpb` di GitHub Release + `fileSha256`) tidak butuh crates.io/toolchain pengguna; jalur cargo butuh crate terbit. Deskripsi maks 100 karakter | Masih preview, breaking change mungkin. Ini upstream yang di-ingest direktori lain, jadi dampaknya paling besar |
| Glama — https://glama.ai/mcp/servers | Form Add MCP Server (URL repo + nama + deskripsi); claim via `glama.json` di root repo | Repo GitHub publik, lisensi jelas | Cek otomatis lisensi/security/health; mungkin perlu build spec agar introspection jalan. Badge Glama wajib untuk awesome-mcp-servers |
| awesome-mcp-servers — https://github.com/punkpeye/awesome-mcp-servers | PR GitHub ke README, kategori + alfabet | **Wajib badge listing Glama di README dulu** | Review maintainer, waktu tidak pasti |
| mcp.so — https://mcp.so/submit | Form web, URL repo + nama | Gratis | Review manual tanpa SLA; opsi berbayar $39 tidak perlu |
| mcpservers.org — `mcpservers.org/submit` | Form web + email kontak | Gratis | Review s.d. ~2 minggu; premium tidak perlu |
| MCP Market — https://mcpmarket.com/submit | Form web URL repo + email, tanpa akun | Gratis antrean panjang (dilaporkan 4–6 minggu) | Opsi berbayar ter-preselect di form, hati-hati; $29 tidak perlu |
| Cline MCP Marketplace — https://github.com/cline/mcp-marketplace | Issue GitHub template submission | Logo PNG 400×400, `llms-install.md`, Cline harus bisa setup dari README | Review menilai traction/maturitas; proyek baru bisa tertunda |
| Cursor Directory — `cursor.directory/plugins/new` | Sign in, tempel URL repo | Perlu `.mcp.json` di repo | Listing disembunyikan sampai security scan otomatis lolos |
| Smithery — https://smithery.ai/new | Akun + bundle MCPB via CLI | Bundle per platform harus dirawat tiap rilis | Paling ribet; ada laporan bug CLI publish. Opsional, taruh belakang |
| PulseMCP — `www.pulsemcp.com/submit` | Submit sedang PAUSED | Mereka menyarankan Official Registry, ingest otomatis saat dibuka | Jangan tunggu; cukup lewat registry resmi |

Persiapan teknis sebelum submit (pekerjaan repo, bukan posting):
bundle `.mcpb` untuk registry resmi, `glama.json`, `.mcp.json`,
`llms-install.md`, logo 400×400. Masing-masing butuh persetujuan
pemilik sebelum dibuat/dipasang.

---

## 3. Paket per profesi (daftar repo rekomendasi, bukan bundel skill)

Prinsip tetap: PhantomSkill hanya merekomendasikan alamat repo; skill
diunduh dari GitHub pengguna sendiri dan wajib lolos gerbang
SkillSpector. Jumlah skill di bawah snapshot hasil pencarian
13 Des 2026, bisa berubah; verifikasi ulang saat ingest.

Sudah terverifikasi di proyek: `anthropics/skills` (±19 skill),
`obra/superpowers` (±15), `ComposioHQ/awesome-claude-skills`
(katalog besar ±864 entri, banyak integrasi layanan).

| Profesi | Repo inti rekomendasi | Catatan |
|---|---|---|
| Developer | `mattpocock/skills` (https://github.com/mattpocock/skills, ±27–38, MIT) + `addyosmani/agent-skills` (https://github.com/addyosmani/agent-skills, 26, MIT); web tambah `vercel-labs/agent-skills` (https://github.com/vercel-labs/agent-skills, 9, MIT) | Overlap kecil; ketiganya format SKILL.md |
| Data / analisis | `nimrodfisher/data-analytics-skills` (https://github.com/nimrodfisher/data-analytics-skills, 31) | Kualitas data, analisis, storytelling |
| Marketing / konten | `coreyhaines31/marketingskills` (https://github.com/coreyhaines31/marketingskills, MIT) | Pilih satu repo marketing saja; alternatif `kostja94/marketing-skills` (160+ diklaim) dan `ericosiu/ai-marketing-skills` overlap SEO/copy besar |
| Desain | `pbakaus/impeccable` (https://github.com/pbakaus/impeccable, 1 skill/24 command, Apache-2.0) + `nextlevelbuilder/ui-ux-pro-max-skill` (https://github.com/nextlevelbuilder/ui-ux-pro-max-skill, MIT) | `uxpilot-ai/frontend-design-skill` bergantung layanan UX Pilot, tandai bila dipakai |
| Produktivitas / ops | `anthropics/skills` (cek lisensi per skill, dokumen source-available) + bucket productivity `mattpocock/skills` | `OpenSenseNova/SenseNova-Skills` terikat ekosistem SenseNova/API, bukan inti |
| Riset / akademik | `zirui-song/claude-skills` (https://github.com/zirui-song/claude-skills, ekonomi/keuangan empiris) | `lingzhi227/agent-research-skills` (31) **ditahan**: tidak ada file LICENSE dan audit campuran menurut hasil pencarian; jangan masuk paket sebelum lisensi + SkillSpector jelas |

Katalog discovery (bukan sumber paket langsung):
`beginwithu/agent-skills` (agregator 1.149 skill, risiko duplikasi
tinggi) dan `Sagargupta16/awesome-skills` (indeks kurasi).

Format paket yang disarankan: halaman/README per profesi berisi daftar
`phantomskill repo add <url>` + peringatan karantina wajar + perintah
`inspect` untuk yang tertahan. Jangan janjikan semua skill lolos
gerbang; justru itu nilai jualnya.

---

## 4. Urutan promosi berperingkat + risiko

1. **Official MCP Registry (jalur MCPB) + Glama.** Dampak menyebar
   (direktori lain ingest dari registry; badge Glama membuka
   awesome-mcp-servers), tanpa perlu akun komunitas atau momentum.
   Risiko: perlu bundle `.mcpb` dibuat dan dirawat; registry masih
   preview. Effort sedang, hasil permanen.
2. **Show HN.** Audiens paling tepat untuk klaim terukur + batas
   jujur; satu posting bagus bisa jadi sumber star dan feedback
   teknis terbaik. Risiko: komentar akan menyerang karantina 23,5%,
   ukuran 71–96 MB, dan sync belasan menit — draf sudah menyebutnya
   duluan. Butuh pemilik siap membalas hari itu juga. Sekali tembak,
   jangan diulang-ulang.
3. **r/ClaudeAI.** Audiens pengguna skill langsung. Risiko: aturan
   self-promo, downvote bila terasa iklan; nada draf dibuat
   diskusi, bukan sales. Posting sesudah HN agar ada bukti sosial
   awal, atau sebelum bila mau uji pesan lebih dulu.
4. **Form direktori gratis paralel** (mcp.so, mcpservers.org,
   MCP Market free queue) + PR awesome-mcp-servers sesudah badge
   Glama. Risiko rendah, hasil lambat; jangan bayar opsi skip-review.
5. **X thread.** Murah, tapi tanpa pengikut/visual hasilnya kecil;
   jadikan penguat sesudah HN/Reddit, bukan pembuka. Risiko: klaim
   dipotong konteks, thread harus tetap jujur per post.
6. **Cline Marketplace + Cursor Directory.** Butuh aset tambahan
   (logo, `llms-install.md`, `.mcp.json`). Risiko: review menolak
   proyek minim traction; kerjakan sesudah ada star/pengguna awal.
7. **Smithery / PulseMCP.** Smithery effort bundle paling besar,
   PulseMCP submit tertutup. Tunda; ingest otomatis dari registry
   resmi menutup PulseMCP.

Rekomendasi pertama: **Official MCP Registry + Glama** (permanen,
menyebar sendiri), lalu **Show HN** sebagai momen launch publik
sesudah listing direktori hidup, supaya orang yang datang dari HN
menemukan PhantomSkill di mana-mana.

Yang tetap keputusan pemilik: posting per kanal, pembuatan bundle
`.mcpb`/`glama.json`/`.mcp.json`/`llms-install.md`/logo, repo
Homebrew tap + secret, publish crates.io, dan nasib false positive
starter 23,5%.
