#!/usr/bin/env python3
"""Build the Cargo library package and the complete Rust source workspace."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
FILES = (".gitattributes", ".gitignore", "Cargo.toml", "Cargo.lock", "LICENSE", "NOTICE", "README.md", "build.rs")
TREES = ("animations", "assets", "canvas", "components", "docs", "examples", "ffi", "include",
         "packaging", "scenes", "scripts", "shaders", "src", "tests", "tools")


def metadata(folder):
    return json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=folder))


def sources():
    yield from (ROOT / name for name in FILES)
    for tree in TREES:
        root = ROOT / tree
        if root.is_symlink() or not root.is_dir():
            raise ValueError(f"missing source directory or unsupported link: {tree}")
        for base, dirs, files in os.walk(root):
            dirs[:] = sorted(d for d in dirs if d not in ("target", "dist", "__pycache__")
                             and not d.startswith(".") and not d.endswith(".dSYM"))
            for name in dirs:
                if (Path(base) / name).is_symlink():
                    raise ValueError(f"unsupported link: {Path(base) / name}")
            for name in sorted(files):
                path = Path(base) / name
                if name.startswith(".") or name.endswith((".pyc", "~")):
                    continue
                if path != ROOT / "examples/starter/overlay.png":
                    yield path


def main():
    info = metadata(ROOT)
    lib = next(p for p in info["packages"] if p["name"] == "scraps_ui")
    for example in ("examples/starter", "examples/live/builder"):
        metadata(ROOT / example)
    subprocess.run(["cargo", "package", "--locked", "--allow-dirty", "-p", "scraps_ui"],
                   cwd=ROOT, check=True)
    crate = Path(info["target_directory"]) / "package" / f"scraps_ui-{lib['version']}.crate"
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=DIST) as staging:
        archive = Path(staging) / "scraps_ui.zip"
        with zipfile.ZipFile(archive, "w") as output:
            for path in sorted(sources()):
                if path.is_symlink() or not path.is_file():
                    raise ValueError(f"unsupported source file: {path}")
                entry = zipfile.ZipInfo("scraps_ui/" + path.relative_to(ROOT).as_posix())
                entry.create_system = 3
                mode = 0o755 if path.stat().st_mode & 0o111 or path.suffix == ".sh" else 0o644
                entry.external_attr = (stat.S_IFREG | mode) << 16
                output.writestr(entry, path.read_bytes(), compress_type=zipfile.ZIP_DEFLATED,
                                compresslevel=9)
        with zipfile.ZipFile(archive) as check:
            for name in check.namelist():
                original = ROOT / Path(name).relative_to("scraps_ui")
                if check.read(name) != original.read_bytes():
                    raise ValueError(f"workspace changed while packaging {original}")
        shutil.copyfile(crate, Path(staging) / crate.name)
        for filename in (archive.name, crate.name):
            dest = DIST / filename
            (Path(staging) / filename).replace(dest)
            print(hashlib.sha256(dest.read_bytes()).hexdigest(), dest)


if __name__ == "__main__":
    main()
