# Registry + Glama submission report (2026-12-13)

Owner approved on 2026-12-13: upload the MCPB bundles, submit to the
Official MCP Registry and Glama. Nothing else was posted (no Show HN,
no Reddit, no X, no other directories).

## Done and verified live

- Four MCPB bundles were built from the official v0.2.2 release
  binaries (release package checksums verified against `SHA256SUMS`
  before packing; manifests validated with `@anthropic-ai/mcpb` 2.1.2,
  schema 0.4; Linux bundle smoke-tested over MCP STDIO, 4 tools listed)
  and uploaded to the existing v0.2.2 GitHub Release by the new
  manually dispatched workflow
  `.github/workflows/publish-mcpb-registry.yml`
  (run 49120535111, success):
  - `phantomskill-linux-x64.mcpb` (8,426,325 B)
  - `phantomskill-linux-arm64.mcpb` (7,796,178 B)
  - `phantomskill-macos-arm64.mcpb` (7,480,505 B)
  - `phantomskill-windows-x64.mcpb` (8,205,548 B)
  - Release now has 21 assets:
    https://github.com/fhria5/phantomskill/releases/tag/v0.2.2
- Official MCP Registry entry is live and active:
  `io.github.fhria5/phantomskill` version 0.2.2, published
  2026-12-13T14:18:32Z via GitHub Actions OIDC (`mcp-publisher login
  github-oidc`, no interactive login, no stored secret).
  Verify: https://registry.modelcontextprotocol.io/v0.1/servers/io.github.fhria5%2Fphantomskill/versions/latest
- Multi-package check before publishing: the registry schema has no
  per-package platform field; existing live entries ship several MCPB
  packages with the platform in the file name, and the registry
  validates every package. PhantomSkill follows that pattern, one
  bundle per platform, each manifest declaring its platform in
  `compatibility` and `long_description`. `packaging/registry/server.json`
  now carries the real `fileSha256` of each uploaded bundle, matching
  the GitHub asset digests exactly.

## Honest limits (unchanged, stated in the bundles)

- A bundle install is not one-click ready: `phantomskill init`,
  `sync`, and `index` must run once in a terminal; first sync takes
  10-25 minutes. `phantom_status` reports `setup.next_steps`.
- Starter quarantine is 23.5%; pure-need routing is about 61%.
- Homebrew and Cargo installs are not available yet.
- No claim of under-10-minute install, under-10% false positives, or
  absolute security is made anywhere in the listing.

## Held: Glama needs the owner's signed-in session

- `glama.json` is already in the repo root naming maintainer `fhria5`.
- As of this report there is no Glama listing yet
  (`https://glama.ai/mcp/servers/fhria5/phantomskill` returns 404).
- Glama has no write API for submissions; the "Add MCP Server" form at
  https://glama.ai/mcp/servers requires a signed-in GitHub session, so
  the owner must submit it personally (about two minutes):
  1. Open https://glama.ai/mcp/servers and sign in with GitHub
     (`fhria5`).
  2. Click "Add MCP Server", choose the GitHub-repository option.
  3. Repository URL: `https://github.com/fhria5/phantomskill`
  4. Display name: `PhantomSkill`
  5. Short description: "Local skill router: security-scans agent
     skills, loads only matches via MCP. First init+sync+index takes
     10-25 minutes."
  6. Submit, then claim the listing (the repo-root `glama.json`
     already names `fhria5` as maintainer).
- Until that form is submitted, do not claim a Glama listing or badge.
