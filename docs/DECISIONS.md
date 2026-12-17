# Decision records

Decisions that shape PhantomSkill's gate, with rationale and what
would change them. Owner decisions still open are marked as such;
nothing here invents an owner choice.

## Routable vs fully_verified (P1-E, default preserved)

Default: a `pass` verdict is routable even when
`vuln_check = not_run`. Rationale: requiring a fresh OSV snapshot
by default would quarantine-route nothing on a fresh offline
install, changing behavior for existing users. Opt in with
`security.require_fully_verified = true` to require pass + online
lookup or fresh local snapshot for routing/loading. Snapshot
freshness is evaluated at routing time because snapshot age at scan
time is not stored.

## Human override exemption (owner decision open)

A quarantined skill with an active human override (mandatory
reason, audit-logged, flagged `overridden`) stays routable/loadable
even under `require_fully_verified`. Rationale: the override is
already an explicit human decision superseding the gate; the policy
must not silently cancel it. Open owner decision: subject overrides
to the policy as well, or keep the exemption.

## Baseline combo-leg suppression (owner decision open)

Curated baselines may suppress a single non-hard combo leg (for
example E1, AS1) for content-hash-pinned, reviewed content. They
can never suppress a hard rule, a PhantomSkill rule, or a hard
category; validation rejects those, including YAML-escape/binary
encodings. Measured effect (P1-A): 10 of 15 starter baselines
changed a verdict. A blanket ban on combo legs would break the
curated set; recorded here rather than silently changed. Open
owner decision: keep, narrow, or ban combo-leg suppression.

## Static-only threat model

The gate is static analysis: SkillSpector `--no-llm` plus
PhantomSkill's own scoped heuristics. There is **no LLM scan**.
What it cannot catch, plainly:

- Malicious behavior that only appears at runtime, behind
  environment checks, time delays, or remote payloads fetched
  after approval.
- Semantically disguised instructions that no static rule or
  pattern recognizes.
- Vulnerabilities in dependencies when `vuln_check` is `not_run`
  or `stale`: there is **no live CVE data unless you opt in**
  (`security.osv_lookup = true` sends dependency names to OSV.dev,
  or `security.osv_snapshot_refresh = true` downloads bulk OSV
  snapshots, roughly a quarter gigabyte per refresh measured
  2026-12-17).
- A compromised scanner, model, baseline package, or release
  artifact: integrity today is SHA-256 against `manifest.json`
  from the same release. No cosign/SLSA signature is published or
  verified yet; signing is blocked pending the owner's identity
  decision (see `docs/PROVENANCE-PROPOSAL.md`).

Passing the gate is not a guarantee of safety. Quarantine is
fail-closed: errors, timeouts, and unverified skills are never
approved, routed, or loaded.

## Timeout and chronic errors (P2-B)

Per-skill timeout default stays 300 s
(`security.scan_timeout_secs`, 1..=3600): on the pinned starter
corpus every skill except one completes inside it, and lowering
the default without broader measurement would quarantine slow but
legitimate skills. That one skill costs up to 300 s per sync.
Errors are retried every sync by default
(`security.scan_error_skip_after = 0`); opting in to N skips
retrying after N consecutive errors for the same content, visibly,
with the skill staying quarantined. Owner decision if the default
timeout or skip threshold should change.

## No default network beyond sync/setup

Defaults: no OSV lookup, no OSV refresh, no update check, no
analytics transmission, no auto-update. Every network path beyond
repository sync and one-time setup downloads is explicit opt-in
with documented failure behavior that never upgrades posture.
