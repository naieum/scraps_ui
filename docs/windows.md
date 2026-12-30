# Multiple native windows

Use `App::run_windows` once on the main thread. Open as many top-level windows as the application needs. Each window can move, resize, take keyboard focus and close independently. Closing the first window leaves the others running. The event loop returns after the last one closes.

## Try the examples

```sh
cargo run --locked --example windows
cargo run --locked --example gallery -- --page editor
cargo run --locked --example workbench --features services,pdf -- --layout target/layout.json
```

The [poster example](../examples/window_demo/mod.rs) opens settings and a live preview. Edit the title, move the sun or turn on the [night sky](images/windows-night.png). Close either window and use the other to bring it back. With a packaged gallery, run `scraps_ui_gallery --windows` on Linux or pass `--windows` to the macOS executable.

[The same two windows in Hyprland](images/omarchy-windows.png) fit side by side at 237 × 360 logical units each.

| Poster settings | Live preview |
| --- | --- |
| ![Title, sun position and night sky controls](images/windows-settings.png) | ![Daylight mountain print drawn by the preview](images/windows-preview.png) |

In the [gallery editor](../examples/gallery/pages/files.rs), use **Ctrl** on Linux and Windows, or **Command** on macOS.

| Action | How |
| --- | --- |
| Open an independent gallery | Ctrl+N or the New window button in the wide footer |
| Switch to the editor | Ctrl+5 |
| Move a document to its own window | Drag a tab vertically out of its strip, double-click the tab or press Ctrl+Shift+D. The shortcut also works in a narrow tile with a file menu. |
| Return the document to its editor | Click Dock or close the detached window. When all three documents are out, Dock all returns them together. |
| Close just the focused window | Ctrl+W or the system close control |

The [detached editor](images/detached.png) keeps the same document or terminal. Undo, redo, selection, caret position and scroll position follow a text document. Closing its original gallery leaves the detached document usable. A new gallery starts with independent buffers. The demo works with in-memory content and does not save files. For applications with multiple tab groups, use the [DockArea controller](workbench.md#docking-and-persistence).

[Workbench](../examples/desk) handles closing windows differently. Closing a floating window returns its panel to the main window. Closing the main window saves the arrangement, then closes the floating windows. On the next launch, Workbench reads the saved arrangement and opens those windows again. Your app must save the contents of each panel separately.

Drag a tab to the center of a panel to group the tabs, or to an edge to split the panel. Drag the tab outside the window to detach it. Click **Dock** to bring it back.

## Share data explicitly

This is a complete Rust app using the default Cargo features. Keep the signal outside both views to share it. A `ui.signal("name", initial)` inside a view instead belongs to that window, even if another window uses the same key.

```rust,no_run
use scraps_ui::prelude::*;

fn main() -> scraps_ui::Result<()> {
    App::run_windows(|app| {
        let title = Signal::new(String::from("Sierra Nevada"));
        let preview = title.clone();

        app.open_window(WindowOptions::new("Settings", 360, 180), move |_| {
            col![input(title.clone(), "Title").full_width()].p(24.)
        })?;
        app.open_window(WindowOptions::new("Preview", 540, 320), move |_| {
            col![text("").bind_text(preview.clone()).text_size(32.)].center()
        })?;
        Ok(())
    })
}
```

## Move an editor between windows

Keep one `EditorSession` alongside the document’s `Signal<String>`. Build the editor in the original **or** the detached view with the same pair. The signal holds the current text. The session holds the edit history and selection. When showing two simultaneous views of one file, use separate sessions if each needs an independent cursor.

```rust
use scraps_ui::prelude::*;

#[derive(Clone, Default)]
struct DocumentTab {
    text: Signal<String>,
    session: EditorSession,
}

impl DocumentTab {
    fn view(&self) -> Element {
        Editor::code(self.text.clone(), "rust")
            .element_with_session(self.session.clone())
            .key("source")
            .flex_1()
    }
}
```

Pointer capture, focus and in-progress IME composition belong to each mounted editor. The [session test](../tests/editor.rs) checks a selection containing a multi-byte character, scroll position, undo and redo across two runtimes.

## Open during an event

Existing `scraps_ui::run` and `App::run` applications use the same host. Use `ctx.open_window(...)` for a fresh sibling. Use a stable key and `open_or_focus` for tools that should only appear once. Repeat requests also find a window waiting for its first frame.

```rust,no_run
use scraps_ui::prelude::*;

fn main() -> scraps_ui::Result<()> {
    scraps_ui::run("Notebook", |ui| {
        col![
            primary("New document", ui.theme()).on_click(|ctx| {
                if let Err(error) = ctx.open_window("Untitled", |ui| {
                    let draft = ui.signal("draft", String::new());
                    col![input(draft, "First line")].p(20.)
                }) {
                    eprintln!("{error}");
                }
            }),
            button("Settings").on_click(|ctx| {
                let Some(owner) = ctx.window_handle() else { return };
                if let Err(error) = owner.manager().open_or_focus(
                    "settings",
                    WindowOptions::new("Settings", 340, 180),
                    |ui| {
                        let enabled = ui.signal("enabled", true);
                        row![text("Show hints"), switch(enabled)].center().gap(12.)
                    },
                ) {
                    eprintln!("{error}");
                }
            }),
        ].center().gap(12.)
    })
}
```

`Ui::window_handle()` and `EventCtx::window_handle()` are optional. In headless and [embedded runtimes](embedding.md), the caller owns any native windows. To use several windows in an existing winit loop, keep a separate `WindowInput`, `Runtime` and `WindowRenderer` per native ID. Use `WindowRenderer::attach_with_gpu` when a compatible device already exists.

## Closing and reopening

Use `open_runtime` to set a custom theme, shortcuts or a close handler before the first frame. Use `Runtime::shortcut_once` for window commands so holding a key cannot create several windows. The third argument to shortcut handlers indicates whether a text editor has focus. A consumed `Request::Close` keeps the window open whether the request came from the title bar, `WindowHandle::close` or `WindowManager::close_all`.

```rust,no_run
use scraps_ui::prelude::*;

fn main() -> scraps_ui::Result<()> {
    App::run_windows(|app| {
        let mut rt = Runtime::new(Theme::dark(), |ui| {
            let confirm = ui.signal("confirm", false);
            if confirm.get() {
                let cancel = confirm.clone();
                col![
                    text("Discard the draft?"),
                    primary("Discard", ui.theme()).on_click(|ctx| ctx.request(Request::Close)),
                    button("Keep editing").on_click(move |_| cancel.set(false)),
                ].center().gap(12.)
            } else {
                let draft = ui.signal("draft", String::new());
                col![input(draft, "Type a draft, then close this window")].p(24.)
            }
        });
        rt.on_request(|ui, request| {
            if !matches!(request, Request::Close) {
                return false;
            }
            let confirm = ui.signal("confirm", false);
            if !confirm.peek() && !ui.signal("draft", String::new()).peek().is_empty() {
                confirm.set(true);
                return true;
            }
            false
        });
        let editor = app.open_runtime("Draft", rt)?;
        editor.on_closed(|info| {
            println!("Last windowed bounds {:?}", info.placement);
        });
        Ok(())
    })
}
```

- Handles are cloneable UI-thread references. Dropping a handle leaves its window open. `app.windows()` and `app.get(key)` include accepted opens. These reads, `handle.info()` and `handle.is_open()` subscribe the current view to changes.
- `handle.new_window_options("Preview", 480, 360)` carries the app ID, window class, initial icon, display backend, vsync and developer tool settings into a new window. It starts with independent window bounds. Detached `DockArea` panels use these defaults.
- `handle.update` queues a runtime change. `with_window` runs a native operation on the event thread. `after_frame` requests a presentation and runs once after a successful frame. The event loop skips queued work for closed handles. A reopened window has a fresh ID.
- `on_closed` receives the last `WindowInfo` after removal. It can open a replacement, including when the last window closes. Save `info.placement` with Serde and apply it with `WindowOptions::with_placement` on a later launch. The library writes no session files on its own.
- An invalid size, empty singleton key or conflicting Linux backend produces an immediate error. Native creation and rendering run on the event loop. If a window fails, its handle closes, the other windows keep running and `run_windows` returns the first such error on exit.

## Renderer and platform behavior

There is one event loop and one clipboard connection. Each window has its own rendering surface, attachments, text and glyph caches, runtime, animation clock, pointer capture, keyboard focus, IME and inspector. The desktop host reuses the first GPU device and pipeline cache for compatible surfaces. It requests another device if a surface requires one. Dirty windows redraw in response to inputs, signals or deadlines. An idle window can stay asleep while its neighbor animates.

All windows in an application use the same Linux display protocol. On Wayland the compositor controls global placement, focus, raising and stacking. A focus request can become an attention request. Give each application a stable ID and support resizing into narrow tiles. See [Arch and Omarchy](arch.md).

Version 0.2 adds `WindowOptions::maximized`. An exhaustive 0.1 struct literal needs that field or `..WindowOptions::default()`. Existing constructor-based code continues to work.
