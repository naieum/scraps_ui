# Building Rust views

A view receives a `Ui` and returns an owned `Element` tree. The desktop loop accepts a function or closure of type `FnMut(&mut Ui) -> Element + 'static`. `Runtime` mounts that tree, matches retained nodes on subsequent builds, and owns each node's layout, scroll offset, input state and paint data. The host and renderer live on the event loop thread.

## A reusable component

```rust
use scraps_ui::prelude::*;

struct Volume {
    gain: Signal<f32>,
    muted: Signal<bool>,
}

impl Component for Volume {
    fn render(self, ui: &Ui) -> Element {
        let gain = self.gain.clone();
        let mute = self.muted.clone();
        let theme = ui.theme();
        col![
            row!["Volume", spacer(), text("").bind_text(self.gain)]
                .items_center(),
            ui.render(Slider::new(gain.clone(), 0., 100., 1.).ticks(5)),
            row![
                switch(self.muted),
                "Mute",
                spacer(),
                primary("Reset", theme).on_click(move |_| {
                    gain.set(50.);
                    mute.set(false);
                }),
            ].gap(10.).items_center(),
        ]
        .gap(16.).p(20.).w(320.).rounded(14.).bg(theme.surface)
    }
}

fn view(ui: &mut Ui) -> Element {
    let volume = Volume {
        gain: ui.signal("player/gain", 50_f32),
        muted: ui.signal("player/muted", false),
    };
    col![ui.render(volume)].center()
}
```

Run the view with `scraps_ui::run("Mixer", view)` or pass it to `Runtime::new(Theme::dark(), view)`. [The starter](../examples/starter/src/lib.rs) shows another component with a headless test. For a small view use plain functions. Components are useful when a struct owns data, callback handles or a group of related controls.

## State and invalidation

Keep business state in the app. Pass signals to children and clone the handle into `move` closures. `Signal::new(value)` creates a cell and `ui.signal("name", initial)` returns the same cell on later builds. One name identifies one type. The initial value is only used on first access. For expensive initialization use `ui.state().get_or_init("name", || value)`.

| Where a tracked read occurs | What a change schedules |
| --- | --- |
| View function, including a child that calls `get` | Rebuild and reconcile the tree |
| `.bind`, `.bind_text`, `.bind_bg` and other typed bindings | Rerun dependent node bindings. Layout happens for geometry or intrinsic size changes. |
| `.paint` or `.paint_above` | Record the display list again |
| `.motion` | Update animation state and layout or repaint as needed |
| `peek` or `scraps_ui::untracked` | No dependency for that read |

`get` clones the value. Use `with` for a borrowed read. `set` skips equal values. `update` modifies in place and notifies, and `replace` returns the old value.

Each borrowed read or update holds a lock. Finish the closure before reading or writing the same cell again.

A signal is usable from worker threads when its value is thread-safe. The desktop host wakes the loop on writes. Hosts that supply their own event loop should call `Runtime::set_waker`.

```rust
use scraps_ui::prelude::*;

let count = Signal::new(0_u32);
let display = count.clone();
let mut rt = Runtime::new(Theme::dark(), move |_| {
    text("").key("value").size(90., 40.).bind_text(display.clone())
});
let size = vec2(400., 200.);
assert!(rt.frame(size, 1., 0.)?);
assert!(!rt.frame(size, 1., 0.01)?);
count.set(1);
assert!(rt.frame(size, 1., 0.02)?);
assert_eq!(rt.stats.bindings, 1);
assert!(!rt.stats.built);
# Ok::<(), scraps_ui::Error>(())
```

`Runtime::request_build`, `request_layout` and `request_paint` are explicit invalidation methods for changes outside the signal system. Keep the default `UpdateMode::Automatic` for normal applications.

## Layout and identity

- `row![]` and `col![]` expand to `row()` and `col()` with successive children. Use `.children(iter)` for lists and `.child_if(condition, || ...)` for conditional elements.
- Dimensions are logical pixels. `pct(100.)` means the full available dimension. Use `.flex_1()` for a flexible child that can shrink, `.shrink(0.)` to keep a fixed control's size, and `.min_w(0.)` on flexible text containers. `.gap` separates children and `.p` adds padding.
- `.grid_cols(3)`, `.grid_rows(2)` and `.grid_span(2, 1)` are grid helpers. `.style(|s| ...)` exposes the Taffy style directly. Use `scraps_ui::taffy` for its types. Use `.absolute().at(x, y)` for positioned children, `.clip()` to constrain descendant painting and hit testing, and `.z_index` to control order.
- Give interactive or reorderable rows a stable, globally unique `.key` based on a record ID. An unkeyed node follows its position. Keys let focus, local state and scroll offsets follow moves between parents. A repeated explicit key is an error. `.label` supplies a readable inspector name.
- `Ui::state` stores values in the runtime. `EventCtx::state` and `PaintCtx::state` store values on a mounted node. Use the runtime for values that must survive unmounts or list virtualization.

## Dispatch and host actions

Events bubble through ancestors. Use `ctx.stop()` to consume one, `ctx.focus(key)` or `ctx.blur()` to move focus, and `ctx.change(value)` to emit a typed control change. Handlers have access to the node's local pointer coordinates. A `Runtime::shortcut` gets the logical key, modifiers, repeat flag and outgoing requests. It returns true to consume the key.

```rust
use scraps_ui::prelude::*;

let mut rt = Runtime::new(Theme::dark(), |ui| {
    primary("Save", ui.theme())
        .key("save")
        .on_click(|c| c.request(Request::Custom("save".to_owned())))
});
let saved = Signal::new(false);
let flag = saved.clone();
rt.on_request(move |_, request| match request {
    Request::Custom(name) if name == "save" => { flag.set(true); true }
    _ => false,
});
rt.frame(vec2(400., 240.), 1., 0.)?;
assert!(rt.click_key("save"));
let _remaining = rt.requests();
assert!(saved.peek());
# Ok::<(), scraps_ui::Error>(())
```

The host drains requests with `Runtime::requests()`. The desktop host handles window and clipboard requests. Handle `OpenLink` and `Custom` in your app. Your app decides which links to open and which actions to run.

## Moving a C++ view to Rust

| Upstream concept | Rust application code |
| --- | --- |
| CMake library and native window runner | `scraps_ui` Cargo dependency and `App::run` |
| View builder taking a mutable UI context | A function, closure or typed `Component` |
| State entry and signal binding | `ui.signal`, cloned `Signal<T>`, `.bind_*` |
| Layout chain or custom style | Element builders and Taffy styles |
| Manifest component name and props | Typed controls or `ui.create(id, props)?` |
| Native renderer in a host application | `Gpu::from_device` and `Embedded::encode_overlay` |
| Extension with a native ABI | `NativeSurface` and the bundled C headers |

The Rust API does not require an FFI boundary. An existing C++ view still needs translating. [Components](components.md) covers all built-in names and [embedding](embedding.md) covers host-owned rendering.
