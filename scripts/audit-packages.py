#!/usr/bin/env python3
"""Audit kesiapan crates.io semua crate PhantomSkill (PR4 v0.2.0).

Untuk tiap crate: metadata wajib lengkap, dependensi internal membawa
version (syarat publish), dan daftar berkas paket bersih dari artefak
fase/rahasia. Gagal = exit 1 dengan alasan jelas.

Catatan jujur: `cargo publish --dry-run` penuh hanya bisa untuk crate
tanpa dependensi internal (phantomskill-core) sebelum publish pertama,
karena crates.io belum mengenal phantomskill-* lain. Urutan publish
nyata topologis: core -> store/security/index/embed/sync -> route ->
mcp -> cli, manual oleh pemilik.
"""
import json
import subprocess
import sys

FORBIDDEN = ("fase", "dist/", "target/", ".env", "secret", ".pem", ".key",
             "release-v", ".db")


def run(*args):
    return subprocess.run(args, capture_output=True, text=True, check=True)


def main():
    meta = json.loads(run("cargo", "metadata", "--no-deps",
                          "--format-version", "1").stdout)
    pkgs = {p["name"]: p for p in meta["packages"]}
    internal = set(pkgs)
    problems = []
    for name in sorted(pkgs):
        p = pkgs[name]
        for field in ("description", "license", "repository", "readme"):
            if not p.get(field):
                problems.append(f"{name}: metadata {field} kosong")
        if not p.get("keywords"):
            problems.append(f"{name}: keywords kosong")
        if not p.get("categories"):
            problems.append(f"{name}: categories kosong")
        for dep in p["dependencies"]:
            if dep["name"] in internal and dep.get("req") in (None, "*"):
                problems.append(
                    f"{name}: dependensi internal {dep['name']} tanpa version")
        files = run("cargo", "package", "--list", "--allow-dirty",
                    "-p", name).stdout.splitlines()
        for f in files:
            if any(bad in f for bad in FORBIDDEN):
                problems.append(f"{name}: berkas terlarang ikut paket: {f}")
        print(f"{name} {p['version']}: {len(files)} berkas paket")
    if problems:
        print("\nGAGAL audit paket:", file=sys.stderr)
        for problem in problems:
            print(" -", problem, file=sys.stderr)
        return 1
    print("audit paket: semua crate bersih dan metadata lengkap")
    return 0


if __name__ == "__main__":
    sys.exit(main())
