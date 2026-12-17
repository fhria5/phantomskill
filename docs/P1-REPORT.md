# P1 Report — batches A+B (2026-12-17)

Local only: no push, no release, no version change (still 0.2.2).
Plan: `docs/P1-PLAN.md`, on top of P0 commit 376c319.
Honest numbers unchanged: held-out routing 60.7% (not re-measured —
routing untouched in A+B), starter quarantine 23.5% (8/35) after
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

## Remaining / not done

- Batches C–F not started (this pass was A+B only).
- claude-api still times out SkillSpector at the 300s cap in every
  full sync; that is pre-existing and unchanged by A+B.
- The combo-leg baseline residual in batch A is documented above for
  an owner decision; no behavior change was made.
