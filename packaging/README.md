# Directory packaging (Registry submitted 2026-12-13; Glama pending owner form)

Templates for MCP directory listings. The Official MCP Registry entry
is live (`io.github.fhria5/phantomskill` 0.2.2, four MCPB packages on
the v0.2.2 release); see `docs/REGISTRY-GLAMA-REPORT.md`. Glama still
needs the owner's signed-in submission form. Any further directory
needs the owner's approval per channel.

- `mcpb/<target>/manifest.json` — one MCPB bundle manifest per
  platform (the format keys platform overrides by OS only, and
  PhantomSkill ships both linux-x64 and linux-arm64, so one bundle
  per platform). To pack: copy the release binary to
  `server/phantomskill` (`.exe` on Windows) and `assets/logo-400.png`
  to `icon.png` beside the manifest, then `mcpb pack` with
  `@anthropic-ai/mcpb`. Validate against the schema first; the
  manifest spec has moved between 0.3 and 0.4.
- `registry/server.json` — Official MCP Registry entry as published.
  `fileSha256` values are the hashes of the uploaded `.mcpb` files
  exactly as uploaded (matching the GitHub asset digests). Bundles are
  rebuilt and re-uploaded by `.github/workflows/publish-mcpb-registry.yml`,
  which stamps fresh hashes before publishing; update this file from
  the release digests after each run.

Honesty constraint: a bundle install is not ready to route until
`phantomskill init`, `sync`, and `index` have run once in a terminal
(first sync 10–25 minutes). The manifests say so in
`long_description`, and `phantom_status` reports `setup.ready` /
`setup.next_steps` in-band. Do not market the bundle as one-click.
