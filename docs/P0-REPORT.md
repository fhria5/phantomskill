# P0 Report — honest gate, fast sync (2026-12-17)

Local only: no push, no release, no version change (still 0.2.2).
Plan: `docs/P0-PLAN.md`. Honest numbers unchanged: routing held-out
60.7%, starter quarantine 23.5% after baselines, first download
71–96 MB, first sync 10–25 minutes on a typical machine.

## Implemented

### 1. Honest vulnerability posture
- Snapshot detection now requires real SkillSpector archives
  (`osv/PyPI/all.zip` and/or `osv/npm/all.zip`); any other file in the
  osv folder no longer counts as a snapshot (previously any file made
  reports claim `local-snapshot`).
- New `vuln_check` label everywhere reports are produced (sync, scan,
  inspect, doctor, MCP `phantom_status`, all additive):
  `not_run` (no snapshot, no online lookup — static fallback is not a
  CVE check), `snapshot (age N days)`, `stale (age N days)`, `online`.
  Age from `osv/snapshot.json` metadata, else oldest archive mtime
  with source stated as local files without metadata.
- New config `security.osv_max_age_days` (default 30, validated
  1..=365). A fresh snapshot is used automatically; a stale one is
  reported stale, never as a pass.
- `security.osv_snapshot_refresh = true` (opt-in, default false — no
  new outbound network by default): during sync, if the snapshot is
  missing/stale, download OSV bulk `PyPI/all.zip` + `npm/all.zip` from
  `osv-vulnerabilities.storage.googleapis.com`, verify zip magic/size,
  rename into place, write `snapshot.json`, audit-log the refresh.
  Refresh failure keeps the old snapshot and is reported as
  `osv_refresh_error`; posture is never upgraded on failure.
- `fully_verified` (scan/inspect JSON): true only for verdict=pass
  AND fresh snapshot or online lookup. Unavailable OSV can no longer
  mark a skill fully verified. Gate verdicts are unchanged: absence
  of OSV data still does not quarantine by itself (existing policy),
  SC4 findings still gate.
- `doctor` prints source + age for scanner (path, version, file age),
  model (name, dir, age), and vulnerability data (vuln_check, osv_mode,
  source, ecosystems, age). JSON gains the same fields additively.

### 2. Incremental sync
- Cache key unchanged (content hash + scanner version + gate version
  + baseline hash), but verdict `error` (timeout/budget/scanner
  failure/panic) is no longer a cache hit — those skills are rescanned
  next sync instead of being quarantined forever by a transient
  failure. Cache-hit status now comes from the cached verdict, not
  the old skill row.
- Sync reports `scanned` / `skipped` / `cached` counts (JSON +
  human). `skipped` is additive.
- Parallel scanning: auto workers changed from clamp(cpu/2, 1, 8) to
  **min(4, cpu)** as specified. Explicit `security.scan_workers` and
  `--concurrency` values are still honored; timeout/budget behavior
  unchanged.
- Pinned repos whose pin equals the last synced commit and whose
  checkout exists no longer re-download the same tarball every sync.

### 3. Change detection
- `last_commit` per repo was already recorded; sync now diffs the
  skill manifest before/after and emits a change report: added /
  removed / modified (content hash changed) with new status, plus
  approved↔quarantined transitions. Persisted per repo
  (`meta changes:<slug>`), included additively in sync JSON, printed
  in human sync output, replayable via new `phantomskill changes
  [repo]` (`--json` supported).
- Newly quarantined skills flip status in the same sync and are not
  routable/loadable (covered by integration test).

## Measured (debug binary, this sandbox, 4 vCPU shared)

Separate data dir, scanner/model/baselines copied from the Muse
install, starter repos pinned as in production:

- Sync 1 (35 skills, real SkillSpector, 4 workers): **7m18s** wall,
  35 scanned, 0 skipped, **27 approved / 8 quarantined** (matches the
  installed corpus), `vuln_check: not_run`.
- Sync 2 (no changes): **0.32s**, **0 scanned, 35 skipped**
  (acceptance: <60s and 0 scans — met). Note: before the
  pinned-checkout fix, sync 2 failed twice on tarball download
  (`error decoding response body`, ~32s each) — that fetch is now
  skipped for unchanged pins.
- One-file change (local copy of obra-superpowers, 15 skills; appended
  a benign line to `dispatching-parallel-agents/SKILL.md`): **5.1s,
  exactly 1 scanned, 14 skipped**, change report named
  `p0-local-repo/dispatching-parallel-agents (approved)`, no
  transitions. File restored afterwards. (That local copy has no
  baselines keyed to its slug, hence 8/7 there — not the starter
  figure.)
- Tests: `cargo test --workspace` **119 passed, 0 failed** (includes
  new core OSV state/age tests, store error-verdict cache test, and
  CLI integration test for incremental sync + change report +
  not-fully-verified). Clippy clean.

## Behavior / config default changes (explicit call-outs)

- Auto scan workers: clamp(cpu/2,1,8) → min(4,cpu). Machines with
  >8 cores scan with 4 workers by default instead of 8; explicit
  config/flag unaffected.
- New config key `security.osv_max_age_days = 30` (additive; old
  config files load unchanged).
- `osv_mode=local-snapshot` is no longer claimed for a non-empty osv
  folder without real archives; such installs now honestly report
  `local-fallback` / `vuln_check: not_run`.
- Error verdicts are rescanned on the next sync (previously cached).
- MCP contracts unchanged; only additive `vuln_check` in
  `phantom_status`. Overrides unchanged (human-only, reason, audit).

## P1 proposal (not implemented)

4. Scope-aware heuristics: in `phantom-security`, scope
   PH-CONCEAL/PH-CRED-EXFIL style rules by file class (SKILL.md +
   executable/code only; skip tests/, fixtures/, prose docs, XSD/schema
   assets), keep hard rules unscoped. Add regression fixtures
   (docx-style XSD skill, debugging pressure-scenario markdown) in
   `crates/phantom-security/tests/`; findings keep rule + file/line
   citation. Risk: scoping must never suppress hard rules or baselined
   categories; measure starter quarantine before/after, expect some of
   the 23.5% to move, report honestly either way.
5. Batch review UX: `quarantine list --json` (additive flag in
   phantom-cli), report grouped by rule with evidence locations from
   existing scan_reports/findings, export to file. No auto-override;
   override path untouched.
6. Routing relevance: trigger-tag + synonym query expansion in
   `phantom-route`, always top-3 with scores/reasons (additive MCP
   fields), `no_match` when best <0.55 with no keyword/trigger hit
   (threshold already in config as confidence_threshold). Add 20-task
   benchmark fixture with precision@1/top-3; gate on not regressing
   the current held-out set (60.7% is the number to beat, honestly).
7. Provenance/updates: cosign/sigstore signing in release workflow +
   SLSA provenance, installer verifies when present and warns when
   absent (install.sh/install.ps1 + init_download), `phantomskill
   update --check` for binary/scanner/corpus freshness, no
   auto-update. Needs release-process decisions from the owner
   (signing identity) before implementation.

## Remaining / not done

- OSV snapshot refresh download path is implemented and unit-covered
  for state/age, but not exercised end-to-end against the real OSV
  bulk service in this pass (would download tens of MB and change the
  measured corpus posture); first real refresh should be watched.
- `scanner_version` in the measured data dir read `unknown` because
  install metadata was not copied; cache keys were consistent within
  the run, so counts stand, but a production install records the real
  version.
- P1 items above are proposals only.
