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
- First download is **59-79 MB** depending on platform (Linux x64
  78.8 MB in v0.1.0; binary, scanner bundle, and embedding model),
  verified by SHA-256 before anything is extracted.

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
   router says so instead of forcing a skill.
4. **MCP.** Your agent talks to PhantomSkill over MCP (STDIO) with four
   tools: `phantom_route`, `phantom_load`, `phantom_search`,
   `phantom_status`. After the first sync everything works offline.

Honest limits: the scan is static analysis, so passing is not a guarantee
of safety. Some legitimate skills will be quarantined — on our pinned
starter repositories the quarantine rate is 23.5% after installing the
curated baselines (about half without them), mostly hard rules
firing on skills that legitimately mention credentials or shell access;
the human override exists for exactly that. Dependency vulnerability
checking runs offline against a local fallback, not a live CVE database,
and reports say so.

## Install

### With your AI agent (recommended)

Share this repository's link with your coding agent (Claude Code,
OpenCode, Hermes, or similar) and ask it to install PhantomSkill. The
agent follows [INSTALL.md](INSTALL.md): download the release binary for
your OS, verify its SHA-256 against the release manifest, set up the
scanner and model bundles (also checksum-verified), sync the starter
repositories, register the MCP server, and report back. It will show you
the steps and wait for your approval before running anything, and it will
never ask for credentials.

### Manually

Download from the GitHub Releases page for your platform
(Linux x64/arm64, macOS arm64, Windows x64). Intel Macs are not
supported: ONNX Runtime no longer ships builds for them.

- `phantomskill-<target>.xz` (or `.zip` on Windows) — the binary
- `phantomskill-scanner-<version>-<target>.tar.xz` — security scanner bundle
- `phantomskill-model-all-MiniLM-L6-v2-quantized-<target>.tar.xz` — embedding model
- `manifest.json` — SHA-256 and size of every artifact

Verify the binary's checksum against `manifest.json`, extract it, then:

```bash
phantomskill init --profile developer \
  --scanner-archive phantomskill-scanner-<version>-<target>.tar.xz \
  --scanner-sha256 <sha256-from-manifest> \
  --model-archive phantomskill-model-all-MiniLM-L6-v2-quantized-<target>.tar.xz \
  --model-sha256 <sha256-from-manifest>
phantomskill sync      # clone + security-scan the starter repositories
phantomskill index     # build the routing index
phantomskill doctor    # check scanner, model, database
phantomskill route "Build a landing page for a coffee shop"
```

The first sync scans every skill, so it takes a while (roughly 20 seconds
per skill; the starter set is 35 skills). Later syncs reuse cached
verdicts and only rescan what changed. You do not need Python, Node, or
Docker; the scanner bundle carries its own isolated runtime.

Curated baselines for the starter repositories live in
`starter/baselines/`. After the first sync you can install them with
`phantomskill baseline add <skill_id> <file.yaml> --reason "..."` and sync
again. Baselines only suppress reviewed non-hard findings; they can never
suppress hard rules.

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
phantomskill init --profile developer   # set up data dir, scanner, model, starter repos
phantomskill repo add <github-url>      # add a skill repository
phantomskill sync                       # fetch, scan, quarantine or approve
phantomskill list                       # indexed skills and their status
phantomskill quarantine list            # held skills and why
phantomskill override <skill_id> --reason "..."   # human override, audit-logged
phantomskill index                      # rebuild routing index
phantomskill route "<task>"             # test routing from the terminal
phantomskill search "<keywords>"
phantomskill doctor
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
Skill content is hash-verified again before loading. Overrides are
human-only, reason-required, audit-logged, and expire on content change.
There is no telemetry and no phone-home; network use is limited to the
repositories you sync and the one-time setup downloads.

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
