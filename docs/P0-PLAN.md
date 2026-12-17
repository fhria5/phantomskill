# P0 Plan — honest gate, fast sync (2026-12-17)

Baseline found in code (0.2.2): parallel scan pool already exists
(`run_pool`, `scan_workers` config 0=auto half-cores clamp 1..=8, `--concurrency`
flag), scan cache already exists (`Store::cached_scan` keyed by skill_id +
content_hash + scanner_version + gate_version + baseline_hash), repos already
record `last_commit`/`last_sync_at`. OSV: `osv_lookup` (online, default false)
and `osv_snapshot_refresh` (default false) exist as config but refresh is not
implemented and reports only carry `osv_mode` (online|local-snapshot|
local-fallback) with no age/freshness. SkillSpector snapshot format (upstream
docs): `<osv_dir>/PyPI/all.zip` and `<osv_dir>/npm/all.zip`, read via
`SKILLSPECTOR_OSV_DB_PATH`; with that env set SC4 never calls OSV.dev.

Gaps vs P0 spec, and fixes:

1. Honest vulnerability posture
   - Bug: `osv_mode=local-snapshot` is claimed when the osv dir has *any*
     file, even unrelated/stale. Fix: snapshot = `PyPI/all.zip` and/or
     `npm/all.zip` present; age from `osv/snapshot.json` metadata
     (source + fetched_at) else oldest archive mtime.
   - New config `security.osv_max_age_days` (default 30). Fresh snapshot is
     used automatically (already the case via env path) and reported as
     `vuln_check: snapshot (age N days)`; stale snapshot reports
     `vuln_check: stale (age N days)`; no snapshot and no online lookup
     reports `vuln_check: not_run`. Online opt-in reports `vuln_check: online`.
     `vuln_check` is additive in sync/doctor/inspect/scan JSON and printed in
     human output. `osv_mode` values stay for compatibility.
   - `osv_snapshot_refresh=true` (opt-in network, default stays false):
     during sync, before scanning, if snapshot is absent/stale, download
     `https://osv-vulnerabilities.storage.googleapis.com/{PyPI,npm}/all.zip`
     to temp files, verify zip magic + non-trivial size, rename into place,
     write `snapshot.json`. Failure keeps the old snapshot and reports the
     error; it never upgrades the reported posture.
   - `doctor` prints source + age for scanner (path, version, hash, file
     mtime age), model (name, hash, age), vulnerability data (mode, source,
     age, fresh/stale/not_run).
   - Fail-closed: a skill scanned without a fresh snapshot/online lookup is
     never reported as fully verified; `fully_verified` is only true when
     verdict=pass AND vuln_check is snapshot-fresh or online. Gate verdicts
     themselves do not change (SC4 findings still gate; absence of OSV data
     still does not quarantine by itself — existing documented policy).

2. Incremental sync
   - Bug: cached `verdict='error'` rows (timeout/budget/scanner error/panic)
     count as cache hits, so a failed scan is never retried. Fix:
     `cached_scan` only returns pass/quarantine verdicts.
   - Bug: cache-hit status is taken from the old skill row, not the cached
     verdict (a skill returning from `removed_upstream` with a cached pass
     stays quarantined; worse, the reverse could mislabel). Fix: status from
     cached verdict.
   - Report `scanned` / `skipped` (=cached) / `cached` counts in sync JSON
     and human summary. `skipped` is additive; existing fields unchanged.
   - Parallel default: spec asks min(4, cpu); current auto is
     clamp(cpu/2, 1, 8). Changing the auto formula changes behavior for
     existing users on >8-core machines (8→4 workers) — explicitly called
     out in the spec, so implement `min(4, cpu)` for auto, keep explicit
     config/flag values honored, keep timeout/budget behavior.

3. Change detection
   - `last_commit` already recorded; add per-sync change report: snapshot
     previous skill set (id, content_hash, status) before sync, diff after:
     added / removed / modified (hash changed) + status transitions
     (approved↔quarantined, incl. newly quarantined). Persist last report
     per repo in `meta` (`changes:<slug>`) and print in sync output (JSON
     additive field `changes`, human lines).
   - New `phantomskill changes [repo]` command prints the stored report.
   - Newly quarantined skills are already unroutable (status flip in the
     same sync); add a test proving route/load exclude them.

File-by-file impact:
- `crates/phantom-core/src/lib.rs`: `osv_max_age_days` config + validation;
  OSV snapshot state/age/label helpers; auto workers formula; tests.
- `crates/phantom-core/src/osv.rs` (new): snapshot detection, metadata,
  refresh download (reqwest already a core dep).
- `crates/phantom-security/src/lib.rs`: scanner takes precomputed
  `osv_mode`/`vuln_check` instead of guessing from dir contents.
- `crates/phantom-store/src/lib.rs`: `cached_scan` verdict filter; tests.
- `crates/phantom-cli/src/main.rs`: sync refresh + counts + change report,
  `changes` command, doctor source/age lines, vuln_check in outputs.
- `crates/phantom-cli/src/inspect.rs`: vuln_check line (additive).
- `crates/phantom-mcp/src/service.rs`: additive `vuln_check` in status only
  if trivially available; tool contracts unchanged otherwise.
- `README.md` / `INSTALL.md`: config + network list update (OSV refresh
  opt-in), honest vuln_check wording.
- Tests: core (osv state/age, workers), store (error verdict not cached),
  cli integration (second sync 0 scans, one-file change = 1 rescan +
  change report, newly quarantined not routable, OSV unavailable not
  fully verified).

P1: proposal only, in P0-REPORT.md. No version bump, no push, no release.
