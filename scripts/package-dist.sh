#!/usr/bin/env bash
# Bangun paket distribusi PhantomSkill + manifest.json berisi SHA-256
# terpin. Format (keputusan 13 Des 2026): .tar.gz semua Unix (tar bawaan
# cukup untuk installer), .zip Windows x64. Deterministik: urutan entri
# terurut, mtime tetap 2026-01-01, uid/gid 0 (via python tarfile/gzip/
# zipfile — jalan di Linux/macOS/Windows Git Bash). Paket lama .tar.xz
# v0.1.3 tetap diterima init jalur offline, tapi tidak lagi dihasilkan.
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
#   BASELINES_DIR    folder baseline kurasi (default starter/baselines
#                    bila ada); INCLUDE_BASELINES=0 untuk melewati
#   BASELINES_VERSION versi paket baselines (default BINARY_VERSION /
#                    versi workspace)
#   INSTALLER_DIR    folder install.sh/install.ps1 (default .);
#                    INCLUDE_INSTALLERS=0 untuk melewati
#
# Hasil di out_dir:
#   phantomskill-<target>.tar.gz        berisi phantomskill (Linux/macOS)
#   phantomskill-<target>.zip           berisi phantomskill.exe (Windows)
#   phantomskill-scanner-<ver>-<target>.tar.gz | .zip (Windows)
#   phantomskill-model-all-MiniLM-L6-v2-quantized-<target>.tar.gz | .zip
#   phantomskill-baselines-<version>.tar.gz  baseline kurasi, target any
#   install.sh / install.ps1            disalin (checksum di SHA256SUMS,
#                                       bukan entri manifest paket)
#   manifest.json  schema phantomskill-manifest/2 + release_tag; DIGABUNG:
#                  entri target lain dipertahankan, (name,target) sama
#                  diganti. Manifest lama rusak -> gagal keras.
#   SHA256SUMS     semua entri manifest yang filenya ada + installer.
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

if [ "$TARGET" = windows-x64 ]; then EXT="zip"; else EXT="tar.gz"; fi
SCANNER_FILE="phantomskill-scanner-$SCANNER_VERSION-$TARGET.$EXT"
MODEL_FILE="phantomskill-model-all-MiniLM-L6-v2-quantized-$TARGET.$EXT"
BINARY_FILE="phantomskill-$TARGET.$EXT"
BASELINES_DIR=${BASELINES_DIR:-starter/baselines}
INSTALLER_DIR=${INSTALLER_DIR:-.}

# --- Kemas deterministik + gabung manifest (satu proses python).
"$PYTHON_BIN" - "$OUT" "$TARGET" "$SCANNER_VERSION" \
  "$WORK/scanner" "$SCANNER_FILE" "$WORK/model" "$MODEL_FILE" \
  "$BINARY_PATH" "$BINARY_FILE" "${BINARY_VERSION:-}" \
  "$BASELINES_DIR" "${BASELINES_VERSION:-}" "${INCLUDE_BASELINES:-1}" \
  "$INSTALLER_DIR" "${INCLUDE_INSTALLERS:-1}" <<'PY'
import gzip, hashlib, io, json, os, pathlib, re, shutil, sys, tarfile, zipfile

(out, target, scanner_ver, scanner_dir, scanner_file,
 model_dir, model_file, binary_path, binary_file, binary_ver,
 baselines_dir, baselines_ver, include_baselines,
 installer_dir, include_installers) = sys.argv[1:16]
out = pathlib.Path(out)
EPOCH = 1767225600  # 2026-01-01T00:00:00Z
WINDOWS = target == "windows-x64"

def sorted_entries(src):
    entries = []
    for root, dirs, files in os.walk(src):
        dirs.sort()
        for name in dirs + sorted(files):
            entries.append(pathlib.Path(root) / name)
    entries.sort(key=lambda p: p.relative_to(src).as_posix())
    return entries

def pack_tar_gz(src_dir, dest):
    src = pathlib.Path(src_dir)
    with open(dest, "wb") as raw:
        with gzip.GzipFile(filename="", mode="wb", compresslevel=9,
                           fileobj=raw, mtime=EPOCH) as gz:
            with tarfile.open(fileobj=gz, mode="w", format=tarfile.GNU_FORMAT) as tar:
                root_info = tarfile.TarInfo("./")
                root_info.type = tarfile.DIRTYPE
                root_info.mode = 0o755
                root_info.mtime = EPOCH
                tar.addfile(root_info)
                for path in sorted_entries(src):
                    arc = "./" + path.relative_to(src).as_posix()
                    info = tar.gettarinfo(str(path), arc)
                    info.mtime = EPOCH
                    info.uid = info.gid = 0
                    info.uname = info.gname = ""
                    # Mode dinormalkan: checkout Windows 0o666 vs Unix
                    # 0o644 membuat paket baselines beda antar job.
                    info.mode = 0o755 if (info.isdir() or info.mode & 0o111) else 0o644
                    if info.isdir() or info.issym() or info.islnk():
                        tar.addfile(info)
                    else:
                        with open(path, "rb") as fh:
                            tar.addfile(info, fh)

def pack_zip_dir(src_dir, dest):
    src = pathlib.Path(src_dir)
    with zipfile.ZipFile(dest, "w", compression=zipfile.ZIP_DEFLATED,
                         compresslevel=9) as zf:
        for path in sorted_entries(src):
            rel = path.relative_to(src).as_posix()
            if path.is_dir() and not path.is_symlink():
                info = zipfile.ZipInfo(rel + "/", date_time=(2026, 1, 1, 0, 0, 0))
                info.create_system = 3
                info.external_attr = 0o755 << 16
                zf.writestr(info, b"")
            else:
                # Symlink di Windows: simpan isi targetnya sebagai file biasa.
                mode = 0o755 if os.access(path, os.X_OK) else 0o644
                info = zipfile.ZipInfo(rel, date_time=(2026, 1, 1, 0, 0, 0))
                info.create_system = 3
                info.external_attr = mode << 16
                info.compress_type = zipfile.ZIP_DEFLATED
                zf.writestr(info, path.read_bytes())

def pack_dir(src_dir, dest):
    if dest.suffix == ".zip":
        pack_zip_dir(src_dir, dest)
    else:
        pack_tar_gz(src_dir, dest)

def pack_binary(src, dest):
    # Binary selalu di akar paket dengan nama phantomskill[.exe] agar
    # installer tinggal ekstrak (tar bawaan / Expand-Archive).
    name = "phantomskill.exe" if WINDOWS else "phantomskill"
    data = pathlib.Path(src).read_bytes()
    if dest.suffix == ".zip":
        info = zipfile.ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
        info.create_system = 3
        info.external_attr = 0o755 << 16
        info.compress_type = zipfile.ZIP_DEFLATED
        with zipfile.ZipFile(dest, "w", compression=zipfile.ZIP_DEFLATED,
                             compresslevel=9) as zf:
            zf.writestr(info, data)
    else:
        with open(dest, "wb") as raw:
            with gzip.GzipFile(filename="", mode="wb", compresslevel=9,
                               fileobj=raw, mtime=EPOCH) as gz:
                with tarfile.open(fileobj=gz, mode="w", format=tarfile.GNU_FORMAT) as tar:
                    info = tarfile.TarInfo("./" + name)
                    info.size = len(data)
                    info.mode = 0o755
                    info.mtime = EPOCH
                    info.uid = info.gid = 0
                    info.uname = info.gname = ""
                    tar.addfile(info, io.BytesIO(data))

def workspace_version():
    cargo = pathlib.Path("Cargo.toml")
    if cargo.is_file():
        m = re.search(r"\[workspace\.package\][^\[]*?^version\s*=\s*\"([^\"]+)\"",
                      cargo.read_text(), re.M | re.S)
        if m:
            return m.group(1)
    return ""

def entry(name, version, file, tgt=None):
    p = out / file
    return {"name": name, "version": version, "target": tgt or target,
            "file": file,
            "sha256": hashlib.sha256(p.read_bytes()).hexdigest(),
            "size_bytes": p.stat().st_size}

pack_dir(scanner_dir, out / scanner_file)
pack_dir(model_dir, out / model_file)
new = [entry("scanner", scanner_ver, scanner_file),
       entry("model", "all-MiniLM-L6-v2-quantized", model_file)]
if binary_path:
    if not binary_ver:
        binary_ver = workspace_version()
    if not binary_ver:
        sys.exit("BINARY_VERSION kosong dan versi workspace tidak terbaca "
                 "dari ./Cargo.toml — set BINARY_VERSION eksplisit")
    pack_binary(binary_path, out / binary_file)
    new.insert(0, entry("phantomskill", binary_ver, binary_file))

# Paket baselines kurasi: satu untuk semua target (target=any), .tar.gz.
if include_baselines != "0" and pathlib.Path(baselines_dir).is_dir():
    if not (pathlib.Path(baselines_dir) / "manifest.toml").is_file():
        sys.exit(f"folder baselines tanpa manifest.toml: {baselines_dir}")
    ver = baselines_ver or binary_ver or workspace_version()
    if not ver:
        sys.exit("BASELINES_VERSION kosong dan versi tidak terbaca; "
                 "set BASELINES_VERSION atau INCLUDE_BASELINES=0")
    baselines_file = f"phantomskill-baselines-{ver}.tar.gz"
    pack_tar_gz(baselines_dir, out / baselines_file)
    new.append(entry("baselines", ver, baselines_file, tgt="any"))
elif include_baselines != "0":
    print(f"peringatan: folder baselines tidak ada ({baselines_dir}), "
          "paket baselines dilewati", file=sys.stderr)

# Installer ikut aset rilis; checksum-nya masuk SHA256SUMS, bukan manifest.
installers = []
if include_installers != "0":
    for name in ("install.sh", "install.ps1"):
        src = pathlib.Path(installer_dir) / name
        if src.is_file():
            shutil.copyfile(src, out / name)
            installers.append(name)
        else:
            print(f"peringatan: {src} tidak ada, installer dilewati",
                  file=sys.stderr)

# Gabung dengan manifest lama: pertahankan target lain, ganti yang sama.
manifest_path = out / "manifest.json"
kept = []
release_tag = f"v{binary_ver}" if binary_ver else None
if manifest_path.is_file():
    try:
        old = json.loads(manifest_path.read_text())
        kept = [e for e in old["packages"]
                if (e["name"], e["target"]) not in {(n["name"], n["target"]) for n in new}]
        release_tag = release_tag or old.get("release_tag")
    except Exception as exc:
        sys.exit(f"manifest lama rusak ({manifest_path}): {exc} — perbaiki/hapus manual, tidak ditimpa")
order = {"phantomskill": 0, "scanner": 1, "model": 2, "baselines": 3}
packages = sorted(kept + new,
                  key=lambda e: (e["target"] == "any", e["target"],
                                 order.get(e["name"], 9), e["name"]))
manifest = {"schema": "phantomskill-manifest/2", "packages": packages}
if release_tag:
    manifest = {"schema": "phantomskill-manifest/2",
                "release_tag": release_tag, "packages": packages}
manifest_path.write_text(json.dumps(manifest, indent=2) + "\n")

sums = []
for e in packages:
    if (out / e["file"]).is_file():
        sums.append((e["file"], e["sha256"]))
    else:
        print(f"peringatan: {e['file']} di manifest tapi tidak ada di {out}, "
              "dilewati dari SHA256SUMS", file=sys.stderr)
for name in installers:
    sums.append((name, hashlib.sha256((out / name).read_bytes()).hexdigest()))
sums.sort()
(out / "SHA256SUMS").write_text(
    "".join(f"{sha}  {file}\n" for file, sha in sums))

for e in new:
    print(e["file"], e["size_bytes"], e["sha256"])
for name in installers:
    print(name, (out / name).stat().st_size)
print("manifest:", len(packages), "entri ->", manifest_path)
PY
