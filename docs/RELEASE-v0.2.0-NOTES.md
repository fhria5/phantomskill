# PhantomSkill v0.2.0 — draft release notes

Draft prepared in PR4; publish only with the v0.2.0 release, after the
clean-machine validation of the published assets is green. Claims below
are limited to what PR1–PR3 measured; sizes and timings of the actual
v0.2.0 assets must be read from its `manifest.json`, not copied from
v0.1.3 numbers.

## What's new

- **Zero-friction install.** `phantomskill init` with no flags detects
  your platform, shows the artifacts and download sizes from the latest
  release, asks `[Y/n]`, then downloads the scanner, model, and curated
  baselines with SHA-256 verification before extraction. `--yes`/`-y`
  is the non-interactive form; `--offline` plus
  `--scanner-archive`/`--model-archive` keeps the air-gapped path.
  Behavior change: bare `init` used to only prepare folders; it now
  downloads (use `--offline` for the old no-network behavior).
- **One-line installers.** `install.sh` / `install.ps1` in the release
  assets verify checksums before running anything, need no sudo/admin,
  and do not edit your PATH. Packages are now `.tar.gz` (Unix) /
  `.zip` (Windows); old `.tar.xz` packages are still accepted offline.
- **Parallel scanning with progress.** `sync` scans with half your CPU
  cores by default (cap 8; `--concurrency <1-32>` overrides) and shows
  progress with an ETA on stderr; `--json` stdout stays pure JSON.
  Measured on the starter set in our sandbox (4 vCPU, 1.5-core quota):
  826 s at 1 worker, 537 s at 2, 483 s at 4, 443 s at 8, identical
  verdicts at every concurrency. That is not a promise for your
  machine, and there is still no measured under-10-minute first
  install.
- **Quarantine transparency.** `phantomskill inspect <skill_id>` shows
  which rules fired (hard vs non-hard), source snippets, hash status,
  and whether a baseline or a human override is the right path.
  `phantomskill baseline sync` installs the curated baselines shipped
  in the release without overwriting your own baselines or overrides.
- **Routing.** Negative triggers / exclude keywords penalize (never
  veto) mismatched skills; local route→load feedback adds a small,
  clamped boost with no telemetry and no raw task text stored.
  Measured routing did not regress: Phase 3 corpus top-1 stays 85.1%
  (40/47), held-out pure-need tasks stay 60.7% (17/28), quarantine
  leaks stay 0 in every evaluation set.
- **Distribution.** Crates renamed to `phantomskill-*`
  (`cargo install phantomskill-cli`, then `phantomskill init` once);
  Homebrew tap `fhria5/tap` formula generated from the release
  manifest. Both install only the binary.

## Honest limits (unchanged)

- Passing the static security scan is not a guarantee of safety.
- Starter-repository quarantine rate is 23.5% with curated baselines
  installed (about half without); the gate was not loosened in v0.2.0.
- Intel Macs are not supported. Supported: Linux x64/arm64, macOS
  Apple Silicon, Windows x64.
- You do not need to install Python, Node, or Docker yourself; the
  scanner bundle carries its own isolated runtime and the model bundle
  carries ONNX Runtime.
