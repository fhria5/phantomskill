#!/usr/bin/env python3
"""Hasilkan Formula/phantomskill.rb dari manifest.json rilis.

Pemakaian: homebrew-formula.py <manifest.json> <tag> [keluaran.rb]
Tanpa keluaran: cetak ke stdout. Gagal tertutup bila entri binary
macos-arm64/linux-x64/linux-arm64 tidak lengkap atau sha256 tidak sah.
Formula hanya memasang binary; scanner+model diunduh `phantomskill init`
(terverifikasi SHA-256 terhadap manifest rilis yang sama).
"""
import json
import pathlib
import re
import sys

TARGETS = {  # target manifest -> blok Homebrew
    "macos-arm64": ("on_macos do\n    on_arm do", "    end\n  end"),
    "linux-x64": ("on_linux do\n    on_intel do", "    end\n  end"),
    "linux-arm64": ("on_linux do\n    on_arm do", "    end\n  end"),
}
REPO = "fhria5/phantomskill"


def generate(manifest, tag):
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        raise SystemExit(f"tag tidak sah: {tag}")
    version = tag[1:]
    entries = {}
    for e in manifest.get("packages", []):
        if e.get("name") == "phantomskill" and e.get("target") in TARGETS:
            entries[e["target"]] = e
    missing = set(TARGETS) - set(entries)
    if missing:
        raise SystemExit(f"manifest kurang binary target: {sorted(missing)}")
    blocks = []
    for target in ("macos-arm64", "linux-x64", "linux-arm64"):
        e = entries[target]
        if e.get("version") != version:
            raise SystemExit(
                f"versi manifest {target} {e.get('version')} != tag {tag}")
        if not re.fullmatch(r"[0-9a-f]{64}", e.get("sha256", "")):
            raise SystemExit(f"sha256 tidak sah untuk {target}")
        if not e["file"].endswith(".tar.gz"):
            raise SystemExit(f"paket {target} bukan .tar.gz: {e['file']}")
        open_, close = TARGETS[target]
        url = (f"https://github.com/{REPO}/releases/download/{tag}/"
               f"{e['file']}")
        blocks.append(
            f"  {open_}\n"
            f'      url "{url}"\n'
            f'      sha256 "{e["sha256"]}"\n'
            f"{close}")
    body = "\n\n".join(blocks)
    return f'''# Dihasilkan scripts/homebrew-formula.py dari manifest rilis {tag}.
# Jangan edit manual; workflow homebrew-tap.yml memperbaruinya.
class Phantomskill < Formula
  desc "Fail-closed skill router for AI agents (MCP)"
  homepage "https://github.com/{REPO}"
  version "{version}"
  license "Apache-2.0"

{body}

  def install
    bin.install "phantomskill"
  end

  def caveats
    <<~EOS
      Run `phantomskill init` once to download and verify the scanner
      and model bundles (about 59-79 MB in v0.1.3) before routing works.
      Intel Macs are not supported.
    EOS
  end

  test do
    assert_match version.to_s, shell_output("#{{bin}}/phantomskill --version")
    # Tanpa scanner terpasang, doctor harus gagal tertutup (exit 2),
    # bukan melaporkan sehat.
    ENV["PHANTOMSKILL_HOME"] = testpath.to_s
    output = shell_output("#{{bin}}/phantomskill doctor", 2)
    assert_match(/scanner|doctor/i, output)
  end
end
'''


def main(argv):
    if len(argv) not in (3, 4):
        print(__doc__, file=sys.stderr)
        return 2
    manifest = json.loads(pathlib.Path(argv[1]).read_text())
    formula = generate(manifest, argv[2])
    if len(argv) == 4:
        pathlib.Path(argv[3]).write_text(formula)
        print(f"formula ditulis: {argv[3]}")
    else:
        print(formula, end="")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
