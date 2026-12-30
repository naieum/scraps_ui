#!/usr/bin/env python3
"""Stage the x86-64 Linux gallery, tools, C/C++ host library and local PKGBUILD."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
from binary_archives import archive, package_hosts
from binary_notices import notices

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-unknown-linux-gnu"
ASSETS = ROOT / "examples/gallery/assets"
DIST = ROOT / "dist"


def run(*cmd):
    subprocess.run(cmd, cwd=ROOT, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=Path, help="Use this cross-built release directory")
    parser.add_argument("--host-bui", type=Path, help="Path to the native bui executable")
    args = parser.parse_args()
    release = args.artifacts
    if not release:
        run("cargo", "build", "--locked", "--target", TARGET, "--release", "-p", "bamboui",
            "--features", "ibus,pdf,services", "--example", "gallery")
        run("cargo", "build", "--locked", "--target", TARGET, "--release", "-p", "bui",
            "--features", "bamboui/ibus")
        run("cargo", "build", "--locked", "--target", TARGET, "--release", "-p", "bamboui-ffi")
        release = ROOT / f"target/{TARGET}/release"
    release = release.resolve()
    bui = (args.host_bui or release / "bui").resolve()
    version = json.loads((ASSETS / "app.bamboo.json").read_text())["version"]
    name = f"bamboui-linux-x86_64-{version}"
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as scratch:
        folder = Path(scratch) / name
        run(bui, "iconpack", "app-dir", "--manifest", ASSETS / "app.bamboo.json",
            "--binary", release / "examples/gallery", "-o", folder)
        shutil.copyfile(release / "bui", folder / "usr/bin/bui")
        legal = folder / "usr/share/licenses/bamboui-gallery-bin"
        legal.mkdir(parents=True)
        notices(legal, TARGET, features=("--features", "ibus,pdf,services"))
        shutil.copyfile(ROOT / "packaging/linux/README.txt", folder / "README.txt")
        target = DIST / f"{name}.tar.gz"
        archive(folder, target)

        package_hosts(Path(scratch), DIST, release / "libbamboo.so", legal,
                      platform="linux", arch="x86_64", version=version)
    digest = hashlib.sha256(target.read_bytes()).hexdigest()
    template = (ROOT / "packaging/arch/PKGBUILD.in").read_text()
    (DIST / "PKGBUILD").write_text(template.replace("@SHA256@", digest).replace("@VERSION@", version))
    print(digest, target)


if __name__ == "__main__":
    main()

