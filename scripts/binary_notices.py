"""Collect third-party notices for local native builds."""
from pathlib import Path
import json
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def notices(path, target, *, features=()):
    """Include license texts and exact-version source links from the locked Cargo tree."""
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", *features, "--format-version", "1",
         "--filter-platform", target], cwd=ROOT))
    items = sorted((p for p in meta["packages"] if p["source"]), key=lambda p: p["id"])
    paths = {p["name"]: Path(p["manifest_path"]).parent for p in items}
    files = [ROOT / "LICENSE", ROOT / "NOTICE", *sorted((ROOT / "assets/fonts").glob("*-OFL.txt"))]
    for f in files:
        shutil.copyfile(f, path / f.name)
    with (path / "THIRD-PARTY.txt").open("w", encoding="utf-8") as out:
        print("Rust dependencies, including transitive and build dependencies.", file=out)
        print("Unmodified crate source archives are available at the URLs below.", file=out)
        for p in items:
            name, version = p["name"], p["version"]
            src = Path(p["manifest_path"]).parent
            print("\n" + "=" * 72, file=out)
            print(f"{name} {version}   {p['license'] or ''}", file=out)
            print(f"https://crates.io/api/v1/crates/{name}/{version}/download", file=out)
            texts = sorted(f for f in src.iterdir() if f.is_file() and
                           f.name.lower().startswith(("licen", "unlicen", "copying", "notice", "copyright")))
            if p["license_file"]:
                texts.append(src / p["license_file"])
            # These crates omit a license text at their package root.
            if not texts:
                if name == "selectors":
                    texts.append(paths["cssparser"] / "LICENSE")  # MPL 2.0
                elif name == "alloc-stdlib":
                    # Published from the alloc-no-stdlib repository's subdirectory.
                    texts.append(paths["alloc-no-stdlib"] / "LICENSE")
                elif name == "clipboard-win":
                    if p["license"] != "BSL-1.0":
                        raise ValueError(f"review license for {name} {version}")
                    # Boost Software License 1.0, also used by this crate's dependency.
                    texts.append(paths["error-code"] / "LICENSE")
                elif name in {"spirv", "fluent-langneg", "intl_pluralrules",
                              "gl_generator", "khronos_api", "winapi-x86_64-pc-windows-gnu",
                              "mac-notification-sys"} or name.startswith("accesskit"):
                    if "Apache-2.0" not in p["license"]:
                        raise ValueError(f"review license for {name} {version}")
                    texts.append(ROOT / "LICENSE")  # Apache 2.0
                elif name == "dispatch" or p["repository"] == "https://github.com/madsmtm/objc2":
                    if name != "dispatch":
                        print("Objective-C bindings by Steven Sheldon, Mads Marquart and contributors.", file=out)
                        print("https://github.com/madsmtm/objc2/blob/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/LICENSE.md", file=out)
                    texts.append(ROOT / "packaging/licenses/objc2-MIT.txt")
                else:
                    texts.append(ROOT / f"packaging/licenses/{name}.txt")
            for f in dict.fromkeys(texts):
                print(f"\n{f.name}\n{f.read_text(encoding='utf-8')}", file=out)
