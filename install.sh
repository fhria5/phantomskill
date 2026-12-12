#!/bin/sh
# PhantomSkill installer (Linux/macOS) — spec v0.2.0 §1.2.
#
#   curl -fsSL https://github.com/fhria5/phantomskill/releases/latest/download/install.sh | sh
#
# Memahami pola curl|sh: skrip ini pendek dan terbaca; ia mengunduh
# manifest.json + paket binary dari GitHub Releases resmi, memverifikasi
# SHA-256 SEBELUM ekstrak/menjalankan apa pun, memasang ke ~/.local/bin
# (tanpa sudo, tanpa mengedit PATH/.bashrc), lalu menjalankan
# `phantomskill init --yes --profile developer` (unduh scanner+model+
# baselines terverifikasi). Alternatif manual terverifikasi: INSTALL.md.
#
# Env:
#   PHANTOMSKILL_INSTALL_DIR  folder tujuan (default ~/.local/bin)
#   PHANTOMSKILL_VERSION      pin tag rilis (mis. v0.2.0)
#   PHANTOMSKILL_NO_INIT=1    jangan jalankan init sesudah pasang
#   PHANTOMSKILL_RELEASE_BASE_URL  basis unduhan alternatif (mirror/uji lokal)
set -eu

REPO="fhria5/phantomskill"
INSTALL_DIR="${PHANTOMSKILL_INSTALL_DIR:-$HOME/.local/bin}"
VERSION="${PHANTOMSKILL_VERSION:-}"
NO_INIT="${PHANTOMSKILL_NO_INIT:-}"

die() { echo "Galat: $*" >&2; exit 1; }

# --- Deteksi target (Mac Intel tidak didukung: ONNX Runtime berhenti) ---
OS="$(uname -s)"
ARCH="$(uname -m)"
case "$OS/$ARCH" in
  Linux/x86_64)          TARGET="linux-x64" ;;
  Linux/aarch64|Linux/arm64) TARGET="linux-arm64" ;;
  Darwin/arm64)          TARGET="macos-arm64" ;;
  Darwin/x86_64)
    die "Mac Intel tidak didukung (ONNX Runtime tidak lagi menyediakan build untuknya). PhantomSkill: Linux x64/arm64, macOS Apple Silicon, Windows x64." ;;
  *) die "platform $OS/$ARCH tidak didukung. Target: linux-x64, linux-arm64, macos-arm64, windows-x64." ;;
esac

# --- Basis URL rilis ---
if [ -n "${PHANTOMSKILL_RELEASE_BASE_URL:-}" ]; then
  BASE="${PHANTOMSKILL_RELEASE_BASE_URL%/}"
elif [ -n "$VERSION" ]; then
  case "$VERSION" in
    *[!A-Za-z0-9._-]*) die "PHANTOMSKILL_VERSION tidak valid: $VERSION" ;;
  esac
  BASE="https://github.com/$REPO/releases/download/$VERSION"
else
  BASE="https://github.com/$REPO/releases/latest/download"
fi

# --- Alat yang dibutuhkan: curl (atau wget), tar bawaan, sha256 ---
command -v tar >/dev/null 2>&1 || die "tar tidak ditemukan; pasang tar dulu."
if command -v sha256sum >/dev/null 2>&1; then
  sha256_of() { sha256sum "$1" | awk '{print $1}'; }
elif command -v shasum >/dev/null 2>&1; then
  sha256_of() { shasum -a 256 "$1" | awk '{print $1}'; }
else
  die "sha256sum/shasum tidak ditemukan; tidak bisa verifikasi checksum."
fi
download() { # download <url> <dest>
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --proto '=https,file' --max-redirs 5 -o "$2" "$1" \
      || die "unduh gagal: $1"
  elif command -v wget >/dev/null 2>&1; then
    wget -q --max-redirect=5 -O "$2" "$1" || die "unduh gagal: $1"
  else
    die "curl/wget tidak ditemukan."
  fi
}

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT INT TERM

echo "PhantomSkill: target $TARGET, tujuan $INSTALL_DIR"
echo "Mengunduh manifest dari $BASE/manifest.json"
download "$BASE/manifest.json" "$TMP/manifest.json"

# Ambil entri phantomskill untuk target ini dari manifest (format rilis
# kami: satu field per baris atau JSON rapat; keduanya ditangani).
ENTRY="$(tr -d '\n' < "$TMP/manifest.json" | sed 's/},[[:space:]]*{/}\n{/g' \
  | grep '"name"[[:space:]]*:[[:space:]]*"phantomskill"' \
  | grep "\"target\"[[:space:]]*:[[:space:]]*\"$TARGET\"" | head -n 1 || true)"
[ -n "$ENTRY" ] || die "manifest tidak punya paket phantomskill untuk $TARGET; berhenti."
FILE="$(printf '%s' "$ENTRY" | sed -n 's/.*"file"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p')"
SHA="$(printf '%s' "$ENTRY" | sed -n 's/.*"sha256"[[:space:]]*:[[:space:]]*"\([0-9a-fA-F]*\)".*/\1/p')"
case "$FILE" in
  phantomskill-"$TARGET".tar.gz) ;;
  *) die "nama file binary di manifest tidak terduga: $FILE; berhenti." ;;
esac
[ "${#SHA}" -eq 64 ] || die "sha256 di manifest tidak valid; berhenti."

echo "Mengunduh $FILE"
download "$BASE/$FILE" "$TMP/$FILE"

# Verifikasi SEBELUM ekstrak/menjalankan apa pun.
ACTUAL="$(sha256_of "$TMP/$FILE")"
if [ "$ACTUAL" != "$SHA" ]; then
  die "checksum tidak cocok untuk $FILE: manifest $SHA, file $ACTUAL — berhenti, tidak diekstrak."
fi
echo "Checksum cocok: $SHA"

mkdir -p "$TMP/extract" "$INSTALL_DIR"
tar -xzf "$TMP/$FILE" -C "$TMP/extract"
[ -f "$TMP/extract/phantomskill" ] \
  || die "paket binary tidak berisi file phantomskill; berhenti."
# Pasang lewat file sementara di folder tujuan lalu rename.
cp "$TMP/extract/phantomskill" "$INSTALL_DIR/.phantomskill.tmp.$$"
chmod +x "$INSTALL_DIR/.phantomskill.tmp.$$"
mv "$INSTALL_DIR/.phantomskill.tmp.$$" "$INSTALL_DIR/phantomskill"
echo "Terpasang: $INSTALL_DIR/phantomskill"
"$INSTALL_DIR/phantomskill" --version || true

case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *)
    echo "Catatan: $INSTALL_DIR belum ada di PATH. Tambahkan sendiri (installer tidak mengedit shell rc):"
    echo "  export PATH=\"$INSTALL_DIR:\$PATH\""
    ;;
esac

if [ "$NO_INIT" = "1" ]; then
  echo "PHANTOMSKILL_NO_INIT=1: init dilewati. Jalankan sendiri:"
  echo "  $INSTALL_DIR/phantomskill init --profile developer"
else
  echo "Menjalankan init (unduh scanner+model+baselines, SHA-256 terverifikasi)..."
  "$INSTALL_DIR/phantomskill" init --yes --profile developer
fi

cat <<EOF

Langkah berikut (installer tidak menjalankan sync sendiri):
  phantomskill sync    # clone + pindai keamanan repo starter (35 skill,
                       # belasan menit pertama kali; skill gagal pindai
                       # dikarantina dan tidak pernah dimuat)
  phantomskill index
  phantomskill doctor
Registrasi MCP untuk agen Anda: command "$INSTALL_DIR/phantomskill", args ["mcp", "serve"].
EOF
