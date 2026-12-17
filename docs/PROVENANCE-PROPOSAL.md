# Provenance proposal — cosign / SLSA (P1-F, proposal only)

Status: **proposal, not implemented.** No signing identity, key, or
certificate exists for PhantomSkill today, and none is invented here.
Current integrity story, stated plainly everywhere it matters
(installers, `init`, `update --check`): packages are SHA-256-verified
against `manifest.json` **from the same GitHub release**. That detects
corruption and mismatched downloads; it does not prove who built the
artifacts, because whoever can replace a release asset can also
replace the manifest. This document is the decision package for
closing that gap.

## Artifacts that would be covered

Per release, for every target (linux-x64, linux-arm64, macos-arm64,
windows-x64):

- `phantomskill-<target>.tar.gz` / `.zip` (binary)
- scanner bundle, model bundle (per target)
- baselines package (`any` target)
- `manifest.json` itself (the root the installer and `init` trust)
- `install.sh` / `install.ps1` (served from the release; users pipe
  them to a shell, so their provenance matters as much as the binary)

## Options

### A. Cosign keyless (Sigstore) from GitHub Actions — recommended to evaluate first

The release workflow signs each artifact (and the manifest) with
`cosign sign-blob` using an OIDC identity issued to the workflow run;
signatures + certificates are uploaded as release assets, with a
transparency-log entry (Rekor) by default.

- Identity: the certificate would bind to the repository + workflow
  path + ref that produced the release. **The exact identity string
  is an owner decision** (which repo, which workflow file, tag refs
  only or branches too) and must be pinned in the installer/`init`
  verification code once chosen — it is deliberately not guessed here.
- Pros: no long-lived private key to store, rotate, or leak; identity
  is auditable in a public log; verification is offline-capable with
  a bundled Fulcio root (plus optional Rekor check when online).
- Cons: adds a Sigstore dependency to the trust story; verifier in
  the installer scripts needs `cosign` present or a vendored verifier
  in the binary (the binary cannot verify itself before first run —
  see "installer verify/warn" below); keyless identity changes if the
  workflow is renamed/moved.

### B. Cosign with a project key pair

A dedicated signing key signs artifacts; the public key is published
in the repo and pinned in installers.

- Pros: simple mental model, works from any builder (not only GitHub
  Actions), verification needs only the public key.
- Cons: private-key custody is the whole ballgame — storage, backup,
  rotation, revocation, and what happens if it leaks. For a solo
  maintainer this is a real operational burden and a single point of
  compromise. Not recommended unless keyless is rejected for policy
  reasons.

### C. SLSA provenance / GitHub artifact attestations

The release workflow emits SLSA provenance (e.g. via
`actions/attest-build-provenance` or the SLSA generator) attesting
source repo, commit, workflow, and builder for each artifact digest.

- Pros: proves *how* artifacts were built (source + builder), which
  is stronger than a signature over opaque bytes; native GitHub UX
  (`gh attestation verify`).
- Cons: verification tooling is GitHub-centric; the installer still
  needs a verify step users will actually run; provenance without a
  pinned expected identity/workflow is only as good as the check.
- Note: A and C compose — cosign keyless signatures for the manifest
  plus SLSA provenance for build inputs is a common end state.

## Installer verify / warn behavior (proposed)

Phased, warn-first, never silently claim verification that did not
happen:

1. **Now (implemented):** installers, `init`, and `update --check`
   print a warning that no cosign/SLSA signature is published or
   verified and integrity is SHA-256 against the same-release
   manifest only. Warning, not failure — there is nothing to verify
   against yet.
2. **Signing published, verification optional:** release assets gain
   `.sig`/`.pem` (option A/B) and/or attestations (C). Installers
   verify when the tooling is available and warn clearly when it is
   not; `init` (running inside the already-installed binary) verifies
   scanner/model/baselines signatures in-process before extraction
   and fails closed on mismatch.
3. **Verification required:** once the identity is pinned and a
   release or two has shipped signed, installers fail closed when a
   signature is absent or invalid, with an explicit documented
   override for mirrors/offline media. The override must be a flag
   the user types, never a silent fallback.

Bootstrap honesty: the one-line installer cannot fully verify the
first binary it downloads without an external verifier or a pinned
key/identity checked by something already trusted. The realistic
chain is: installer verifies manifest signature (needs `cosign` or a
small pinned verifier), manifest hashes verify packages, and the
installed binary verifies everything after that. If `cosign` is not
assumed present, phase 2/3 for the installer itself may stay
warn-only while `init` becomes fail-closed; that trade-off is an
owner decision, not a detail to hide.

## Decisions needed from the owner

1. Option A, B, C, or A+C?
2. If A/C: the exact expected identity (repository, workflow path,
   ref pattern) to pin in verification code.
3. Rekor/transparency-log online check required, optional, or
   offline-only verification?
4. Installer phase-3 behavior: fail closed without `cosign` present,
   or warn-only in the shell installer + fail-closed in `init`?
5. Mirror/offline override shape (flag name, audit note).
6. Whether baselines and the model bundle get the same treatment as
   the binary/scanner (recommended: yes, they are executable-adjacent
   inputs — baselines change gate verdicts, the model runs via ONNX).

## Non-goals

- No auto-update tied to provenance; `update --check` stays check-only.
- No claim of "verified" in README/installer text until verification
  actually runs and fails closed on mismatch.
- No new outbound network by default: verification must work offline
  for already-downloaded artifacts; any online transparency check is
  opt-in or part of an explicit download the user already approved.
