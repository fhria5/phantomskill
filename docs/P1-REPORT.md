# P1 Report — batches A–F (2026-12-17)

Local only: no push, no release, no version change (still 0.2.2).
Plan: `docs/P1-PLAN.md`, on top of P0 commit 376c319.
Honest numbers unchanged: held-out routing 60.7% (re-measured in batch D,
unchanged; see below), starter quarantine 23.5% (8/35) after
baselines, before and after batch B (measured below).

Measurement setup (all batches): debug binary, this sandbox, separate
data dirs `/tmp/p1-with` and `/tmp/p1-without`; config, pinned repo
checkouts (anthropics c82f95bc…, obra 22f0b463…, same slugs as
production so baselines apply) and baselines copied from the Muse
install; scanner/model symlinked read-only from the install because
/tmp is a 512 MB tmpfs and copies of both dirs filled it (first setup
attempt failed with ENOSPC, redone with symlinks). The installed
`~/.local/share/phantomskill` was only read. `scanner_version` reads
`unknown` in the measured dirs because install metadata was not copied
(same caveat as P0); cache keys were consistent within each run.
`vuln_check: not_run` throughout (no OSV snapshot copied).

## Batch A — Verify P0 on real repos: done

Commit `4f84aa8` (code: baseline escape rejection + tests; the rest is
measurement, no code change needed).

### Change detection against the real pinned starter repo
- Full sync with baselines first: **7m51s wall** (471s), 35 scanned,
  0 skipped, **27 approved / 8 quarantined** — reproduces production
  and the P0 figure exactly. 1 scanner timeout (claude-api, 300s cap).
- Method: appended one benign line to
  `obra-superpowers/dispatching-parallel-agents/SKILL.md` inside the
  pinned checkout in `/tmp/p1-with` (same slug/commit as production;
  the checkout is a tarball extract, so there is no git commit object —
  sync detects the content-hash change, which is the mechanism under
  test). The skill has no baseline; the other 14 obra skills, including
  baselined ones, were cache hits.
- Re-sync obra-superpowers: **5s wall, exactly 1 scanned, 14 skipped**
  (14 cached), change report `modified:
  obra-superpowers/dispatching-parallel-agents (approved)`,
  previous_status approved, no transitions. `phantomskill changes
  obra-superpowers` replays the same report. File restored byte-exact
  afterwards.

### Baseline audit
- Applied baselines: **15** (9 anthropics-skills, 6 obra-superpowers),
  all origin `curated`, package 0.2.2, reviewed 2026-12-12, pinned to
  the production commits. `baseline list --json` (global `--json`)
  verified working: 15 entries with skill_id, origin, commit,
  content_hash, baseline_hash, package_version, reviewed_at, reviewer,
  reason, installed_at. Every `meta.json` carries the same provenance
  fields. No code fix needed here.
- Verdict effect measured, not estimated: full sync of the same pinned
  corpus in `/tmp/p1-without` (identical except empty baselines dir):
  **7m24s wall** (444s), 35 scanned, **17 approved / 18 quarantined**,
  1 timeout. Against the with-baseline run, **10 of 15 baselined
  skills changed verdict** (quarantined → approved): algorithmic-art,
  discernment-nudge, frontend-design, theme-factory, webapp-testing,
  diagnosing-superpowers, executing-plans, subagent-driven-development,
  using-superpowers, writing-skills. 5 baselined skills kept their
  verdict: canvas-design, pdf, slack-gif-creator,
  web-artifacts-builder (approved either way) and brainstorming
  (quarantined either way — CAUTION with baseline already applied).
  No non-baselined skill changed verdict.
- No baseline can suppress a hard rule/category: audited all 15
  installed `baseline.yaml` files — zero contain a hard rule
  (P1–P4, E2, E3, E4, SC2, SC6), a PH rule, or the hard category
  Prompt Injection. Existing test plus new
  `baseline_cannot_suppress_any_hard_rule_or_category` cover every hard
  rule in plain/quoted/lowercase form, both PH rules, and hard
  categories case-insensitively.
- Gap found and fixed (`4f84aa8`): `validate_baseline` is a text scan,
  so YAML double-quoted escapes (`id: "P\u0031"`, `"P\x31"`) or
  `!!binary` scalars would hide a hard rule from the check while the
  scanner's YAML parser decodes them. Baselines containing `\u`/`\x`
  escapes or `!!binary` are now rejected fail-closed; curated
  baselines use neither (verified by grep).
- Honest residual: curated baselines do suppress single non-hard
  combo legs (E1 in diagnosing-superpowers, AS1 in using-superpowers
  and writing-skills). Those rules are not hard on their own and the
  baselines are content-hash-pinned and reviewed for that exact
  content, so this was left as designed; a blanket ban would break
  the curated set. It is recorded here rather than silently changed.

## Batch B — Scope-aware PH heuristics: done

- `phantom_rules_scan` now only scans SKILL.md (any depth) plus
  executable/code files (code extensions, Dockerfile/Makefile/etc.,
  shebang or executable-bit extensionless files). Skipped: tests/,
  test/, fixtures/, fixture/, __tests__/, testdata/, spec/, specs/,
  prose docs (md/txt/etc. other than SKILL.md), and schema/config
  assets (xsd/xml/json/yaml/toml/…). SkillSpector scanning and all
  hard rules/categories/combos in `evaluate_gate` are unscoped and
  unchanged. Findings keep rule + file/line citation.
- `GATE_VERSION` bumped `gate-1.1.1` → `gate-1.2.0` (verdict semantics
  changed), so old cached verdicts are not reused — the after-sync
  below rescanned all 35.
- Regression tests (inline, `crates/phantom-security/src/lib.rs`):
  docx-style skill with XSD/XML/prose mentioning credentials,
  transmission and concealment → no PH findings; debugging
  pressure-scenario markdown + tests/ + fixtures/ mentioning
  token/read/https → no PH findings; positive controls with the same
  content in SKILL.md, in `scripts/run.py`, and in a shebang script →
  PH-CONCEAL and PH-CRED-EXFIL still flagged with file/line; PH-clean
  but SkillSpector hard rule E2 → still quarantined (no auto-approval
  side effect).
- Measured starter quarantine before/after, same corpus, same method:
  before (gate-1.1.1, batch A run) **8/35 quarantined (23.5%)**,
  27 approved, 7m51s wall; after (gate-1.2.0) **8/35 quarantined
  (23.5%)**, 27 approved, **7m12s wall** (432s), 35 scanned,
  0 skipped, 1 timeout, same 8 quarantined skills, no transitions.
  The number did not move, honestly: the only PH findings in the
  corpus were on claude-api (5 before: 4× PH-CONCEAL in shared/*.md
  prose + 1× PH-CRED-EXFIL; 1 after: PH-CRED-EXFIL citing
  `shared/evals/report/build-report-lite.mjs:28`, a code file, plus
  the scanner still times out on that skill). docx/pptx/xlsx/
  skill-creator (E2), mcp-builder and systematic-debugging (PE3 +
  transmission combo) and brainstorming (CAUTION) are quarantined by
  SkillSpector/gate, not by PH heuristics, so scoping correctly does
  not release them.

## Tests

- `cargo test --workspace`: **124 passed, 0 failed** (P0: 119; +1
  batch A baseline test, +4 batch B scope tests).
- `cargo clippy --workspace --all-targets`: clean.
- `cargo fmt --all -- --check`: clean after formatting the touched
  security crate file.

## Batch C — Batch review UX: done

Commit `43dd0cc`.

- `quarantine list` (text and `--json`): old skill fields kept
  (additive) plus verdict, reasons, rules, finding counts, and compact
  findings (rule/category/severity/hard/source/file/line/location/
  message) from the stored `scan_reports` findings, classified with
  the same `classify_findings` as the gate/inspect. A scan for an old
  content hash is marked `scan_stale` and its findings are not
  presented as current evidence.
- `quarantine report`: grouped by rule (count, hard/non-hard,
  categories, affected skills, evidence locations; missing locations
  stay "not reported", never invented), schema
  `quarantine-report/1`. `--export <path>` on both `list` and
  `report` writes the JSON to a file (parent dirs created); that file
  is the only write these commands make.
- No auto-override: override path unchanged (human-only, `--reason`
  required, audit-logged); integration test proves list/report/export
  leave overrides untouched and override without reason still fails.
- Real-data smoke on a copy of the batch A/B DB (`/tmp/p1-with`):
  8 quarantined, grouped e.g. AST4 ×14 (4 skills, evidence
  `scripts/accept_changes.py:68`), INCOMPLETE-ANALYSIS ×6 hard,
  E2 ×5 hard (evidence `scripts/office/soffice.py:33`).

## Batch D — Routing relevance: done

Commit `caac3c7`.

- Light query expansion: general English synonym map (deck→slides,
  excel→spreadsheet, debug→debugging, …) on top of the ID→EN bridge;
  expanded tokens feed trigger-phrase/tag/keyword layers
  (trigger-tag expansion). Two guardrails found by tests/measurement:
  skill *name* matching uses base tokens only (saying "excel" is not
  naming the "spreadsheet" skill), and negative triggers match on
  base tokens only (synonyms must not create a negative hit the user
  never said; ID bridge still applies). A `workflow→process` synonym
  was removed after it turned a held-out no_match task into a wrong
  `selected`.
- `top_candidates`: additive RouteOutcome/route_json field, always
  the top 3 with scores, reasons, layers, confidence — including on
  `no_match`. `skills`/`status` meanings unchanged except the rule
  below. CLI text shows closest candidates on no_match, labelled not
  selected.
- Behavior change (documented in README): best score below
  `confidence_threshold` (0.55 default) with no keyword/trigger hit
  on the top candidate (embedding-only similarity) is now `no_match`
  instead of a weak suggestion. Weak candidates (0.35–0.55) with a
  keyword/trigger hit remain `suggestions` as before.
- Benchmark fixture: `crates/phantom-route/tests/fixtures/
  benchmark20.json` (20 tasks, known-relevant skills, synthetic
  16-candidate set, no embeddings): **precision@1 20/20 = 100%,
  top-3 20/20 = 100%**. Synthetic fixture only — not a corpus claim.
- Held-out re-measured, same harness/method as
  `docs/ROUTING-KEBUTUHAN-MURNI-REPORT.md` (`fase3/route_eval.py`
  logic, MCP STDIO, debug binary) on a fresh copy of the fase3 data
  dir (DB+config+model; original untouched), before and after:
  before **17/28 = 60.7% top-1, 20/28 = 71.4% top-3**, no_match
  correct 5/8 (reproduces the published figure exactly); after
  **17/28 = 60.7% top-1, 20/28 = 71.4% top-3**, no_match correct
  **6/8**. No held-out regression; the one status change on a usable
  task was a wrong weak suggestion becoming `no_match` (target was
  not in the returned skills either way).

## Batch E — Policy routable vs fully_verified: done

Commit `37d14c9`.

- Definition from stored data: a skill is `fully_verified` when the
  latest scan for its current content hash has verdict `pass` and
  `osv_mode` at scan time was `online`, or `local-snapshot` with the
  snapshot still fresh now. Snapshot age at scan time is not stored
  in `scan_reports`, so freshness is evaluated at routing time (same
  as inspect); `local-fallback` (`vuln_check=not_run`), missing, and
  stale-hash scans are never fully_verified.
- Config `security.require_fully_verified`, **default false** =
  current behavior preserved (pass verdict routable, including
  `vuln_check=not_run`). Documented in README; exposed in
  `phantom_status` and `doctor` (with a warning when the policy is on
  but current vuln data is not fresh).
- Enforcement in one place (`PhantomService::routable`) used by
  `approved_candidates` (route/search/index) and the load path
  (approved-but-not-fully-verified load is refused with a policy
  error, no content). CLI route goes through the same service.
- Human override: a quarantined skill with an active human override
  stays routable/loadable under the policy, still flagged
  `overridden`. Rationale: override is already an explicit,
  reason-required, audit-logged human decision that supersedes the
  gate; the policy does not silently cancel it. Owner can revisit.
- Tests: not_run skill routable+loadable by default, excluded+
  refused with policy on, routable again after an online-vuln scan;
  override routable under policy; config default/parse/legacy.

## Batch F — Provenance and updates: done (proposal) / done (check)

Commit `0f071b6`.

- `docs/PROVENANCE-PROPOSAL.md`: cosign keyless vs key pair vs SLSA/
  GitHub attestations, artifacts covered (binary, scanner, model,
  baselines, manifest, installers), phased installer verify/warn
  (warn now → verify-when-possible → fail-closed), bootstrap honesty,
  and the owner decisions needed (option, exact identity to pin,
  Rekor, installer fail-closed trade-off, mirror override). No
  signing implementation, no invented identity/key.
- `phantomskill update`: local freshness only, **no network** —
  binary/scanner/model/baselines installed version + age, corpus
  repos (last sync/commit/age) + skill counts, `vuln_check`; release
  status `unknown`, never claimed up-to-date.
  `phantomskill update --check`: explicit user action fetches the
  official release `manifest.json` once (same host allowlist as
  init; `--manifest-url` for mirrors/testing) and reports per
  component `up_to_date` / `update_available` / `newer_than_release`
  / `not_installed` / `unknown` (package SHA match wins; non-numeric
  versions without a SHA match stay `unknown`). Network failure =
  `unknown` + error + exit 2. Never downloads packages, never
  auto-updates (`auto_update: false` in JSON).
- Signature-absent warnings (warning only, not failure): install.sh,
  install.ps1, `init` download summary, and `update` output all state
  that no cosign/SLSA signature is published/verified yet and
  integrity is SHA-256 against the same-release manifest only.

## Tests (C–F)

- `cargo test --workspace`: **135 passed, 0 failed** (A+B: 124;
  +2 C unit, +1 C integration, +2 D unit, +1 D benchmark,
  +1 E config, +2 E service, +1 F unit, +1 F integration).
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo fmt --all -- --check`: clean. `sh -n install.sh`: ok
  (install.ps1 not executed — no PowerShell here; change is one
  Write-Host line mirroring install.sh).

## Remaining / not done

- Nothing in C–F is blocked. Owner decisions: provenance option +
  identity (batch F proposal), whether human override should also be
  subject to `require_fully_verified` (batch E, currently exempt),
  and the batch A combo-leg baseline residual.
- claude-api still times out SkillSpector at the 300s cap in every
  full sync; pre-existing, unchanged by A–F.
- No push, no release, no version change (still 0.2.2). Local
  commits only: A `4f84aa8`, B `422769b`, C `43dd0cc`, D `caac3c7`,
  E `37d14c9`, F `0f071b6`.
