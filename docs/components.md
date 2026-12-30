# Component guide

The public entry points for all 39 folders are available through `scraps_ui::prelude::*`. Open the gallery's **Catalog** tab to search by ID, test a control and inspect its property schema. Each factory returns an `Element` that supports the same layout, style, animation and event methods.

The Rust API also has controls outside the original registry. See [Workbench](workbench.md) for editable tables, tree grids, charts, timelines, node graphs and document viewers. That guide also covers PDF pages, the visual designer, desktop services and saved layouts.

## Index

| Component IDs | Rust entry points | Typical use |
| --- | --- | --- |
| `base`, `containers` | `base`, `container`, `div`, `row!`, `col!` | Application background, flex, block and grid layout |
| `scroll` | `scroll`, `ScrollOptions`, `virtual_list`, `VirtualColumn` | Two axes, styled scrollbars and virtualized content |
| `resize` | `split`, `splitter` | Draggable and keyboard-adjustable panes |
| `button`, `checkbox`, `switch` | `button`, `primary`, `checkbox`, `switch` | Clicks and Boolean values |
| `slider`, `colorpicker` | `Slider`, `slider`, `range_slider`, `ColorPicker`, `color_picker` | Numeric ranges and HSV, hex and alpha controls |
| `select`, `contextmenu` | `select`, `MenuItem`, `menu`, `context_menu` | Choice lists and pop-up actions |
| `tooltip`, `overlay` | `tooltip`, `overlay`, `EventCtx::show_overlay` | Hover help, popovers and modal content |
| `titlebar`, `dragdrop` | `titlebar`, `draggable`, `Element::drop_target` | Native window requests, payloads and drop zones |
| `text` | `text`, `inline`, `selectable`, `Text`, `Span` | Shaping, styled runs, selection, links, wrap and ellipsis |
| `input`, `multilineinput`, `code_editor` | `input`, `multiline_input`, `code_editor`, `Editor` | Single and multiline input, syntax highlighting and IME |
| `markdown` | `Markdown`, `markdown`, `block_editor`, `markdown_editor` | Reading, block editing, source editor and live preview |
| `terminal` | `Terminal`, `terminal` | VT stream, scrollback, selection and optional PTY |
| `icon`, `imagecontainer` | `icon`, `image`, `Image` | SVG and decoded images |
| `dynamicimage`, `gifviewer` | `DynamicTexture`, `dynamic_image`, `Animation`, `gif` | Published frames and animated GIFs |
| `shapes`, `canvas` | `shape`, `canvas`, `Canvas2D`, `CanvasPreset` | Vector art and custom controls |
| `effects` | `Element::effect`, `Element::backdrop`, `Effect` | Isolated and background post-processing |
| `scene3d`, `shader_surface` | `scene3d`, `Scene3D`, `shader`, `ShaderSurface` | Depth-tested meshes and custom GPU passes |
| `native_surface` | `NativeSurface`, `native_surface` | Trusted native extensions |
| `aurora`, `dot_grid`, `particles`, `waves` | `aurora`, `dot_grid`, `particles`, `waves` | Animated backgrounds |
| `count_up`, `shiny_text` | `CountUp`, `count_up`, `shiny_text` | Numeric transitions and moving highlights |
| `spotlight_card`, `tilted_card` | `spotlight_card`, `tilted_card`, `tilted_image` | Pointer lighting and 3D tilt |

## Typed values

A typed control accepts the same value the application reads. In this example editing the field or changing a slider immediately updates the shared model. `ui.render` passes the active theme to controls that need one.

```rust
use scraps_ui::prelude::*;

fn settings(ui: &mut Ui) -> Element {
    let label = ui.signal("name", String::from("Main"));
    let enabled = ui.signal("enabled", true);
    let mode = ui.signal("mode", "Manual".to_owned());
    let low = ui.signal("low", 15_f32);
    let high = ui.signal("high", 75_f32);

    col![
        input(label.clone(), "Name"),
        row![checkbox(enabled.clone()), "Enabled", spacer(), switch(enabled)].gap(10.),
        select(mode, ["Manual", "Automatic"]),
        ui.render(Slider::new(low, 0., 100., 1.).range(high, 5.).ticks(6)),
        text("").bind_text(label).text_size(22.),
    ].w(360.).gap(14.).p(20.)
}
```

Use `.on_change` to act on edits and `.on_submit` for an accepted text value. Keep an explicit `.key` on editors. The text buffer belongs to the signal. Selection, composition, history and viewport state follow the mounted control. A programmatic update can replace the entire buffer. Prefer editing an existing signal to constructing another one on every frame.

## Lists and panes

```rust
use scraps_ui::prelude::*;

fn browser(ui: &mut Ui) -> Element {
    let ratio = ui.signal("panes", 0.38_f32);
    let rows = VirtualColumn::new("files", 50_000, 32.)
        .overscan(160.)
        .locate(|key| key.strip_prefix("file/")?.parse().ok())
        .element(ui, |i| {
            text(format!("File {i}")).key(format!("file/{i}")).py(6.).px(12.)
        });
    let detail = col![button("Jump to 42000").on_click(|c| c.reveal("file/42000"))]
        .center();
    split(Axis::Horizontal, ratio, rows, detail)
}
```

Give each list its own key. The initial height is an estimate. As rows come into view, the list measures them and adjusts the scroll anchor. A sparse index maps offsets to items. Use `locate` to scroll to a row before the runtime mounts it.

Increase `revision` when changes to the content invalidate the measurements. For rows of a fixed height with a paint callback and no child controls, use `virtual_list`.

## Markdown and editors

```rust
use scraps_ui::prelude::*;

fn notes(ui: &Ui, source: Signal<String>) -> scraps_ui::Result<Element> {
    block_editor(ui, source, Props::new()
        .set("key", "notes")
        .set("toc", true)
        .set("scroll", true)
        .set("virtualize", true)
        .set("frontmatter", true)
        .set("show_properties", true)
        .set("properties_editable", true))
}
```

Click a block to edit its Markdown. Press Escape to return to the rendered block. To show the source beside the preview, use `markdown_editor(ui, source, true)`.

Use `Markdown::parse` or `Markdown::with_props` to read the CommonMark tree. The document exposes headings, source ranges, search matches, tags, properties and reversible UTF-8 edits.

Call `.editor(ui, source)` on an editable document to use your app's source and resolver. Supply `.images(|url| ...)` to resolve images. Links become host requests. See [compatibility](compatibility.md) for syntax limits.

## Terminal and media

```rust
use scraps_ui::prelude::*;

let term = Terminal::new(80, 24, 2_000);
term.feed(b"\x1b[32mReady\x1b[0m\r\n");
assert!(term.contents().contains("Ready"));
let pane = term.element().flex_1();
```

- Retain the terminal in app state. `feed` accepts output and `writer` provides a cross-thread sink. Install `on_input` for a custom transport. With the `pty` feature the app can call `Terminal::spawn` using `scraps_ui::terminal::CommandBuilder`. A data file alone cannot start a process.
- Decode once with `Image::decode`, `Image::svg`, `Image::icon` or `Animation::gif`, then clone the handle. `DynamicTexture` is a `Signal<Option<Image>>`. Use it for CPU frames. For GPU-produced content see the [renderer guide](renderer.md).
- `Theme::light()` and `Theme::dark()` provide palette colors. Use `rgb(0x123456)`, `rgba(0x123456, 128)`, `oklch` or a theme color. `PartStyle` handles repeated part-level gradients, corners, shadows, borders and beams.

## Data-defined controls and extensions

```rust
use scraps_ui::prelude::*;

let mut ui = Ui::default();
let gain = ui.create("slider", Props::new()
    .set("key", "gain").set("min", 0).set("max", 100).set("value", 45))?;
ui.components.register(r#"{
  "id":"status_badge", "entry":"status_badge", "name":"Status", "version":"1",
  "props":{"message":{"type":"string","default":"Ready"}}
}"#, |ui, p| {
    Ok(text(p.string("message").to_owned())
        .bg(ui.theme().surface).rounded(8.).p(10.))
})?;
let badge = ui.create("status_badge", Props::new())?;
let panel = col![gain, badge];
# Ok::<(), scraps_ui::Error>(())
```

Register your controls once on `runtime.ui.components` before the first frame. `ui.create` returns an error for an unknown component or a declared property with the wrong type. You can add extra keys for application data. `ui.component` displays errors in the view.

`Props::has` checks for an explicit value. `Props::get` also checks defaults.

Each built-in control has a directory under [components](../components) with its ID, schema and source. To add a built-in control, create `data/component.json` and `mod.rs`. Export `build(ui: &Ui, props: &Props) -> scraps_ui::Result<Element>` with the local crate's result type. Cargo discovers these directories through [build.rs](../build.rs).
