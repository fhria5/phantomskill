# Contributing

Thanks for looking. PhantomSkill is a Rust workspace (packages
`phantomskill-*` in `crates/phantom-*`) producing one binary,
`phantomskill`, serving MCP over STDIO.

## Ground rules that are not up for a drive-by change

- The security gate is fail-closed and stays that way: SkillSpector
  `--no-llm` plus PhantomSkill's own rules; quarantined skills are
  never routed or loaded; baselines never suppress hard rules;
  overrides are human-only, reason-required, and audit-logged.
  Loosening any of this needs a discussed issue first, with measured
  false-positive/false-negative numbers, not just an opinion.
- Claims in the README and docs stay within what the validation
  reports in `docs/` actually measured. If your change improves a
  number, measure it the same way and update the report.
- No telemetry, no account, no phone-home. Network use stays limited
  to the repositories the user syncs and the one-time setup downloads.

## Working on the code

```bash
cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
```

All three must pass; CI runs them plus `cargo audit` and
`cargo deny`. User-facing text is English; the Indonesian-to-English
bridge dictionary in routing is a feature, not leftover text — do not
"translate" it away.

Bug reports are most useful with: platform, `phantomskill --version`,
the exact command, and for quarantine questions the output of
`phantomskill inspect <skill_id>`. Security issues go through
[SECURITY.md](SECURITY.md), not public issues.
