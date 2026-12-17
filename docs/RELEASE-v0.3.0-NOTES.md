# PhantomSkill v0.3.0

Local skill router for AI agents: security-scans agent skills from
GitHub, quarantines anything that fails the gate, and loads only the
skills that match the task via MCP. Fail-closed throughout: anything
unverified, errored, or stale is never approved.

## What's new since v0.2.2 (P0 + P1 + P2)

### Honest vulnerability posture
- `vuln_check` labels everywhere (sync/scan/inspect/doctor and MCP
  `phantom_status`, additive): `not_run`, `snapshot (age N days)`,
  `stale (age N days)`, or `online`. No snapshot = `not_run`, never
  an implied pass.
- OSV snapshot refresh is opt-in (`osv_snapshot_refresh`, default
  off): downloads the OSV bulk PyPI+npm archives (~263 MB measured,
  83 s), verifies both zips, swaps atomically, audit-logs. Failure
  keeps the old snapshot and reports `osv_refresh_error`.
- `fully_verified` only when the scan passed AND vulnerability data
  was fresh/online. `doctor` prints source and age for scanner,
  model, and vulnerability data.

### Fast incremental sync
- Content-hash cache keyed by (skill content, scanner version, gate
  version); parallel scanning, default `min(4, cpu)` workers,
  configurable via `scan_workers`.
- Measured on the 35-skill starter set: no-change re-sync
  **0.34 s, 0 scans**; one changed SKILL.md **7.5 s, exactly 1 scan**.
- Change reports per sync (added/removed/modified, approved↔
  quarantined transitions) and a new `phantomskill changes` command.
  Newly quarantined skills are immediately not routable.
- Scanner timeouts/errors now record verdict `error` (still
  quarantined) and retry next sync instead of being cached forever.
  Opt-in `security.scan_error_skip_after` for chronically failing
  skills (default 0 = never skip; skipped skills stay quarantined
  and are named in the report).

### Gate calibration
- Scope-aware PH heuristics: concealment / credential-exfiltration
  patterns apply to SKILL.md and code files only, not tests/,
  fixtures/, prose docs, or XSD/schema assets. Hard rules stay
  unscoped. Gate version `gate-1.2.0`.
- Baselines cannot suppress hard rules, including via YAML escapes
  or `!!binary` scalars (rejected fail-closed).
- Batch review: `quarantine list --json`, `quarantine report`
  grouped by rule with evidence file/line, `--export` to file.
  No auto-override; overrides stay human-only, reason-required,
  audit-logged.
- Opt-in local `phantomskill report` (default off, local only):
  approved/quarantined counts, top reject rules, baseline usage,
  scan error rate. Reporting never changes a verdict.

### Routing relevance
- Light query expansion (synonym map + trigger tags) on top of the
  Indonesian→English bridge; `top_candidates` always returns the
  top 3 with scores and reasons (additive field).
- Weak embedding-only picks below the confidence threshold with no
  keyword/trigger hit now return `status=no_match` instead of a
  weak suggestion.
- Optional policy `security.require_fully_verified` (default off =
  current behavior): when on, only fully verified skills route/load.

### Updates and installer honesty
- `phantomskill update` reports local freshness with no network;
  `update --check` explicitly fetches the release manifest once.
  No auto-update, ever. Release status stays `unknown` unless proven.
- Installers verify SHA-256 and now state plainly that no
  cosign/SLSA signature is published yet; signing identity is still
  an open owner decision (proposal in `docs/PROVENANCE-PROPOSAL.md`).

## Behavior / default changes
- Auto scan workers: `clamp(cpu/2,1,8)` → `min(4, cpu)`.
- New config: `security.osv_max_age_days=30`,
  `security.scan_error_skip_after=0`,
  `security.require_fully_verified=false`,
  `logging.local_analytics=false`. All conservative defaults.
- OSV snapshot recognition is stricter (real archives required).
- MCP contracts unchanged; additive fields only.
- No new outbound network by default.

## Honest numbers and limits
- Held-out routing top-1 **60.7%** (Indonesian 57.1%), unchanged.
- Starter quarantine **8/35 (23.5%)** after baselines, unchanged.
- First download 71–96 MB per platform; first sync 10–25 minutes.
  No "install in under 10 minutes" claim.
- Static scanning only, no LLM scan; no live CVE data unless you
  opt in. See `docs/DECISIONS.md` for the threat model and blind
  spots.
- Homebrew tap and crates.io are **not** available yet.
- Targets: linux-x64, linux-arm64, macos-arm64, windows-x64.
  Intel Macs are not supported (ONNX Runtime dropped them).
- 141 tests pass; clean-machine validation runs in CI per target.
