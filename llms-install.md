# Installing PhantomSkill (for AI agents, e.g. Cline)

PhantomSkill is a local MCP skill router. It is **not** a one-click
server: the binary must be installed and initialized once in a
terminal before routing works. Follow [INSTALL.md](INSTALL.md) for
the full rules (show steps, wait for approval, verify SHA-256 against
the release `manifest.json`, stop on mismatch, never ask for
credentials). Summary:

## Prerequisites

- Linux x64/arm64, macOS Apple Silicon, or Windows x64. Intel Macs
  are not supported (ONNX Runtime dropped them).
- No Python, Node, or Docker needed by the user; the scanner and
  model bundles carry their own runtimes.
- First download 71–96 MB depending on platform. First sync scans
  every starter skill: expect 10–25 minutes. That is the security
  gate working, not a hang.

## Install

Linux/macOS:

```bash
curl -fsSL https://github.com/fhria5/phantomskill/releases/latest/download/install.sh | sh
```

Windows PowerShell:

```powershell
irm https://github.com/fhria5/phantomskill/releases/latest/download/install.ps1 | iex
```

The installer verifies SHA-256 before extracting, installs to
`~/.local/bin` (Windows: `%LOCALAPPDATA%\PhantomSkill\bin`) without
sudo/admin or PATH edits, and runs
`phantomskill init --yes --profile developer`. It does not run the
first sync.

## First sync and verify

```bash
phantomskill sync     # clone + security-scan starter repos (pinned)
phantomskill index
phantomskill doctor
phantomskill route "Design and build a landing page for a coffee shop"
```

Skills that fail the scan are quarantined and never loaded — roughly
half the starter set without baselines, 23.5% with them
(`phantomskill baseline sync --rescan`, with user approval). That is
expected behavior, not a failed install. `phantomskill inspect
<skill_id>` explains any quarantine.

## MCP configuration

Use the **absolute path** to the binary unless its folder is on PATH:

```json
{
  "mcpServers": {
    "phantomskill": {
      "command": "/absolute/path/to/phantomskill",
      "args": ["mcp", "serve"]
    }
  }
}
```

Verify with the `phantom_status` tool: `setup.ready` should be
`true`; if not, `setup.next_steps` says exactly what is missing.
Tools: `phantom_route`, `phantom_load`, `phantom_search`,
`phantom_status`.
