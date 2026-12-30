"""Shared packaging for the gallery and optional C/C++ consumers."""
import gzip
import hashlib
import shutil
import tarfile
from binary_notices import ROOT


def archive(directory, dest):
    # Stable order, deterministic archive headers and no host user names.
    with dest.open("wb") as file, gzip.GzipFile(filename="", fileobj=file, mode="wb", mtime=0) as z:
        with tarfile.open(mode="w|", fileobj=z, format=tarfile.GNU_FORMAT) as tar:
            for path in sorted(directory.rglob("*")):
                if not path.is_file():
                    continue
                name = path.relative_to(directory.parent)
                info = tar.gettarinfo(str(path), arcname=str(name))
                info.mtime = info.uid = info.gid = 0
                info.uname = info.gname = "root"
                executable = path.name == "AppRun" or path.parent.name in {"bin", "scripts", "lib"}
                info.mode = 0o755 if executable else 0o644
                with path.open("rb") as f:
                    tar.addfile(info, f)


def package_hosts(scratch, dest, lib, legal, *, platform, arch, version):
    hosts = scratch / f"scraps_ui_hosts-{platform}-{arch}-{version}"
    (hosts / "lib").mkdir(parents=True)
    shutil.copyfile(lib, hosts / "lib" / lib.name)
    for item in ("include/scraps_ui.h", "include/bamboo/embedded_c.h", "include/bamboo/embedded_rust.h",
                 "ffi/tests/embedded.c", "ffi/tests/document.c",
                 "ffi/examples/counter.cpp", "scripts/test-hosts.sh"):
        (hosts / item).parent.mkdir(exist_ok=True, parents=True)
        shutil.copyfile(ROOT / item, hosts / item)
    readme = (ROOT / "packaging/HOSTS.txt.in").read_text()
    label = "macOS" if platform == "macos" else "Linux"
    driver = "Metal" if platform == "macos" else "Vulkan"
    (hosts / "README.txt").write_text(readme.format(arch=arch, system=label, driver=driver))
    shutil.copytree(legal, hosts / "licenses")
    library = dest / f"{hosts.name}.tar.gz"
    archive(hosts, library)
    print(hashlib.sha256(library.read_bytes()).hexdigest(), library)
