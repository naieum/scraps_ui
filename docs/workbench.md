# Workbench

The [Workbench example](../examples/desk) is a Rust application built from the public scrapsUI API. It connects a chart to an editable tree grid and lets you arrange nine panels across native windows. All readings are sample data.

![The Rainfall, Records and Field notes panels in Workbench](images/workbench.png)

## Run it

Run this command from the repository root.

```sh
cargo run --locked --example workbench --features services,pdf -- --layout target/layout.json
```

In the packaged gallery, click the logo or press Ctrl+7 (Command+7 on macOS) to open Workbench at any window size. Wide windows also have a **Workbench** footer button. On Linux you can launch `scraps_ui_gallery --workbench`. The regular gallery also accepts `--workbench` followed by the standalone example's flags.

| Try this | What to look for |
| --- | --- |
| Double-click **Jan** in the **2026** column, type a reading and press Enter | The chart highlights January and uses the new value. |
| Double-click **Records** on its tab strip and edit another cell | The grid now has its own native window. The same chart still updates. |
| Drag **Flow** to the right edge of the chart | A highlight previews the new split. Drag the divider to resize it. Drop onto a tab to reorder. |
| Close the main window with **Records** still detached and repeat the command | The grid reopens in a separate window. Use **Dock** or close that window to return it. The sample resets data on launch. The layout file only stores arrangement and bounds. |
| Select **Tools** then **Focus** beside **Designer** | The designer gets the whole workspace. Use **All panels** or Escape to return. |
| Select **العربية** in **Field notes** | The note changes language and direction. The rest of the workspace keeps its layout. |

**Panels** opens any panel, including one hidden by its tab menu. Use Ctrl+1 through Ctrl+9 in menu order, or Command on macOS. The **Layout** menu can return all panels to one tab strip. Small windows start in this arrangement. A supplied layout file takes precedence.

The default example runs without the optional features. `pdf` adds the native page renderer and `services` adds file and message dialogs, notifications and the tray menu. Workbench sends a notification only when you press its test button.
 **File** includes design, theme and layout import and export. Choose **Save layout as…** or supply `--layout` to enable layout saving on close. Missing directories and unreadable or invalid files report errors.

## Add it to your Rust app

Add the library to `Cargo.toml`. These [Cargo features](features.md) enable the file dialogs, notifications, tray and PDF reader.

```toml
[dependencies]
scraps_ui = { git = "https://github.com/naieum/scraps_ui", tag = "v0.4.0", features = ["services", "pdf"] }
```

Build controllers once and clone handles into the view. A tab can disappear from one runtime and reappear in another. Keep long-lived values in the controller, outside per-window `Ui::signal` slots. Use `EditorSession` for an editor whose undo history and selection need to move too.

### Docking and persistence

```rust,no_run
use scraps_ui::prelude::*;
use std::path::PathBuf;

fn main() -> scraps_ui::Result<()> {
    App::run_windows(|app| {
        let path = PathBuf::from("workspace.json");
        let dock = DockArea::new("project", [
            ("edit", "Editor"), ("preview", "Preview"), ("log", "Log"),
        ])?;
        if path.try_exists()? {
            dock.restore(&path)?;
        } else {
            dock.place("preview", "edit", DockPosition::Right, 0.4)?;
            dock.place("log", "edit", DockPosition::Bottom, 0.25)?;
        }

        let content = Signal::new("A new note".to_owned());
        let session = EditorSession::default();
        let view = dock.clone();
        let options = dock.window_options(WindowOptions::new("Notes", 1060, 720));
        let window = app.open_window(options, move |ui| {
            let value = content.clone();
            let history = session.clone();
            view.element(ui, move |_, id| match id {
                "edit" => Editor::new(value.clone(), scraps_ui::editor::Mode::Multiline)
                    .element_with_session(history.clone()).key("editor").size_full(),
                "preview" => text(value.get()).p(20.),
                _ => text("Ready").p(12.),
            })
        })?;
        window.on_closed(move |_| {
            if let Err(error) = dock.save(&path) {
                eprintln!("Could not save the workspace. {error:#}");
            }
            dock.dock_all();
        });
        Ok(())
    })
}
```

Panel IDs are stable application keys. `DockLayout` stores the active tab and tab order for each group, split axes and ratios, hidden panels, floating windows and normal placement. Loading removes retired panel IDs and adds new ones. Invalid IDs, repeated panels, invalid ratios and unsupported versions leave the current layout intact. The layout writer limits files to 2 MiB and replaces them atomically in an existing directory. Save your application data separately.

`detach` schedules a window on the next view build. `window(id)` returns its handle. `show` reveals a panel or focuses its existing window. `dock` returns a floating panel near its previous neighbor.

`focused_element` lets a host expand one docked panel temporarily while floating windows stay live. In a custom host, build each detached surface with `floating_element` and route its input and rendering separately. Wayland delegates window positions to the compositor.

Use the tab menu for split, move, hide and detach operations. Arrow keys change tabs, Shift+Left or Shift+Right moves one, and Down or F10 opens the menu. Dragging outside the window detaches a tab. Use **Dock** to move it back across native windows. See [window ownership and shutdown](windows.md) for other lifetime policies.

### Tables and tree grids

```rust
use scraps_ui::prelude::*;

let grid = DataGrid::new("readings", [
    GridColumn::new("Month", 160.),
    GridColumn::new("Rainfall", 110.).numeric().editable(),
], [
    GridRow::new("q1", ["Quarter 1", "120"]).children([
        GridRow::new("jan", ["January", "52"]),
        GridRow::new("feb", ["February", "68"]),
    ])
])?;
grid.freeze_columns(1);
grid.set_expanded("q1", true)?;
grid.sort_by(1, GridSort::Descending)?;
grid.on_edit(|change| println!("{} became {}", change.old, change.new));
grid.set_cell("jan", 1, "64")?;
let view = grid.element(&Ui::default());
# Ok::<(), scraps_ui::Error>(())
```

Rows have unique keys and exactly one string per column. Add children to make a tree. Filtering retains ancestors of matching rows. Sorting orders siblings and preserves parentage. The grid mounts the visible rows and a small margin. When the other cells need more space, the grid unfreezes columns.

Double-click an editable cell or use F2. Enter commits, Escape cancels, and invalid numeric input stays in the editor. Use Shift for a range and Ctrl or Command to toggle rows. Copy writes tab-separated rows.

Column headers sort and their dividers resize with the pointer or arrow keys. `on_edit` receives the stable cell address, old text and new text. Keep application storage in that callback or use `cell` and `selected_tsv`.

Use `GridRow::read_only()` on a group or calculated row. It leaves its children editable. A `validate_edit` callback can reject a proposed change and explain the problem in the editor. The callback can read the grid. Make any follow-up writes in `on_edit`, after the commit.

### Screen readers

Desktop windows use AccessKit. The platform adapter requests a tree on activation, then receives focus, state, text and geometry updates. Give icon buttons and fields names that make sense when spoken without the surrounding text. For a custom control, set its role and keep the exposed state in sync with its input handler.

```rust
use scraps_ui::prelude::*;

let enabled = Signal::new(true);
let toggle = enabled.clone();
let button = text(if enabled.get() { "On" } else { "Off" })
    .key("recording")
    .role(Role::Switch)
    .label("Record rainfall")
    .checked(enabled)
    .on_click(move |_| toggle.update(|v| *v = !*v));
```

`Element::accessible` exposes the AccessKit node. Use `Event::Access` for numeric changes, value replacement, selection and expansion. Click and focus actions use existing input handlers. Multiline inputs map between UTF-8 offsets in the model and grapheme boundaries in the visual lines. An embedded Rust host can publish `Runtime::accessibility_tree` and forward requests to `Runtime::accessibility_action`. A host drawing only an image needs to supply the platform bridge.

### Native desktop services

Enable `services` in Cargo. The window owns the chooser, message dialog and tray. A dialog callback runs on the UI thread. Closing the window drops outstanding callbacks. Cancelling a chooser returns `None`. Choosing a save path leaves the write to your application.

```rust,no_run
# #[cfg(feature = "services")]
# {
use scraps_ui::prelude::*;

fn open_notes(window: &WindowHandle, selected: Signal<Option<std::path::PathBuf>>) {
    let dialog = FileDialog::new().add_filter("Field notes", &["txt", "md"]);
    window.file_dialog(FileAction::Open, dialog, move |files| {
        if let Some(path) = files.and_then(|mut v| v.pop()) {
            selected.set(Some(path));
        }
    });
}
# }
```

`WindowHandle::set_tray` takes a `TrayMenu` and a handler for stable command IDs. The returned `Signal<TrayStatus>` tracks installation and removal. Use `clear_tray` to remove the icon early.

`notify` submits a message to the OS. Actual delivery depends on permissions and desktop settings.

On Linux, file dialogs use the desktop portal with a Zenity fallback. Install Zenity for message dialogs. Tray menus use StatusNotifierItem, which needs a watcher and a panel configured to show tray items. See [the service callbacks](../examples/desk/services.rs).

### Visual designer and themes

In **Designer**, select a preview item or layer. Use **+ Add** to create a child. Drag layers to rearrange them. Use **Inspect** to change properties, **Theme** to edit colors, and **Test** to interact with the result.

The preview keeps its own state. It blocks click actions that copy text, send messages, change the theme or open external links. Use trusted view definitions.

![Workbench editing a view with the live preview](images/designer.png)

```rust
use scraps_ui::prelude::*;

let view = Document::parse(r#"{
    "schema": 1,
    "root": { "key": "title", "type": "text", "props": { "value": "Report" } }
}"#)?;
let designer = Designer::new("page", view, Theme::light())?;
designer.set_style("title", "padding", Some("12px".into()))?;
designer.set_color("primary", rgb(0x146451))?;
let ui = Ui::default();
let editor = designer.element(&ui);
let project = designer.snapshot();
# Ok::<(), scraps_ui::Error>(())
```

`Design::save` keeps the theme and document together. `export_document` writes a [view file](views.md) that can run without the designer. `export_theme` writes the theme separately. Load these with `Designer::open` for a project, `Document::parse` for a view or `Designer::open_theme` for colors. Selection and undo history stay in memory.

### Reading text, changes and PDFs

```rust
use scraps_ui::prelude::*;

let intro = RichText::new("Station ").bold("Silver Creek")
    .plain("\n").italic("Last checked in June.");
let changes = DiffView::new("log", "status = dry\n", "status = wet\n");
changes.set_mode(DiffMode::Split);
let ui = Ui::default();
let panel = col![intro.element(), changes.element(&ui).flex_1()];
```

Keep the `RichText` handle to retain selection across mounts. `apply` takes a UTF-8 byte range. `DiffView` shows inline changes, original line numbers and missing final newlines. Switch between unified and split views and use the arrows to visit changes. Both views are for reading and copying.

```rust,no_run
# #[cfg(feature = "pdf")]
# {
use scraps_ui::prelude::*;

fn report(ui: &Ui) -> scraps_ui::Result<Element> {
    let document = PdfDocument::open("field-notes.pdf")?;
    let viewer = PdfViewer::new("report", document);
    viewer.go_to(0)?;
    viewer.set_zoom(1.25);
    Ok(viewer.element(ui))
}
# }
```

With `pdf`, parse a document once and retain the `PdfViewer` in app state. Pages are zero-based. The worker renders the requested page as an image and discards stale results after navigation. Files are limited to 128 MiB and each raster to 4096 pixels per side and 8 megapixels. The image contains no selectable PDF text, accessible document tree, form controls or editing tools.


### Charts, node graphs and timelines

```rust
use scraps_ui::prelude::*;

let chart = Chart::new("rain", ChartKind::Line, ["Jan", "Feb", "Mar"], [
    ChartSeries::new("Rainfall", rgb(0x087562), [50., 62., 48.]),
])?;
chart.select(Some(1))?;
let graph = NodeGraph::new("flow", [
    GraphNode::new("gauge", "Gauge", vec2(20., 20.)).outputs(["Reading"]),
    GraphNode::new("log", "Log", vec2(320., 20.)).inputs(["Sample"]),
])?;
graph.connect(GraphEdge::new("gauge", 0, "log", 0))?;
let timeline = Timeline::new("schedule", 60., [
    TimelineTrack::new("Readings", [
        TimelineClip::new("calibrate", "Calibrate", 2., 10., rgb(0x087562)),
    ]),
])?;
timeline.set_snap(0.5)?;
let ui = Ui::default();
let plot = chart.element(&ui);
let connections = graph.element(&ui);
let schedule = timeline.element(&ui);
# Ok::<(), scraps_ui::Error>(())
```

- **Chart** draws line, area and grouped bar charts with one shared numeric axis. Click a sample or use the arrow keys to inspect its values. Legend buttons toggle each series. `update` replaces a series with one value per label.
- **NodeGraph** lets you move nodes, pan the canvas, zoom and link ports. Drag an output to an input or select them in sequence. Each input accepts one source. Use Delete on a port to disconnect it and Home on the canvas to fit. `scene` returns serializable graph data. Your app determines what the connections do.
- **Timeline** uses seconds. Drag a clip to move it between tracks or drag an edge to trim. Alt+arrows moves a selected clip, Space toggles playback and the arrow keys scrub the playhead. Use `position` to drive your own preview. The timeline provides timing and editing controls. Media decoding and playback belong to your app.

### Localization and right-to-left layout

```rust
use scraps_ui::prelude::*;

let locale = Locale::new("en", "save = Save\nstation = Station { $id }")?;
locale.add("ar", "save = حفظ\nstation = المحطة { $id }")?;
let mut runtime = Runtime::new(Theme::light(), |ui| {
    row![text(ui.tr("save")), text("SC-07").direction(Direction::Ltr)]
});
runtime.set_locale(locale.clone());
locale.set_language("ar-EG")?;
assert_eq!(locale.tr("save"), "حفظ");
let mut args = FluentArgs::new();
args.set("id", 7);
let title = locale.format("station", &args)?;
# Ok::<(), scraps_ui::Error>(())
```

`Locale` uses Fluent catalogs. Lookups try the selected tag, parent languages and the fallback catalog in order. `tr` displays the key on failure. Use `format` or `Ui::format_message` to handle failures explicitly.

Set a locale on the runtime to change inherited direction throughout the view, or set `Element::direction` on a single subtree. Give code samples and fixed-order labels a local override. Supply fonts for the scripts you display. Custom canvas coordinates remain under app control.

In Workbench, `--language ar` or `--language es` selects a starting language for the field notes. Use `--panel notes` to launch that panel alone. The rest of the interface stays in English.
