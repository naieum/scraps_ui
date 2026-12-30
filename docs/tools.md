# BamboUI development tools

`bui` is a standalone Rust binary in [tools/bui](../tools/bui). Applications using `bamboui` as a dependency do not pull in the command-line parser or the HTML importer. Run the examples from the source workspace.

```bash
cargo build --locked -p bui
export PATH="$PWD/target/debug:$PATH"
bui --help
bui catalog
bui catalog slider
bui catalog --animations
bui catalog --animations button/feedback/hover_nudge > target/nudge.json
```

`cargo run -p bui -- catalog` works without a PATH change. The Linux gallery package installs `bui` beside `bamboui-gallery`. Use `--help` after a subcommand to list its arguments.

## Preview and reload

```bash
bui dev examples/live/counter.bui.json
bui dev examples/live/card.html --width 800 --height 500 --bounds
bui dev examples/live/builder/Cargo.toml
```

- Edit the [counter](../examples/live/counter.bui.json) while it is open. Click **Add one**, edit the label and save. The preview process keeps the count when the edit succeeds.
- The [HTML example](../examples/live/card.html) also watches resolved local CSS and image inputs. See the import limits below.
- The [Cargo example](../examples/live/builder/src/main.rs) watches the manifest and its `src` tree. It runs `cargo run --quiet --manifest-path …` in the manifest directory. **Only use trusted Cargo projects.** This executes build scripts and the project's binary. The binary should write one JSON `Document` to stdout. Use stderr for logging.
- A worker validates each generation. After a failed build or parse the last working revision stays on screen with an error panel. Fix the source and save to resume. A custom integration can use `LiveView::watch_inputs` and report additional source files.
- `--screenshot target/preview.png` builds once, presents in a real window, saves and exits. The desktop uses its own clock and display scale. For a precise clock time or scale use `render`.

## A document

The root is a `ViewNode`. These fields describe each node.

| Field | Value |
| --- | --- |
| `type` | A component ID or a layout primitive |
| `key` | A unique name that stays the same across edits |
| `props` | Typed JSON values |
| `style` | Supported CSS declarations and theme tokens |
| `children` | Nested view nodes |
| `animations` | Catalog IDs |
| `clips` | Complete animation manifests |

```json
{
  "schema": 1,
  "title": "Choose a name",
  "state": {"name": "Ada"},
  "root": {
    "type": "col",
    "style": {"padding": "24px", "gap": "16px"},
    "children": [
      {"type": "input", "key": "field", "props": {"value": {"bind": "name"}}, "change": "name"},
      {"type": "text", "key": "label", "props": {"value": {"bind": "name", "format": "Hello, {}"}}},
      {"type": "button", "props": {"value": "Clear"}, "click": {"action": "set", "key": "name", "value": ""}}
    ]
  }
}
```

Bindings read named entries and optional `format` replaces `{}` with the current value. Use `index` to select a member of an array, for example `{"bind":"range","index":1}` for a range slider's upper value.

Rust code can use `Document::signal` to access the same state and `ViewNode::bind` with `ViewNode::change` for two-way editing. `change` sends an edited control's value to the named entry.

`click` supports `increment`, `set`, `toggle`, `copy`, `message`, `link`, `theme` and `reveal`. Your app handles requests such as opening a link. See [the schema and interpreter](../src/document/mod.rs) and [style parser](../src/document/style.rs). Use ordinary Rust views when you need application logic or callbacks.

## Inspect and render

```bash
bui inspect examples/live/card.html --width 800 --height 500
bui inspect examples/live/counter.bui.json --json > target/tree.json
bui inspector --input target/tree.json
bui render examples/live/card.html --width 800 --height 500 --scale 2 --time 0.5 -o target/card.png
```

`inspect` computes a retained tree without a window or GPU. A snapshot records node keys, parent links, rectangles, clips, interaction state, diagnostics and frame statistics.

`render` uses an offscreen GPU adapter. Width and height are logical units. Scale 2 here gives a 1600 × 1000 image. `--time` is in seconds. Pass `--light` for the light theme. Snapshots, logs and screenshots can contain application data.

In a standard desktop window **F11** toggles the layout overlay. **F12** starts a separate inspector with a picker, tree, frame information and console. It looks beside the executable or one level up from a Cargo `examples` directory.

Set `BAMBOO_DEVTOOLS_BIN` to an absolute path to the trusted `bui` executable if needed. Set `WindowOptions::allow_devtools` to false to disable the integration. The inspector communicates over child process pipes. No server is required.

## Import local HTML and CSS

```bash
bui port examples/live/card.html --strict --gaps target/gaps.json -o target/card.rs
bui port examples/live/card.html --format json -o target/card.bui.json
bui port examples/live/card.html --format builder -o target/builder.rs
bui anim tools/bui/tests/fixtures/card.css --name enter --timing '360ms ease both' -o target/enter.json
```

The default output is a Rust desktop program using `bamboui::prelude`. Use it as `src/main.rs` in a project that depends on the library. The builder form prints the document for `bui dev Cargo.toml`. Use the JSON output directly with `dev`, `inspect` or `render`.

The importer maps common semantic tags, form controls, local images, inline declarations and linked stylesheets. It handles supported selectors, variables, layout, colors and keyframes. Repeat `--css path.css` for each additional stylesheet. The importer resolves implicit file references under the HTML directory.

The importer skips remote stylesheets and JavaScript, including event handlers. It neither opens a browser nor fetches network resources.

Check the gap report and compare the output with the original. Some browser layouts have no exact native equivalent. In strict mode, any reported gap stops the importer before it writes the output.

## Application identity

Use the [gallery's manifest](../examples/gallery/assets/app.bamboo.json) as a reference. Keep the reverse-domain ID, Linux desktop basename, WM class and runtime app ID consistent. The icon paths are relative to the manifest folder. Use a square, high-resolution master image.

```bash
manifest=examples/gallery/assets/app.bamboo.json
bui iconpack validate --manifest "$manifest"
bui iconpack generate --manifest "$manifest" -o target/icons
cargo build --locked --release --example gallery
# Run the matching staging command for the binary you built
bui iconpack app-dir --manifest "$manifest" --binary target/release/examples/gallery -o target/Gallery.AppDir
bui iconpack mac-bundle --manifest "$manifest" --binary target/release/examples/gallery -o target/Gallery.app
```

`generate` creates platform metadata, PNG sizes, hicolor files, ICO, ICNS and a Rust asset module. The staging commands copy the supplied executable. They do not cross-compile, sign or publish an app. See [the Arch guide](arch.md) for packaging the gallery together with its inspector and notices.

For XDG desktop integration you can test install and removal in an isolated data directory. These two commands manage launchers and icons. Supply the executable separately on the application's search path.

```bash
bui iconpack install-user --manifest "$manifest" --data-home "$PWD/target/mock-xdg"
bui iconpack remove-user --app-id art.bamboui.RustGallery --data-home "$PWD/target/mock-xdg"
```

Omitting `--data-home` targets your actual XDG data home. The installer records managed files and checks for conflicts or local changes before replacing or removing them. Launching a normal window never invokes installation.
