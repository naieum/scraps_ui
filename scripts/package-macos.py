#!/usr/bin/env python3
"""Build and verify a local, ad-hoc signed gallery on macOS."""
import argparse
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import tempfile
from binary_archives import package_hosts
from binary_notices import notices, ROOT


def run(*cmd):
    subprocess.run(cmd, cwd=ROOT, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=Path, help="Use an existing native release directory")
    args = parser.parse_args()
    if platform.system() != "Darwin":
        parser.error("a native macOS installation is required")
    dest = ROOT / "dist"
    dest.mkdir(exist_ok=True)
    if not args.artifacts:
        run("cargo", "build", "--release", "--locked", "-p", "scraps_ui", "--features", "services,pdf", "--example", "gallery")
        run("cargo", "build", "--release", "--locked", "-p", "scraps_ui_cli")
        run("cargo", "build", "--release", "--locked", "-p", "scraps_ui_ffi")
    release = (args.artifacts or ROOT / "target/release").resolve()
    arch = platform.machine()
    target = "aarch64-apple-darwin" if arch == "arm64" else "x86_64-apple-darwin"
    with tempfile.TemporaryDirectory() as tmp:
        bundle = Path(tmp) / "scrapsUI Gallery.app"
        run(release / "scraps_ui", "iconpack", "mac-bundle", "--manifest",
            ROOT / "examples/gallery/assets/app.scraps_ui.json",
            "--binary", release / "examples/gallery", "-o", bundle)
        contents = bundle / "Contents"
        helpers = contents / "MacOS"
        helper = helpers / "scraps_ui"
        shutil.copyfile(release / "scraps_ui", helper)
        helper.chmod(0o755)
        legal = contents / "Resources/Licenses"
        legal.mkdir()
        notices(legal, target, features=("--features", "services,pdf"))
        plist = contents / "Info.plist"
        run("plutil", "-lint", plist)
        info = plistlib.loads(plist.read_bytes())
        version = info["CFBundleShortVersionString"]
        for path in [helper, bundle]:
            run("codesign", "--force", "--sign", "-", "--timestamp=none", path)
        run("codesign", "--verify", "--deep", "--strict", bundle)
        binary = helpers / info["CFBundleExecutable"]
        run(binary, "--help")
        run(helper, "--version")
        archive = dest / f"scraps_ui_gallery-macos-{arch}-{version}.zip"
        run("ditto", "-c", "-k", "--norsrc", "--keepParent", bundle, archive)
        print(archive)
        lib = release / "libscraps_ui_ffi.dylib"
        linked = subprocess.check_output(["otool", "-D", lib], text=True).splitlines()
        if "@rpath/libscraps_ui_ffi.dylib" not in linked:
            raise RuntimeError("expected a relocatable libscraps_ui_ffi.dylib")
        run("codesign", "--verify", "--strict", lib)
        package_hosts(Path(tmp), dest, lib, legal,
                      platform="macos", arch=arch, version=version)


if __name__ == "__main__":
    main()

