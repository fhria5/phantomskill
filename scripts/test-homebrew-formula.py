#!/usr/bin/env python3
"""Uji kering generator formula Homebrew (fixture manifest, tanpa jaringan)."""
import importlib.util
import pathlib
import sys

spec = importlib.util.spec_from_file_location(
    "homebrew_formula",
    pathlib.Path(__file__).with_name("homebrew-formula.py"))
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)


def manifest(version="0.2.0"):
    pkgs = []
    for target in ("macos-arm64", "linux-x64", "linux-arm64", "windows-x64"):
        pkgs.append({
            "name": "phantomskill", "version": version, "target": target,
            "file": f"phantomskill-{target}.tar.gz",
            "sha256": "a" * 64, "size_bytes": 1,
        })
    return {"schema": "phantomskill-manifest/2", "packages": pkgs}


def expect_fail(fn, label):
    try:
        fn()
    except SystemExit:
        print(f"ok gagal tertutup: {label}")
        return
    raise AssertionError(f"seharusnya gagal: {label}")


formula = mod.generate(manifest(), "v0.2.0")
for needle in ("class Phantomskill < Formula", 'version "0.2.0"',
               "on_macos", "on_linux", "on_arm", "on_intel",
               "releases/download/v0.2.0/phantomskill-macos-arm64.tar.gz",
               'sha256 "' + "a" * 64 + '"', "phantomskill init",
               "Intel Macs are not supported", "doctor"):
    assert needle in formula, needle
assert "windows" not in formula.lower()
print("ok formula lengkap 3 target Unix")

expect_fail(lambda: mod.generate(manifest(), "0.2.0"), "tag tanpa v")
expect_fail(lambda: mod.generate(manifest("0.1.3"), "v0.2.0"),
            "versi manifest != tag")
bad = manifest()
bad["packages"] = bad["packages"][:2]
expect_fail(lambda: mod.generate(bad, "v0.2.0"), "target kurang")
bad = manifest()
bad["packages"][0]["sha256"] = "xyz"
expect_fail(lambda: mod.generate(bad, "v0.2.0"), "sha256 tidak sah")
bad = manifest()
bad["packages"][0]["file"] = "phantomskill-macos-arm64.tar.xz"
expect_fail(lambda: mod.generate(bad, "v0.2.0"), "format lama ditolak")
print("semua uji formula lolos")
