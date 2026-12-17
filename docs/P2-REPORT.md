# P2 Report — batches A–F (2026-12-17)

Local only: no push, no release, no version change (still 0.2.2).
Plan: `docs/P2-PLAN.md`, on top of P1 (`0f071b6`, report `33ae7b4`).
Honest numbers unchanged: held-out routing 60.7%, starter
quarantine 8/35 (23.5%) after baselines (re-measured below:
27 approved / 8 quarantined).

Measurement setup: debug binary, this sandbox (4 vCPU, ~8 GB RAM,
Linux x86_64), separate data dirs; production install read-only.
Starter corpus copied from the P1 measurement dir (pinned
anthropics/obra checkouts, baselines, scanner/model symlinked
read-only from the install). First sync of the full starter corpus
was not re-run in P2 (P1 measured 7m12s–7m51s wall, same corpus and
gate semantics for verdicts); P2 measured no-change and one-file
syncs below. One measurement attempt failed with `/tmp` ENOSPC
(512 MB tmpfs filled by the OSV scratch archives); scratch archives
were deleted after recording their sizes and the measurement rerun.

## Batch A — OSV refresh end-to-end: done

Commit `7e9ec27`.

- Real download path exercised in a scratch data dir with
  `osv_snapshot_refresh = true`: sync refreshed both bulk archives
  from `https://osv-vulnerabilities.storage.googleapis.com` —
  PyPI 38,736,303 bytes + npm 224,586,020 bytes =
  **263,322,323 bytes total, 83 s wall** for the refreshing sync.
  `snapshot.json` written with source, fetch time, ecosystems,
  per-archive and total bytes; audit-logged; sync JSON reports
  additive `osv_refresh` and `osv_refresh_error: null`;
  `vuln_check: snapshot (age 0 days)`, doctor agrees. (The demo
  skill in that scratch dir was quarantined because no scanner was
  registered there — fail-closed, unrelated to OSV.)
- Hardening: a snapshot is only recognized when **both** archives
  are complete zips (local header + EOCD, ≥1024 bytes); truncated
  archives, a single ecosystem, corrupt `snapshot.json`, and
  far-future metadata all report `not_run`, never a pass. Refresh
  stages and validates both archives before replacing either,
  cleans temp files on failure, writes `snapshot.json` atomically.
- Mocked HTTP integration tests: success writes snapshot + age
  transition; HTTP 500 on the second ecosystem keeps the old
  snapshot and posture unchanged with no temp files; truncated
  archive rejected; bad metadata never upgrades posture.
- Docs: first-run cost (~quarter gigabyte per refresh, measured
  bytes above) and offline behavior in README. Refresh stays
  opt-in, default off; failure reports `osv_refresh_error` and
  keeps the previous posture.

## Batch B — Timeout and error policy: done

Commit `b668cde`.

- `security.scan_timeout_secs` already existed; kept default
  **300 s** (justification in `docs/DECISIONS.md`: pinned starter
  completes inside it except one skill; lowering unmeasured would
  quarantine slow legitimate skills), validated 1..=3600.
  Global `scan_budget_secs` unchanged, validated 0..=86400.
- Bug found and fixed: scanner timeouts/errors were recorded as
  verdict `quarantine`, so they became cache hits and were never
  retried. They are now verdict `error` (skill status stays
  quarantined, fail-closed), never cache hits, retried next sync.
- New opt-in `security.scan_error_skip_after = N` (default 0 =
  never skip, current retry behavior): after N consecutive errors
  for the same content hash, sync skips rescanning, reports
  `chronic_error_skips` + skill ids, and the skill stays
  quarantined with a visible reason. Content change or setting 0
  retries again. Never cached as pass, never dropped.
- Measured: integration fixture with 1 s timeout — two syncs time
  out (1 s each), third sync skips in <900 ms total, skill still
  quarantined and named. Real-corpus cost without the opt-in:
  the one chronically slow starter skill costs up to the 300 s
  cap per sync (P1 measurement).

## Batch C — `update --check` robustness: done

Commit `a5a102e`.

- Additive `release_status`: `unknown` unless every component is
  proven `up_to_date`/`newer_than_release`, or
  `update_available`. Failed/offline/malformed checks keep
  `unknown`, exit 2, stable `update-check/1` JSON.
- Tests added: malformed manifest, empty manifest (missing
  components → `unknown`, never up-to-date), non-allowlist mirror
  rejected before network, loopback HTTP mirror accepted, no
  package downloaded. Existing unit tests cover non-numeric
  version without SHA match (`unknown`) and same-version SHA
  mismatch (`update_available`). No auto-update, ever.

## Batch D — Installer parity: done

Commit `180c50a`.

- `install.sh` SHA comparison now case-insensitive like
  `install.ps1`. Both verify SHA-256 before extracting, stop on
  mismatch, print the identical signature-absent warning, honor
  `PHANTOMSKILL_NO_INIT=1`, never edit PATH/registry.
- `scripts/test-installer.py` now asserts checksum-match line,
  signature warning, and init-skip parity; run locally on Linux:
  **OK**. PowerShell was **not** executed here; the existing CI
  installer job runs it on Windows (documented in INSTALL.md).
- Signing stays blocked pending owner identity; warning-only path
  shipped with a clear "no signature published" message.

## Batch E — Gate calibration and observability: done

Commit `aca1b0d`.

- New `phantomskill report`, gated by existing opt-in
  `logging.local_analytics` (default off; refuses with instructions
  when off). Local only, `transmitted: false`, writes no state,
  never changes a verdict.
- Reports approved/quarantined/pending, top reject rules (from
  quarantine grouped report), baseline usage
  (approved/quarantined with baseline), scan error counts and
  rate, latest-scan-error skills, `vuln_check`.
  `verdicts_changed_by_baseline: "not_measured"` — that number
  needs a comparison sync without baselines (P1-A measured 10/15);
  the report does not invent it from one DB.
- Smoke-verified off (exit 1, opt-in message) and on (JSON
  `gate-report/1`) in the scratch data dir.

## Batch F — Documentation and decision records: done

Commit `13d809c`.

- `docs/DECISIONS.md`: routable vs fully_verified default, override
  exemption (owner decision open), baseline combo-leg suppression
  (owner decision open), static-only threat model and blind spots,
  no LLM scan, no live CVE data unless opted in, timeout default
  rationale, no-default-network inventory. README honest-limits
  section links it and states no LLM scan plainly.

## Sync measurements (debug binary, this sandbox)

- No-change sync, full starter corpus copy: **0.34 s wall**,
  0 scanned, 35 cached, 27 approved / 8 quarantined,
  `vuln_check: not_run`. (The chronically slow skill's cached
  record predates batch B; a fresh error record would be retried
  at up to the 300 s cap unless `scan_error_skip_after` is set.)
- One-file change (benign line appended to
  `obra-superpowers/dispatching-parallel-agents/SKILL.md`, restored
  after): **7.5 s wall**, exactly 1 scanned, 14 cached, change
  report names the skill, approved → approved.
- First sync: not re-run in P2; P1 measured 7m12s–7m51s on the
  same corpus/machine. Not estimated here.

## Tests

- `cargo test --workspace --locked`: **141 passed, 0 failed**
  (P1: 135; +4 OSV mock/metadata, +1 chronic-error integration,
  +1 update robustness).
- `cargo clippy --workspace --all-targets --locked -- -D warnings`:
  clean. `cargo fmt --all -- --check`: clean.
- `python3 scripts/test-installer.py`: OK (Linux).

## Behavior / default changes

- OSV snapshot recognition stricter: both complete archives
  required; corrupt metadata → `not_run` (was: mtime fallback).
- Scanner error/timeout records verdict `error` (was
  `quarantine`): retried next sync instead of cache-hit.
- New config `security.scan_error_skip_after` default 0 (never
  skip). Timeout/budget values now range-validated.
- Additive JSON fields only: sync `osv_refresh`,
  `chronic_error_skips`, `chronic_error_skill_ids`,
  `scan_timeout_secs`; update `release_status`. MCP contracts
  unchanged. No new default network.

## Owner decisions still open

- Signing identity/option (provenance proposal, batch D/F).
- Whether human overrides stay exempt from
  `require_fully_verified`.
- Baseline combo-leg suppression: keep, narrow, or ban.
- Timeout default / chronic-skip threshold if 300 s / opt-in is
  not wanted.
- Push/release of P0+P1+P2 (all local commits only).
