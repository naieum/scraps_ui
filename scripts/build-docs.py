#!/usr/bin/env python3
"""Build the guides and Rust API reference together under target/site."""
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / "target" / "book-build"
SITE = ROOT / "target" / "site"
REPO = "https://github.com/naieum/scraps_ui"
API = "https://naieum.github.io/scraps_ui/api/scraps_ui/"


def repository_link(match):
    """Point outside-the-book links at the original file on GitHub."""
    relative, _, anchor = match[1].partition("#")
    path = ROOT / relative
    if not path.exists() or ROOT not in path.resolve().parents:
        raise ValueError(f"invalid repository link: {relative}")
    kind = "tree" if path.is_dir() else "blob"
    suffix = f"#{anchor}" if anchor else ""
    return f"]({REPO}/{kind}/main/{relative}{suffix})"


def guides(book, output):
    shutil.copytree(ROOT / "scripts/book", book)
    shutil.copytree(ROOT / "docs", book / "src")
    shutil.copyfile(ROOT / "examples/gallery/assets/icon.svg", book / "theme/favicon.svg")
    for page in (book / "src").glob("*.md"):
        original = page.read_text(encoding="utf-8")
        content = re.sub(r"\]\(\.\./([^)]+)\)", repository_link, original)
        content = content.replace(f"]({API})", "](api/scraps_ui/index.html)")
        if page.name != "SUMMARY.md":
            content = content.replace("](README.md)", "](index.html)")
            content = content.replace("](SUMMARY.md)", f"]({REPO}/blob/main/docs/SUMMARY.md)")
        page.write_text(content, encoding="utf-8")
    subprocess.run(["mdbook", "build", "--dest-dir", output], cwd=book, check=True)

    # Keep mdBook's keyboard shortcuts, search and sidebar without duplicating its template.
    title = '<h1 class="menu-title">scrapsUI</h1>'
    icon = next(output.glob("favicon*.svg")).name
    home = ('<a class="menu-title" href="index.html" aria-label="scrapsUI home">'
            f'<img src="{icon}" alt="" width="30" height="30">'
            '<span>scrapsUI</span></a>')
    buttons = '<div class="right-buttons">'
    api = '<a class="api-link" href="api/scraps_ui/index.html">Rust API</a>'
    # Current browsers reject mdBook 0.5.4's empty, obsolete unload handler.
    for script in output.glob("book*.js"):
        code = script.read_text(encoding="utf-8")
        script.write_text(code.replace("window.onunload = function() { };", ""), encoding="utf-8")
    for page in output.glob("*.html"):
        html = page.read_text(encoding="utf-8")
        if page.name == "index.html" and (title not in html or buttons not in html):
            raise ValueError("Unexpected mdBook template. Use mdBook 0.5.4.")
        html = html.replace(title, home).replace(buttons, buttons + api)
        # Give the sidebar toggle native Enter and Space activation.
        html = re.sub(
            r'<label id="mdbook-sidebar-toggle"(.*?)</label>',
            lambda match: '<button type="button" id="mdbook-sidebar-toggle"'
            + match[1].replace(' for="mdbook-sidebar-toggle-anchor"', '') + '</button>'
            + '<noscript><a href="toc.html">Contents</a></noscript>', html, flags=re.DOTALL)
        html = html.replace('placeholder="Search this book ..."', 'placeholder="Search the guides"')
        page.write_text(html, encoding="utf-8")
    (output / "fonts").mkdir(exist_ok=True)
    for font in ("Inter.ttf", "Lilex-Regular.ttf", "Inter-OFL.txt", "Lilex-OFL.txt"):
        shutil.copyfile(ROOT / "assets/fonts" / font, output / "fonts" / font)


# Rustdoc leaves a few dependency links relative to the consuming crate when
# using --no-deps. Point the blanket implementations to their own references.
TRACING = "https://docs.rs/tracing/latest/tracing/"
DEPENDENCY_DOCS = {
    "dispatcher#setting-the-default-subscriber": TRACING + "dispatcher/index.html#setting-the-default-subscriber",
    "super::Subscriber": TRACING + "trait.Subscriber.html",
    "super::Span::current()": TRACING + "struct.Span.html#method.current",
    "crate::Span": TRACING + "struct.Span.html",
    "crate::bundle::FluentBundle::format_pattern":
        "https://docs.rs/fluent-bundle/latest/fluent_bundle/bundle/struct.FluentBundle.html#method.format_pattern",
    "CheckedBitPattern::is_valid_bit_pattern":
        "https://docs.rs/bytemuck/latest/bytemuck/checked/trait.CheckedBitPattern.html#tymethod.is_valid_bit_pattern",
}


def rust_reference(output):
    # Keep this target separate so unrelated crates cannot enter the search index.
    # Rustdoc retains removed source pages between builds.
    if (BUILD / "doc").exists():
        subprocess.run(["cargo", "clean", "--doc", "--target-dir", BUILD], cwd=ROOT, check=True)
    subprocess.run(["cargo", "doc", "--locked", "-p", "scraps_ui", "--all-features",
                    "--no-deps", "--target-dir", BUILD], cwd=ROOT, check=True)
    shutil.copytree(BUILD / "doc", output, ignore=shutil.ignore_patterns(".*"))

    for page in output.rglob("*.html"):
        html = page.read_text(encoding="utf-8")
        clean = html
        # Match the anonymous font requests made by rustdoc's CSS.
        clean = clean.replace('type="font/woff2"href=', 'type="font/woff2" crossorigin href=')
        for path, url in DEPENDENCY_DOCS.items():
            clean = clean.replace(f'href="{path}"', f'href="{url}"')
        if clean != html:
            page.write_text(clean, encoding="utf-8")

    (output / "index.html").write_text(
        '<!doctype html><html lang="en"><meta charset="utf-8"><title>scrapsUI Rust API</title>'
        '<meta http-equiv="refresh" content="0; url=scraps_ui/">'
        '<a href="scraps_ui/">scrapsUI Rust API</a></html>', encoding="utf-8")


def main():
    if not shutil.which("mdbook"):
        raise SystemExit("Install mdBook with cargo install mdbook --locked --version 0.5.4")
    SITE.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SITE.parent) as tmp:
        public = Path(tmp) / "public"
        guides(Path(tmp) / "book", public)
        rust_reference(public / "api")
        for path in public.rglob("*"):
            if path.is_file() and (str(ROOT).encode() in path.read_bytes()
                                   or ROOT.as_posix().lstrip("/") in path.relative_to(public).as_posix()):
                raise ValueError(f"local source path in {path.relative_to(public)}")
        (public / ".nojekyll").touch()
        if SITE.exists():
            if not (SITE / ".nojekyll").is_file():
                raise SystemExit(f"Refusing to replace unrelated files in {SITE}")
            shutil.rmtree(SITE)
        public.rename(SITE)
    print(f"Documentation: {SITE / 'index.html'}")


if __name__ == "__main__":
    main()
