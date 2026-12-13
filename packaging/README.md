# Directory packaging (prepared, not submitted)

Templates for MCP directory listings. Nothing here has been submitted
or published; each directory needs the owner's approval per channel.

- `mcpb/<target>/manifest.json` — one MCPB bundle manifest per
  platform (the format keys platform overrides by OS only, and
  PhantomSkill ships both linux-x64 and linux-arm64, so one bundle
  per platform). To pack: copy the release binary to
  `server/phantomskill` (`.exe` on Windows) and `assets/logo-400.png`
  to `icon.png` beside the manifest, then `mcpb pack` with
  `@anthropic-ai/mcpb`. Validate against the schema first; the
  manifest spec has moved between 0.3 and 0.4.
- `registry/server.json` — draft Official MCP Registry entry.
  `fileSha256` placeholders must be replaced with the hash of each
  uploaded `.mcpb` file exactly as uploaded, and how clients choose
  between several MCPB packages must be verified before publishing
  all four.

Honesty constraint: a bundle install is not ready to route until
`phantomskill init`, `sync`, and `index` have run once in a terminal
(first sync 10–25 minutes). The manifests say so in
`long_description`, and `phantom_status` reports `setup.ready` /
`setup.next_steps` in-band. Do not market the bundle as one-click.
