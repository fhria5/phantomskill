#!/usr/bin/env python3
"""Uji installer lokal dengan fixture manifest+paket (tanpa jaringan luar).

Unix: install.sh dengan PHANTOMSKILL_RELEASE_BASE_URL=file://...
Windows: install.ps1 dengan server HTTP loopback.
Kasus: pasang sukses (NO_INIT=1) dan checksum salah berhenti tanpa binary.
Dipakai CI (.github/workflows/ci.yml) dan bisa dijalankan lokal.
"""
import hashlib
import io
import json
import os
import pathlib
import platform
import shutil
import subprocess
import sys
import tarfile
import tempfile
import threading
import zipfile
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

ROOT = pathlib.Path(__file__).resolve().parent.parent
WINDOWS = sys.platform.startswith("win")


def target_name():
    machine = platform.machine().lower()
    if WINDOWS:
        return "windows-x64"
    if sys.platform == "darwin":
        return "macos-arm64"
    return "linux-arm64" if machine in ("aarch64", "arm64") else "linux-x64"


def make_fixture(release_dir: pathlib.Path, target: str, bad_checksum=False):
    release_dir.mkdir(parents=True, exist_ok=True)
    if WINDOWS:
        file = f"phantomskill-{target}.zip"
        with zipfile.ZipFile(release_dir / file, "w") as zf:
            zf.writestr("phantomskill.exe", b"dummy-phantomskill-exe")
    else:
        file = f"phantomskill-{target}.tar.gz"
        data = (b"#!/bin/sh\n"
                b"echo 'phantomskill 0.0.0-fixture'\n"
                b"[ -n \"$PHANTOMSKILL_TEST_MARKER\" ] && echo \"$@\" > \"$PHANTOMSKILL_TEST_MARKER\"\n"
                b"exit 0\n")
        with tarfile.open(release_dir / file, "w:gz") as tar:
            info = tarfile.TarInfo("./phantomskill")
            info.size = len(data)
            info.mode = 0o755
            tar.addfile(info, io.BytesIO(data))
    sha = hashlib.sha256((release_dir / file).read_bytes()).hexdigest()
    if bad_checksum:
        sha = "0" * 64
    manifest = {
        "schema": "phantomskill-manifest/2",
        "release_tag": "v0.0.0-fixture",
        "packages": [{
            "name": "phantomskill", "version": "0.0.0", "target": target,
            "file": file, "sha256": sha,
            "size_bytes": (release_dir / file).stat().st_size,
        }],
    }
    (release_dir / "manifest.json").write_text(json.dumps(manifest, indent=2))
    return file


def run_installer(release_dir: pathlib.Path, install_dir: pathlib.Path, no_init=True):
    env = dict(os.environ)
    env["PHANTOMSKILL_INSTALL_DIR"] = str(install_dir)
    if no_init:
        env["PHANTOMSKILL_NO_INIT"] = "1"
    else:
        env.pop("PHANTOMSKILL_NO_INIT", None)
    if WINDOWS:
        handler = lambda *a, **kw: SimpleHTTPRequestHandler(  # noqa: E731
            *a, directory=str(release_dir), **kw)
        server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        env["PHANTOMSKILL_RELEASE_BASE_URL"] = f"http://127.0.0.1:{server.server_port}"
        shell = shutil.which("pwsh") or shutil.which("powershell")
        if not shell:
            server.shutdown()
            raise SystemExit("pwsh/powershell tidak ditemukan")
        try:
            return subprocess.run(
                [shell, "-NoProfile", "-ExecutionPolicy", "Bypass",
                 "-File", str(ROOT / "install.ps1")],
                env=env, capture_output=True, text=True, timeout=120)
        finally:
            server.shutdown()
    env["PHANTOMSKILL_RELEASE_BASE_URL"] = release_dir.as_uri()
    return subprocess.run(
        ["sh", str(ROOT / "install.sh")],
        env=env, capture_output=True, text=True, timeout=120)


def main():
    target = target_name()
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        # Sintaks sh selalu diperiksa.
        if not WINDOWS:
            subprocess.run(["sh", "-n", str(ROOT / "install.sh")], check=True)

        release = tmp / "release"
        make_fixture(release, target)
        install_dir = tmp / "bin"
        result = run_installer(release, install_dir)
        print(result.stdout)
        if result.returncode != 0:
            print(result.stderr, file=sys.stderr)
            raise SystemExit(f"installer sukses-case gagal: exit {result.returncode}")
        exe = install_dir / ("phantomskill.exe" if WINDOWS else "phantomskill")
        assert exe.is_file(), f"binary tidak terpasang di {exe}"
        if not WINDOWS:
            assert os.access(exe, os.X_OK), "binary tidak executable"

        # Checksum salah: berhenti, tidak ada binary terpasang.
        release_bad = tmp / "release-bad"
        make_fixture(release_bad, target, bad_checksum=True)
        install_bad = tmp / "bin-bad"
        result = run_installer(release_bad, install_bad)
        assert result.returncode != 0, "checksum salah harus gagal"
        assert not (install_bad / exe.name).exists(), "checksum salah tidak boleh memasang binary"
        combined = result.stdout + result.stderr
        assert "checksum" in combined.lower(), combined

        # Tanpa NO_INIT installer menjalankan init --yes --profile developer
        # (dan tidak menjalankan sync). Unix saja: dummy Windows bukan exe asli.
        if not WINDOWS:
            marker = tmp / "init-args.txt"
            os.environ["PHANTOMSKILL_TEST_MARKER"] = str(marker)
            try:
                result = run_installer(release, tmp / "bin-init", no_init=False)
            finally:
                del os.environ["PHANTOMSKILL_TEST_MARKER"]
            assert result.returncode == 0, result.stdout + result.stderr
            args = marker.read_text()
            assert "init --yes --profile developer" in args, args
            assert "sync" not in args, args
    print("test-installer: OK", target)


if __name__ == "__main__":
    main()
