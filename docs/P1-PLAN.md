# P1 Plan — batches A–F (2026-12-17)

Local only, on top of P0 commit 376c319. No push/release/version change.
Fail-closed, MCP additive-only, no auto-approve/override, no new outbound
network by default. Honest numbers: held-out routing 60.7%, starter
quarantine 23.5% (8/35) after baselines.

## File-by-file impact

- A: measurement only + `crates/phantom-cli/src/main.rs`,
  `crates/phantom-cli/src/baseline_sync.rs` (baseline provenance /
  `baseline list --json` if missing); docs/P1-REPORT.md.
- B: `crates/phantom-security/src/lib.rs` (file-class scoping for
  PH-CONCEAL/PH-CRED-EXFIL heuristics; SkillSpector hard rules/categories
  stay unscoped), regression fixtures under
  `crates/phantom-security/tests/` or inline tests. GATE_VERSION bump in
  phantom-core if verdict semantics change (cache invalidation).
- C: `crates/phantom-cli/src/main.rs` (`quarantine list --json`,
  grouped-by-rule report, `--export`), store read APIs in
  `crates/phantom-store/src/lib.rs` if needed. Override path untouched.
- D: `crates/phantom-route/src/lib.rs` (query expansion, top-3 additive,
  no_match rule), `crates/phantom-mcp/src/service.rs` (additive fields),
  benchmark fixture + test in phantom-route.
- E: `crates/phantom-core/src/lib.rs` (config policy, default = current
  behavior), `crates/phantom-mcp/src/service.rs` + CLI route path
  (enforcement point), README/config docs, tests.
- F: docs proposal (cosign/SLSA, owner decision), `update --check` in
  phantom-cli (+ phantom-core freshness helpers), installer warnings in
  install.sh/install.ps1. No signing implementation, no auto-update.

## Order

A verify → B scope → C review UX → D routing → E policy → F provenance.
Commit per batch locally. Measure in separate data dir (scanner/model/
baselines copied, starter pinned as production); state debug/release.
Every item ends done/partial/blocked with evidence; no estimated numbers.
