#!/usr/bin/env bash
# Bangun paket distribusi terkompresi PhantomSkill + manifest.json berisi
# SHA-256 terpin. Deterministik: urutan entri terurut, mtime tetap
# 2026-01-01, uid/gid 0, xz preset 6 (via python lzma, tanpa perlu
# biner xz/tar GNU — jalan di Linux/macOS/Windows Git Bash).
#
# Pemakaian lama (tetap didukung, hanya scanner + model):
#   package-dist.sh <scanner_dir> <model_dir> <ort_lib> [out_dir]
#
# Pemakaian baru (tambah binary phantomskill ke paket + manifest):
#   BINARY_PATH=<path binary> [BINARY_VERSION=<x.y.z>] \
#     package-dist.sh <scanner_dir> <model_dir> <ort_lib> [out_dir]
#   atau argumen kelima: package-dist.sh <scanner> <model> <ort> <out> <binary>
#   BINARY_VERSION kosong -> dibaca dari [workspace.package] Cargo.toml
#   di direktori kerja; bila tidak ketemu skrip gagal keras.
#
# Env:
#   TARGET           linux-x64 (default) | linux-arm64 | macos-arm64 |
#                    windows-x64  (Mac Intel tidak didukung: ORT berhenti)
#   SCANNER_VERSION  default 2.13.9 (pin SkillSpector)
#   BINARY_PATH      path binary phantomskill (phantomskill.exe di Windows)
#   BINARY_VERSION   versi binary untuk manifest
#   PYTHON_BIN       interpreter python (default python3, fallback python;
#                    di runner Windows set PYTHON_BIN=python)
#
# Hasil di out_dir:
#   phantomskill-<target>.xz            binary mentah ter-xz (Linux/macOS)
#   phantomskill-<target>.zip           berisi phantomskill.exe (Windows)
#   phantomskill-scanner-<ver>-<target>.tar.xz
#   phantomskill-model-all-MiniLM-L6-v2-quantized-<target>.tar.xz
#   manifest.json  DIGABUNG: entri target lain yang sudah ada dipertahankan,
#                  entri (name,target) yang sama diganti hasil terbaru.
#                  Manifest lama rusak -> gagal keras, tidak ditimpa diam-diam.
#   SHA256SUMS     untuk semua entri manifest yang filenya ada di out_dir.
#
# scanner_dir: folder bundle SkillSpector onedir (berisi executable
#              `skillspector`, atau `skillspector.exe` di Windows)
# model_dir:   folder model AllMiniLML6V2Q (layout datar atau onnx/)
# ort_lib:     libonnxruntime.so* / libonnxruntime*.dylib / onnxruntime.dll
#              sesuai TARGET; nama di dalam paket dinormalkan menjadi
#              libonnxruntime.so / libonnxruntime.dylib / onnxruntime.dll.
#              Strip hanya untuk .so Linux (strip .dylib merusak tanda
#              tangan kode macOS; .dll tidak di-strip).
set -euo pipefail
SCANNER_DIR=${1:?folder bundle pemindai}
MODEL_DIR=${2:?folder model}
ORT_LIB=${3:?path lib ONNX Runtime}
OUT=${4:-dist}
BINARY_PATH=${5:-${BINARY_PATH:-}}
TARGET=${TARGET:-linux-x64}
SCANNER_VERSION=${SCANNER_VERSION:-2.13.9}
PYTHON_BIN=${PYTHON_BIN:-}
if [ -z "$PYTHON_BIN" ]; then
  if command -v python3 >/dev/null 2>&1; then PYTHON_BIN=python3;
  elif command -v python >/dev/null 2>&1; then PYTHON_BIN=python;
  else echo "python3/python tidak ditemukan" >&2; exit 1; fi
fi

case "$TARGET" in
  linux-x64|linux-arm64)   SCANNER_EXE=skillspector;     ORT_NAME=libonnxruntime.so ;;
  macos-arm64)   SCANNER_EXE=skillspector;     ORT_NAME=libonnxruntime.dylib ;;
  windows-x64)             SCANNER_EXE=skillspector.exe; ORT_NAME=onnxruntime.dll ;;
  *) echo "TARGET tidak dikenal: $TARGET" >&2; exit 1 ;;
esac

# Gagal keras bila masukan hilang — jangan hasilkan paket setengah.
[ -d "$SCANNER_DIR" ] || { echo "folder pemindai tidak ada: $SCANNER_DIR" >&2; exit 1; }
[ -f "$SCANNER_DIR/$SCANNER_EXE" ] || { echo "executable pemindai tidak ada: $SCANNER_DIR/$SCANNER_EXE" >&2; exit 1; }
[ -d "$SCANNER_DIR/_internal" ] || { echo "bundle pemindai tanpa _internal: $SCANNER_DIR" >&2; exit 1; }
[ -d "$MODEL_DIR" ] || { echo "folder model tidak ada: $MODEL_DIR" >&2; exit 1; }
[ -f "$ORT_LIB" ] || { echo "lib ONNX Runtime tidak ada: $ORT_LIB" >&2; exit 1; }
case "$TARGET:$(basename "$ORT_LIB")" in
  linux-*:libonnxruntime.so|linux-*:libonnxruntime.so.*) ;;
  macos-*:libonnxruntime.dylib|macos-*:libonnxruntime.*.dylib) ;;
  windows-x64:onnxruntime.dll) ;;
  *) echo "nama lib ONNX '$ORT_LIB' tidak cocok TARGET $TARGET (harap $ORT_NAME)" >&2; exit 1 ;;
esac
if [ -n "$BINARY_PATH" ]; then
  [ -f "$BINARY_PATH" ] || { echo "binary tidak ada: $BINARY_PATH" >&2; exit 1; }
  if [ "$TARGET" = windows-x64 ] && [ "$(basename "$BINARY_PATH")" != phantomskill.exe ]; then
    echo "binary Windows harus bernama phantomskill.exe: $BINARY_PATH" >&2; exit 1
  fi
fi

mkdir -p "$OUT"
WORK=$(mktemp -d "${TMPDIR:-$OUT}/.package-work.XXXXXX"); trap 'rm -rf "$WORK"' EXIT

# --- Bundle pemindai dirampingkan: buang dependensi yang terbukti tidak
# dipakai mode --no-llm (bukti: docs/PADAT-UNDUHAN-REPORT.md). Analyzer dan
# aturan TIDAK disentuh. cryptography dipertahankan (jalur skill bertanda
# tangan), tiktoken dipertahankan (analyzer semantik mengimpornya).
# Salin via python agar portabel (cp --preserve hanya GNU) dan symlink
# serta bit executable dipertahankan.
"$PYTHON_BIN" - "$SCANNER_DIR" "$WORK/scanner" <<'PY'
import shutil, sys
shutil.copytree(sys.argv[1], sys.argv[2], symlinks=True)
PY
for drop in boto3 botocore langchain_aws-*.dist-info zstandard setuptools \
            websockets websockets-*.dist-info opentelemetry_api-*.dist-info \
            numpy numpy.libs numpy-*.dist-info; do
  rm -rf "$WORK/scanner/_internal"/$drop
done

# --- Paket model + ONNX Runtime.
mkdir -p "$WORK/model"
for f in model_quantized.onnx tokenizer.json config.json special_tokens_map.json tokenizer_config.json; do
  if [ -f "$MODEL_DIR/$f" ]; then cp "$MODEL_DIR/$f" "$WORK/model/"
  elif [ -f "$MODEL_DIR/onnx/$f" ]; then cp "$MODEL_DIR/onnx/$f" "$WORK/model/"
  else echo "file model $f tidak ditemukan di $MODEL_DIR" >&2; exit 1; fi
done
cp "$ORT_LIB" "$WORK/model/$ORT_NAME"
if [ "$ORT_NAME" = libonnxruntime.so ] && command -v strip >/dev/null 2>&1; then
  strip "$WORK/model/$ORT_NAME" 2>/dev/null || true
fi

SCANNER_FILE="phantomskill-scanner-$SCANNER_VERSION-$TARGET.tar.xz"
MODEL_FILE="phantomskill-model-all-MiniLM-L6-v2-quantized-$TARGET.tar.xz"
if [ "$TARGET" = windows-x64 ]; then BINARY_FILE="phantomskill-$TARGET.zip";
else BINARY_FILE="phantomskill-$TARGET.xz"; fi

# --- Kemas deterministik + gabung manifest (satu proses python).
"$PYTHON_BIN" - "$OUT" "$TARGET" "$SCANNER_VERSION" \
  "$WORK/scanner" "$SCANNER_FILE" "$WORK/model" "$MODEL_FILE" \
  "$BINARY_PATH" "$BINARY_FILE" "${BINARY_VERSION:-}" <<'PY'
import hashlib, json, lzma, os, pathlib, re, sys, tarfile, zipfile

(out, target, scanner_ver, scanner_dir, scanner_file,
 model_dir, model_file, binary_path, binary_file, binary_ver) = sys.argv[1:11]
out = pathlib.Path(out)
EPOCH = 1767225600  # 2026-01-01T00:00:00Z

def pack_tar_xz(src_dir, dest):
    src = pathlib.Path(src_dir)
    entries = []
    for root, dirs, files in os.walk(src):
        dirs.sort()
        for name in dirs + sorted(files):
            entries.append(pathlib.Path(root) / name)
    entries.sort(key=lambda p: p.relative_to(src).as_posix())
    with lzma.open(dest, "wb", preset=6) as xz:
        with tarfile.open(fileobj=xz, mode="w", format=tarfile.GNU_FORMAT) as tar:
            root_info = tarfile.TarInfo("./")
            root_info.type = tarfile.DIRTYPE
            root_info.mode = 0o755
            root_info.mtime = EPOCH
            tar.addfile(root_info)
            for path in entries:
                arc = "./" + path.relative_to(src).as_posix()
                info = tar.gettarinfo(str(path), arc)
                info.mtime = EPOCH
                info.uid = info.gid = 0
                info.uname = info.gname = ""
                info.mode = info.mode & 0o777
                if info.isdir() or info.issym() or info.islnk():
                    tar.addfile(info)
                else:
                    with open(path, "rb") as fh:
                        tar.addfile(info, fh)

def pack_binary(src, dest):
    data = pathlib.Path(src).read_bytes()
    if dest.suffix == ".zip":
        info = zipfile.ZipInfo(pathlib.Path(src).name, date_time=(2026, 1, 1, 0, 0, 0))
        info.create_system = 3
        info.external_attr = 0o755 << 16
        info.compress_type = zipfile.ZIP_DEFLATED
        with zipfile.ZipFile(dest, "w", compression=zipfile.ZIP_DEFLATED,
                             compresslevel=9) as zf:
            zf.writestr(info, data)
    else:
        dest.write_bytes(lzma.compress(data, preset=6))

def entry(name, version, file):
    p = out / file
    return {"name": name, "version": version, "target": target, "file": file,
            "sha256": hashlib.sha256(p.read_bytes()).hexdigest(),
            "size_bytes": p.stat().st_size}

pack_tar_xz(scanner_dir, out / scanner_file)
pack_tar_xz(model_dir, out / model_file)
new = [entry("scanner", scanner_ver, scanner_file),
       entry("model", "all-MiniLM-L6-v2-quantized", model_file)]
if binary_path:
    if not binary_ver:
        cargo = pathlib.Path("Cargo.toml")
        m = re.search(r"\[workspace\.package\][^\[]*?^version\s*=\s*\"([^\"]+)\"",
                      cargo.read_text(), re.M | re.S) if cargo.is_file() else None
        if not m:
            sys.exit("BINARY_VERSION kosong dan versi workspace tidak terbaca "
                     "dari ./Cargo.toml — set BINARY_VERSION eksplisit")
        binary_ver = m.group(1)
    pack_binary(binary_path, out / binary_file)
    new.insert(0, entry("phantomskill", binary_ver, binary_file))

# Gabung dengan manifest lama: pertahankan target lain, ganti yang sama.
manifest_path = out / "manifest.json"
kept = []
if manifest_path.is_file():
    try:
        old = json.loads(manifest_path.read_text())
        kept = [e for e in old["packages"]
                if (e["name"], e["target"]) not in {(n["name"], n["target"]) for n in new}]
    except Exception as exc:
        sys.exit(f"manifest lama rusak ({manifest_path}): {exc} — perbaiki/hapus manual, tidak ditimpa")
order = {"phantomskill": 0, "scanner": 1, "model": 2}
packages = sorted(kept + new, key=lambda e: (e["target"], order.get(e["name"], 9), e["name"]))
manifest_path.write_text(json.dumps({"packages": packages}, indent=2) + "\n")

sums = []
for e in packages:
    if (out / e["file"]).is_file():
        sums.append(f"{e['sha256']}  {e['file']}")
    else:
        print(f"peringatan: {e['file']} di manifest tapi tidak ada di {out}, "
              "dilewati dari SHA256SUMS", file=sys.stderr)
(out / "SHA256SUMS").write_text("\n".join(sums) + "\n")

for e in new:
    print(e["file"], e["size_bytes"], e["sha256"])
print("manifest:", len(packages), "entri ->", manifest_path)
PY
