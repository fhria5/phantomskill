# PhantomSkill — notes for AI agents

If your user asked you to install PhantomSkill, follow
[INSTALL.md](INSTALL.md) exactly: show the steps, wait for approval,
verify SHA-256 checksums against the release manifest before running
anything, stop on mismatch, and never ask for credentials.

If you are working on this codebase: it is a Rust workspace
(package `phantomskill-*`, direktori `crates/phantom-*`), one binary `phantomskill`, MCP over STDIO.
The security gate is fail-closed and must stay that way: SkillSpector
`--no-llm` plus PhantomSkill's own rules, quarantined skills are never
routed or loaded, baselines never suppress hard rules, overrides are
human-only and audit-logged. Product spec: `docs/PHANTOMSKILL-SPEC-v1.0.md`;
technical blueprint: `docs/BLUEPRINT-TEKNIS.md`; validation reports:
`docs/FASE*-REPORT.md`. Claims in README/docs must stay within what the
Phase 3 report measured. Run `cargo test --workspace` before proposing
changes.
