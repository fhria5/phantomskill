#!/bin/sh
# PhantomSkill installer (Linux/macOS) — spec v0.2.0 §1.2.
#
#   curl -fsSL https://github.com/fhria5/phantomskill/releases/latest/download/install.sh | sh
#
# Understands the curl|sh pattern: this script is short and readable; it downloads
# manifest.json + the binary package from the official GitHub Releases, verifies
# SHA-256 BEFORE extracting/running anything, installs to ~/.local/bin
# (no sudo, no editing PATH/.bashrc), then runs
# `phantomskill init --yes --profile developer` (verified download of scanner+model+
# baselines). Verified manual alternative: INSTALL.md.
#
# Env:
#   PHANTOMSKILL_INSTALL_DIR  destination folder (default ~/.local/bin)
#   PHANTOMSKILL_VERSION      pin the release tag (e.g. v0.2.1)
#   PHANTOMSKILL_NO_INIT=1    do not run init after installing
#   PHANTOMSKILL_RELEASE_BASE_URL  alternative download base (mirror/local testing)
set -eu

REPO="fhria5/phantomskill"
INSTALL_DIR="${PHANTOMSKILL_INSTALL_DIR:-$HOME/.local/bin}"
VERSION="${PHANTOMSKILL_VERSION:-}"
NO_INIT="${PHANTOMSKILL_NO_INIT:-}"

die() { echo "Error: $*" >&2; exit 1; }

# --- Target detection (Mac Intel unsupported: ONNX Runtime dropped it) ---
OS="$(uname -s)"
ARCH="$(uname -m)"
case "$OS/$ARCH" in
  Linux/x86_64)          TARGET="linux-x64" ;;
  Linux/aarch64|Linux/arm64) TARGET="linux-arm64" ;;
  Darwin/arm64)          TARGET="macos-arm64" ;;
  Darwin/x86_64)
    die "Mac Intel is not supported (ONNX Runtime no longer provides a build for it). PhantomSkill: Linux x64/arm64, macOS Apple Silicon, Windows x64." ;;
  *) die "platform $OS/$ARCH is not supported. Targets: linux-x64, linux-arm64, macos-arm64, windows-x64." ;;
esac

# --- Release URL base ---
if [ -n "${PHANTOMSKILL_RELEASE_BASE_URL:-}" ]; then
  BASE="${PHANTOMSKILL_RELEASE_BASE_URL%/}"
elif [ -n "$VERSION" ]; then
  case "$VERSION" in
    *[!A-Za-z0-9._-]*) die "PHANTOMSKILL_VERSION is invalid: $VERSION" ;;
  esac
  BASE="https://github.com/$REPO/releases/download/$VERSION"
else
  BASE="https://github.com/$REPO/releases/latest/download"
fi

# --- Required tools: curl (or wget), system tar, sha256 ---
command -v tar >/dev/null 2>&1 || die "tar not found; install tar first."
if command -v sha256sum >/dev/null 2>&1; then
  sha256_of() { sha256sum "$1" | awk '{print $1}'; }
elif command -v shasum >/dev/null 2>&1; then
  sha256_of() { shasum -a 256 "$1" | awk '{print $1}'; }
else
  die "sha256sum/shasum not found; cannot verify checksum."
fi
download() { # download <url> <dest>
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --proto '=https,file' --max-redirs 5 -o "$2" "$1" \
      || die "download failed: $1"
  elif command -v wget >/dev/null 2>&1; then
    wget -q --max-redirect=5 -O "$2" "$1" || die "download failed: $1"
  else
    die "curl/wget not found."
  fi
}

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT INT TERM

echo "PhantomSkill: target $TARGET, destination $INSTALL_DIR"
echo "Downloading manifest from $BASE/manifest.json"
download "$BASE/manifest.json" "$TMP/manifest.json"

# Take the phantomskill entry for this target from the manifest (our release
# format: one field per line or compact JSON; both are handled).
ENTRY="$(tr -d '\n' < "$TMP/manifest.json" | sed 's/},[[:space:]]*{/}\n{/g' \
  | grep '"name"[[:space:]]*:[[:space:]]*"phantomskill"' \
  | grep "\"target\"[[:space:]]*:[[:space:]]*\"$TARGET\"" | head -n 1 || true)"
[ -n "$ENTRY" ] || die "manifest has no phantomskill package for $TARGET; stopping."
FILE="$(printf '%s' "$ENTRY" | sed -n 's/.*"file"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p')"
SHA="$(printf '%s' "$ENTRY" | sed -n 's/.*"sha256"[[:space:]]*:[[:space:]]*"\([0-9a-fA-F]*\)".*/\1/p')"
case "$FILE" in
  phantomskill-"$TARGET".tar.gz) ;;
  *) die "unexpected binary file name in manifest: $FILE; stopping." ;;
esac
[ "${#SHA}" -eq 64 ] || die "sha256 in manifest is invalid; stopping."

echo "Downloading $FILE"
download "$BASE/$FILE" "$TMP/$FILE"

# Verify BEFORE extracting/running anything.
ACTUAL="$(sha256_of "$TMP/$FILE" | tr 'A-F' 'a-f')"
SHA="$(printf '%s' "$SHA" | tr 'A-F' 'a-f')"
if [ "$ACTUAL" != "$SHA" ]; then
  die "checksum mismatch for $FILE: manifest $SHA, file $ACTUAL — stopping, not extracted."
fi
echo "Checksum matches: $SHA"
echo "Warning: no cosign/SLSA signature is published or verified yet; integrity is SHA-256 against manifest.json from the same release only."

mkdir -p "$TMP/extract" "$INSTALL_DIR"
tar -xzf "$TMP/$FILE" -C "$TMP/extract"
[ -f "$TMP/extract/phantomskill" ] \
  || die "binary package contains no phantomskill file; stopping."
# Install via a temp file in the destination folder, then rename.
cp "$TMP/extract/phantomskill" "$INSTALL_DIR/.phantomskill.tmp.$$"
chmod +x "$INSTALL_DIR/.phantomskill.tmp.$$"
mv "$INSTALL_DIR/.phantomskill.tmp.$$" "$INSTALL_DIR/phantomskill"
echo "Installed: $INSTALL_DIR/phantomskill"
"$INSTALL_DIR/phantomskill" --version || true

case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *)
    echo "Note: $INSTALL_DIR is not on PATH yet. Add it yourself (the installer does not edit shell rc):"
    echo "  export PATH=\"$INSTALL_DIR:\$PATH\""
    ;;
esac

if [ "$NO_INIT" = "1" ]; then
  echo "PHANTOMSKILL_NO_INIT=1: init skipped. Run it yourself:"
  echo "  $INSTALL_DIR/phantomskill init --profile developer"
else
  echo "Running init (download scanner+model+baselines, SHA-256 verified)..."
  "$INSTALL_DIR/phantomskill" init --yes --profile developer
fi

cat <<EOF

Installed size: about 350 MB total (binary + scanner/model/baselines data).
Next steps (the installer does not run sync itself; absolute paths, because
$INSTALL_DIR may not be on PATH yet):
  $INSTALL_DIR/phantomskill sync    # clone + security-scan the starter repos (35 skills,
                       # a dozen-plus minutes the first time; skills that fail
                       # the scan are quarantined and never loaded)
  $INSTALL_DIR/phantomskill index
  $INSTALL_DIR/phantomskill doctor
MCP registration for your agent: command "$INSTALL_DIR/phantomskill", args ["mcp", "serve"].
EOF
