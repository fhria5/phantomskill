# P2 Plan — batches A–F (2026-12-17)

Local only, on top of P1 report commit `33ae7b4` (code through
`0f071b6`). No push, release, or version change. Fail-closed,
additive MCP fields only, no new default network, no auto-update /
auto-approve / auto-override.

## A. OSV refresh end-to-end
- Files: `crates/phantom-core/src/osv.rs`, sync reporting in
  `crates/phantom-cli/src/main.rs`, README/INSTALL.
- Harden refresh: validate both archives (zip local header + EOCD,
  plausible size), stage both before replacing either, clean temp
  files on failure, atomically write `snapshot.json` with source,
  fetch time, ecosystems, byte counts; audit refresh with bytes.
- Bad/truncated archives or bad metadata must not upgrade posture;
  old snapshot stays; sync JSON keeps `osv_refresh_error`.
- Mocked HTTP integration tests (success, HTTP failure, truncated,
  bad metadata/state transitions) plus unit proof failure leaves
  `vuln_check` unchanged.
- Try the real bulk download from a scratch data dir. If sandbox
  egress blocks the binary, report partial/blocked with evidence;
  do not use the owner's VPS without permission.

## B. Timeout and error policy
- Files: core config validation, CLI sync, store error history,
  README.
- `security.scan_timeout_secs` already exists (default 300). Keep
  default unless measurements justify a change; validate range.
- Add consecutive-error policy: errors remain quarantined, are
  retried next sync by default, and after N consecutive errors for
  the same content hash the skill is visibly reported as
  chronically failing and skipped only under an explicit config
  choice. Never cache error as pass or drop the skill.
- Measure one slow skill under the policy in a scratch corpus.

## C. `update --check` robustness
- Files: `crates/phantom-cli/src/update_check.rs`, core download /
  manifest parsing tests, README.
- Cover offline, malformed manifest, mirror URL, non-numeric
  version without SHA match, SHA mismatch, missing component.
- Stable `update-check/1` JSON, meaningful exit codes, no package
  download, release status `unknown` when undetermined.

## D. Installer parity
- Files: `install.sh`, `install.ps1`, `scripts/test-installer.py`,
  CI, INSTALL.
- Match verification order, checksum failure behavior, signature
  warning, no-init behavior, next steps. PowerShell is exercised
  by the existing Windows CI installer job, not claimed locally.
- Signing stays blocked pending owner identity; warning-only.

## E. Gate calibration and observability
- Files: store aggregate queries, CLI report command, config,
  README.
- Local opt-in report only: approved/quarantined counts, top
  reject rules, baseline usage / verdicts changed where measurable,
  scan error rate. No transmission; reporting never changes a
  verdict. If state is written, default off.

## F. Documentation and decision records
- Files: `docs/DECISIONS.md`, README, SECURITY/INSTALL as needed.
- Record policy default, override exemption, baseline combo-leg
  suppression, static-only threat model and blind spots, no LLM
  scan, no live CVE data unless opted in, signing decision pending.

## Measurement
- Separate data dirs; production install read-only. Report build
  type, machine, first/no-change/one-file sync wall times where a
  batch changes sync behavior; otherwise reuse P1 measurements and
  say so. `cargo test --workspace` + clippy + fmt each batch end.
