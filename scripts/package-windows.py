#!/usr/bin/env python3
"""Build portable Windows x64 gallery and C/C++ packages with MinGW-w64."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import zipfile

from binary_notices import notices, ROOT

TARGET = "x86_64-pc-windows-gnu"
DIST = ROOT / "dist"
HEADERS = ("include/scraps_ui.h", "include/bamboo/embedded_c.h", "include/bamboo/embedded_rust.h")


def build(*args):
    subprocess.run(["cargo", "build", "--locked", "--release", "--target", TARGET, *args],
                   cwd=ROOT, check=True)


def archive(folder):
    dest = DIST / f"{folder.name}.zip"
    with zipfile.ZipFile(dest, "w") as output:
        for item in sorted(folder.rglob("*")):
            if item.is_file():
                info = zipfile.ZipInfo(item.relative_to(folder.parent).as_posix())
                info.create_system = 0
                info.external_attr = 0x20
                output.writestr(info, item.read_bytes(), compress_type=zipfile.ZIP_DEFLATED)
    print(hashlib.sha256(dest.read_bytes()).hexdigest(), dest)


def inspect(objdump, path):
    output = subprocess.check_output([objdump, "-p", path], text=True, errors="replace")
    if "file format pei-x86-64" not in output:
        raise ValueError(f"expected a Windows x64 image at {path}")
    for dll in re.findall(r"DLL Name:\s+(\S+)", output):
        if dll.lower().startswith(("libgcc", "libstdc++", "libwinpthread", "libssp")):
            raise ValueError(f"{path.name} requires an unpackaged MinGW runtime {dll}")
    return output


def definition(output):
    # Fail the package if a header and the DLL disagree about the C ABI.
    headers = "\n".join((ROOT / f).read_text(encoding="utf-8") for f in HEADERS)
    headers = re.sub(r"/\*.*?\*/|//[^\n]*", "", headers, flags=re.S)
    declared = set(re.findall(r"\b(bamboo_\w+)\s*\(", headers))
    exports = set(re.findall(r"\b(bamboo_\w+)\s*$", output, flags=re.M))
    if not declared or declared != exports:
        raise ValueError(f"header/DLL symbol mismatch: {sorted(declared ^ exports)}")
    return "LIBRARY scraps_ui_ffi.dll\nEXPORTS\n" + "".join(f"    {s}\n" for s in sorted(exports))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=Path, help="Use a cross-built release directory")
    parser.add_argument("--objdump", default=shutil.which("x86_64-w64-mingw32-objdump") or "objdump")
    args = parser.parse_args()
    if not args.artifacts:
        build("-p", "scraps_ui", "--features", "pdf,services", "--example", "gallery")
        build("-p", "scraps_ui_cli")
        build("-p", "scraps_ui_ffi")
    release = (args.artifacts or ROOT / f"target/{TARGET}/release").resolve()
    version = json.loads((ROOT / "examples/gallery/assets/app.scraps_ui.json").read_bytes())["version"]
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as scratch:
        gallery = Path(scratch) / f"scraps_ui_gallery-windows-x86_64-{version}"
        hosts = Path(scratch) / f"scraps_ui_hosts-windows-x86_64-{version}"
        legal = gallery / "licenses"
        legal.mkdir(parents=True)
        notices(legal, TARGET, features=("--features", "pdf,services"))
        for name in ("mingw-w64-COPYING.txt", "mingw-w64-AUTHORS.txt"):
            shutil.copyfile(ROOT / "packaging/licenses" / name, legal / name)
        for src, dst in (("examples/gallery.exe", "scraps_ui_gallery.exe"), ("scraps_ui.exe", "scraps_ui.exe")):
            inspect(args.objdump, release / src)
            shutil.copyfile(release / src, gallery / dst)
        shutil.copyfile(ROOT / "packaging/windows/README.txt", gallery / "README.txt")

        lib = hosts / "lib"
        lib.mkdir(parents=True)
        symbols = definition(inspect(args.objdump, release / "scraps_ui_ffi.dll"))
        (lib / "scraps_ui_ffi.def").write_text(symbols, encoding="ascii")
        for item in ("scraps_ui_ffi.dll", "libscraps_ui_ffi.dll.a"):
            shutil.copyfile(release / item, lib / item)
        for item in (*HEADERS, "ffi/tests/embedded.c", "ffi/tests/document.c",
                     "ffi/examples/counter.cpp", "scripts/test-hosts.ps1"):
            (hosts / item).parent.mkdir(exist_ok=True, parents=True)
            shutil.copyfile(ROOT / item, hosts / item)
        shutil.copyfile(ROOT / "packaging/windows/HOSTS.txt", hosts / "README.txt")
        shutil.copytree(legal, hosts / "licenses")
        archive(gallery)
        archive(hosts)


if __name__ == "__main__":
    main()
