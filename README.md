# PhantomSkill

Universal AI skill router: loads only the skills that match your task into
your AI agent, so context stays clean and tokens are not spent on hundreds
of skill descriptions you are not using.

Open source (Apache 2.0). Runs entirely on your machine. No account, no
telemetry, no Docker. Skills come from GitHub repositories you choose;
PhantomSkill does not bundle anyone's skills.

## Measured results

From our Phase 3 validation on 239 public skills that passed the security
gate, across 47 English and Indonesian tasks:

- The router's top pick was the right skill in **85%** of tasks.
- Context token use was about **70% lower** than loading all 239 skill
  descriptions permanently (measured with a real tokenizer: 7,368 tokens
  of descriptions vs. 412 tokens of MCP tool definitions plus an average
  1,795 tokens of loaded skill content per task).
- Skills that fail the security scan are never loaded: **0 leaks** in our
  quarantine-target tests.
- First download is **71-96 MB** depending on platform in v0.2.1
  (binary, scanner bundle, and embedding model; `.tar.gz` on Unix,
  `.zip` on Windows), verified by SHA-256 before anything is
  extracted. The release manifest is the source of truth for exact
  sizes.

These numbers come from one test corpus dominated by automation skills;
your mileage will vary. Full reports are in `docs/`.

## How it works

1. **Sync.** PhantomSkill clones the skill repositories you pick (a curated
   starter list is included as repository addresses only, no bundled
   skills) into a local cache.
2. **Security gate.** Every skill is scanned before it can ever be loaded:
   NVIDIA SkillSpector in `--no-llm` mode, plus PhantomSkill's own rules
   for concealment-from-user instructions and credential-access-plus-
   transmission combinations, plus a completion inspection for the parts
   the scanner cannot parse. Anything that fails, errors, or times out is
   **quarantined** — fail-closed. Quarantined skills are never routed or
   loaded. A human can override a quarantine from the CLI with a mandatory
   reason; every override is audit-logged and expires when the skill
   content changes.
3. **Routing.** For each task, three layers score the approved skills:
   trigger phrases, a local embedding model (all-MiniLM-L6-v2, quantized),
   and keyword matching, with an Indonesian-to-English bridge dictionary.
   At most 3 skills are loaded, inside a configurable token budget
   (default about 6,000 tokens). If nothing matches well enough, the
   router says so instead of forcing a skill. Route results always
   include an additive `top_candidates` list (top 3 with scores and
   reasons) for transparency; `skills`/`status` keep their meaning.
   If the best score is below the confidence threshold (default 0.55)
   and that candidate has no keyword/trigger hit (embedding-only
   similarity), the status is `no_match` instead of a weak suggestion;
   weak candidates with a keyword/trigger hit are still returned as
   `suggestions`.
4. **MCP.** Your agent talks to PhantomSkill over MCP (STDIO) with four
   tools: `phantom_route`, `phantom_load`, `phantom_search`,
   `phantom_status`. After the first sync everything works offline.

Honest limits: the scan is static analysis (no LLM scan), so passing is not a guarantee
of safety. See `docs/DECISIONS.md` for the threat model, blind spots,
and open owner decisions. Some legitimate skills will be quarantined — on our pinned
starter repositories the quarantine rate is 23.5% after installing the
curated baselines (about half without them), mostly hard rules
firing on skills that legitimately mention credentials or shell access;
the human override exists for exactly that. Dependency vulnerability
checking is reported honestly as `vuln_check`: `not_run` when no local
OSV snapshot exists (the scanner's static fallback is not a CVE check),
`snapshot (age N days)` / `stale (age N days)` for a local snapshot
(`osv/PyPI/all.zip`, `osv/npm/all.zip`; fresh means at most
`security.osv_max_age_days`, default 30), or `online` only when you
explicitly set `security.osv_lookup = true` (dependency names are then
sent to OSV.dev). A skill is only `fully_verified` with a fresh snapshot
or online lookup. By default a `pass` verdict is routable even when `vuln_check` is
`not_run`. Set `security.require_fully_verified = true` in
`config.toml` to require `fully_verified` for routing/loading:
the latest scan for the skill's current content must have passed
with `vuln_check` online or a fresh local snapshot (snapshot age at
scan time is not stored, so snapshot freshness is evaluated when
routing). Approved skills that are not `fully_verified` are then
excluded from route/search and refused by load. A human quarantine
override (mandatory reason, audit-logged) still applies under this
policy and stays flagged `overridden` — the policy does not silently
cancel an explicit human decision. Setting `security.osv_snapshot_refresh = true` makes
sync download fresh OSV bulk snapshots when the local one is missing or
stale; it is off by default and is the only other network use besides
the repositories you sync and the one-time setup downloads. First-run
cost: two bulk archives downloaded once, then only when
the snapshot passes `security.osv_max_age_days`. Measured
2026-12-17 from this sandbox: PyPI 38,736,303 bytes + npm
224,586,020 bytes = 263,322,323 bytes total, 83 s wall for the sync
that refreshed them. Budget roughly a quarter gigabyte per refresh.

Scan timeouts: `security.scan_timeout_secs` (default 300, range
1..=3600) caps each skill scan; `security.scan_budget_secs` (default
0 = unlimited) caps a whole sync. A timeout or scanner error is
recorded as verdict `error`, the skill stays quarantined
(fail-closed), and errors are never cache hits, so the next sync
retries. One chronically slow skill therefore costs up to the
per-skill timeout on every sync (measured on the pinned starter:
one skill hits the 300 s cap). Opt in to
`security.scan_error_skip_after = N` to stop retrying after N
consecutive errors for the same content: the skill is skipped with a
visible reason in the sync report (`chronic_error_skips`), stays
quarantined, and is retried again if its content changes or you set
the value back to 0 (the default, never skip). Both archives must
download and validate as complete zips before either replaces the old
snapshot; on any failure the old snapshot stays, sync reports
`osv_refresh_error`, and `vuln_check` is never upgraded. Offline with
refresh enabled behaves the same way: the error is reported and the
previous posture (`not_run`/`stale`/fresh snapshot) is kept. A snapshot
is only recognized when both `osv/PyPI/all.zip` and `osv/npm/all.zip`
are complete archives; corrupt `snapshot.json` metadata reports
`not_run`, never a pass.

## Install

### One line (Linux/macOS, Windows)

```bash
curl -fsSL https://github.com/fhria5/phantomskill/releases/latest/download/install.sh | sh
```
```powershell
irm https://github.com/fhria5/phantomskill/releases/latest/download/install.ps1 | iex
```

The installer is a short readable script in this repo (`install.sh` /
`install.ps1`): it detects your platform, downloads `manifest.json` and
the binary package (`.tar.gz` on Unix, `.zip` on Windows) from GitHub
Releases, verifies SHA-256 **before** extracting or running anything,
installs to `~/.local/bin` (Windows: `%LOCALAPPDATA%\PhantomSkill\bin`)
without sudo/admin and without editing your PATH or shell rc, then runs
`phantomskill init --yes --profile developer`, which downloads the
scanner, model, and curated baselines — also SHA-256-verified before
extraction. It does **not** run the first sync for you.

`curl | sh` means running a script you have not read; if you prefer not
to, use the manual verified path below or the agent path. Overrides:
`PHANTOMSKILL_INSTALL_DIR`, `PHANTOMSKILL_VERSION` (pin a release tag),
`PHANTOMSKILL_NO_INIT=1`.

Intel Macs are not supported: ONNX Runtime no longer ships builds for
them. Supported: Linux x64/arm64, macOS Apple Silicon, Windows x64.
macOS Gatekeeper / Windows SmartScreen may warn about the unsigned
binary; that is expected for now.

Homebrew and Cargo installs are planned but **not available yet** —
the tap and the crates.io publish have not happened. Use the one-line
installer, the agent path, or the manual path below.

### With your AI agent

Share this repository's link with your coding agent (Claude Code,
OpenCode, Hermes, or similar) and ask it to install PhantomSkill. The
agent follows [INSTALL.md](INSTALL.md): show the steps, wait for your
approval, verify SHA-256 checksums against the release manifest before
running anything, stop on mismatch, never ask for credentials.

### Manually

Download from the GitHub Releases page for your platform:

- `phantomskill-<target>.tar.gz` (Windows: `.zip`) — the binary
- `manifest.json` — SHA-256 and size of every artifact

Verify the binary package checksum against `manifest.json`, extract it
(`tar -xzf ...` / `Expand-Archive`), put `phantomskill` where you want
it, then:

```bash
phantomskill init --profile developer   # shows artifacts+sizes, asks [Y/n],
                                        # downloads scanner+model+baselines
                                        # (SHA-256 verified before extract)
phantomskill sync      # clone + security-scan the starter repositories
phantomskill index     # build the routing index
phantomskill doctor    # check scanner, model, database
phantomskill route "Design and build a landing page for a coffee shop"
```

`init` without flags downloads from the latest official release after
an interactive confirmation; `--yes`/`-y` is the non-interactive form,
`--release-tag vX.Y.Z` pins a release, and the air-gapped form stays:
`phantomskill init --offline --scanner-archive <file> --scanner-sha256
<hex> --model-archive <file> --model-sha256 <hex>` (old `.tar.xz`
packages from v0.1.3 are still accepted there).

The first sync scans every skill, so it takes a while (roughly 20
seconds per skill; the starter set is 35 skills — expect on the order
of 10-25 minutes; there is no measured under-10-minute install).
Scanning runs in parallel: by default min(4, CPU cores) workers (`sync --concurrency <1-32>` overrides; each worker is one
scanner process, so RAM is the real limit on small machines). Progress
with an ETA shows on stderr; `--quiet` hides it, `--progress
tty|log|json|off` forces a mode, and with `--json` stdout stays pure
JSON while progress events go to stderr as JSON lines. Later
syncs reuse cached verdicts (keyed by content hash, scanner version, and
gate version), report scanned/skipped counts, rescan only what changed,
and print a change report (`phantomskill changes` replays the last one:
added/removed/modified skills and approved/quarantined transitions). You do not
need to install Python, Node, or Docker yourself; the scanner bundle
carries its own isolated runtime and the model bundle carries ONNX
Runtime — that is not the same as "zero runtime dependencies", and we
do not claim it.

Curated baselines for the starter repositories ship in the release
(`phantomskill-baselines-<version>.tar.gz`); `init` stores them verified
under `baselines/curated/` in the data dir. Install them in bulk with
`phantomskill baseline sync` (downloads the baselines package for your
binary's release, SHA-256-verified; `--from-dir <path>` works offline,
`--rescan` rescans affected repositories right away). It only installs
entries whose `content_hash` still matches your indexed skills, never
overwrites a baseline you added yourself, and never touches overrides.
Per-skill `phantomskill baseline add <skill_id> <file.yaml> --reason
"..."` remains available. Baselines only suppress reviewed non-hard
findings; they can never suppress hard rules. To see why a skill is
quarantined — hard vs non-hard findings with source snippets and a
deterministic next-step hint — run `phantomskill inspect <skill_id>`
(exit 0 approved, 2 quarantined, 1 not found; `--json` for scripts).

## Connect your agent (MCP)

PhantomSkill serves MCP over STDIO: `phantomskill mcp serve`. Add it to
your client's MCP configuration, for example:

```json
{
  "mcpServers": {
    "phantomskill": {
      "command": "/path/to/phantomskill",
      "args": ["mcp", "serve"]
    }
  }
}
```

Claude Code: `claude mcp add phantomskill -- /path/to/phantomskill mcp serve`
(or the JSON above in `.mcp.json`). Cursor: the same JSON in
`.muse/mcp.json`. OpenCode: an `mcp` entry in `opencode.json` with
`"type": "local"` and `"command": ["/path/to/phantomskill", "mcp", "serve"]`.
If you use a custom data directory, add `"--data-dir", "/path/to/data"`
before `mcp`.

Then ask your agent to route tasks through `phantom_route` and load the
selected skills with `phantom_load`.

## CLI overview

```bash
phantomskill init --profile developer   # download+verify scanner/model/baselines, starter repos
phantomskill repo add <github-url>      # add a skill repository
phantomskill sync                       # fetch, scan, quarantine or approve
phantomskill list                       # indexed skills and their status
phantomskill quarantine list            # held skills, reasons + findings summary (--json, --export <file>)
phantomskill quarantine report          # batch review grouped by rule with evidence locations (--json, --export <file>)
phantomskill inspect <skill_id>         # hard/non-hard findings, snippets, guidance
phantomskill baseline sync              # install curated baselines (hash-checked)
phantomskill override <skill_id> --reason "..."   # human override, audit-logged
phantomskill index                      # rebuild routing index
phantomskill route "<task>"             # test routing from the terminal
phantomskill search "<keywords>"
phantomskill doctor
phantomskill update                     # local freshness only, no network
phantomskill update --check             # query official release manifest once; never auto-updates
phantomskill report                     # local gate calibration (opt-in logging.local_analytics)
phantomskill mcp serve                  # MCP STDIO server for your agent
```

Every command supports `--json` for agents and scripts, and
`--data-dir <path>` (or the `PHANTOMSKILL_HOME` environment variable) to
choose where data lives. Default locations follow OS conventions.

## Security model in one paragraph

Skills are instructions your agent will follow, so PhantomSkill treats
them as untrusted until scanned. The gate is fail-closed: no scanner, no
scan, no load. Scanner bundles and the embedding model are pinned and
SHA-256-verified before extraction; a checksum mismatch stops setup.
Release packages are SHA-256-verified against `manifest.json` from
the same release; no cosign/SLSA signature is published or verified
yet, and the installer and `init` say so. Skill content is hash-verified again before loading. Overrides are
human-only, reason-required, audit-logged, and expire on content change.
There is no telemetry and no phone-home; network use is limited to the
repositories you sync, the one-time setup downloads, and — only if you
explicitly enable them — OSV online lookup or OSV snapshot refresh.

## License and attribution

Apache License 2.0; see [LICENSE](LICENSE) and [NOTICE](NOTICE).

The scanner component is based on
[NVIDIA SkillSpector](https://github.com/NVIDIA/SkillSpector)
(Apache 2.0), pinned per release and shipped as a separate bundle with
its own license and third-party notices inside. The embedding model is
all-MiniLM-L6-v2 (quantized). Starter repositories are curated address
lists only; the skills themselves belong to their authors and are fetched
from GitHub at sync time.

Design and validation reports: `docs/PHANTOMSKILL-SPEC-v1.0.md`,
`docs/BLUEPRINT-TEKNIS.md`, `docs/FASE0-REPORT.md` … `docs/FASE4-REPORT.md`.
