# Embed scrapsUI in a Rust host

Use the crate directly. There are three useful boundaries.

| Host already owns | scrapsUI side |
| --- | --- |
| An event loop | `Runtime` plus `WindowInput`. Use `WindowRenderer::attach` to create the first surface and `WindowRenderer::attach_with_gpu` to share the device with additional windows. |
| A wgpu 30 device and frame encoder | `Gpu::from_device`, `Renderer::new`, `Embedded::new` and `encode_overlay` |
| A file export or test runner | `Embedded::offscreen` and `save` or `render_at` |

For a framework-owned event loop, see [multiple native windows](windows.md). If you already own the event loop, keep one runtime, input translator and surface per native window ID. Pass a reference to `first.renderer.gpu` when attaching another compatible surface. Close and drop each window independently. The embedding API leaves event routing and exit policy to the host.

## Draw into a scene

Use the crate's `wgpu` re-export or the same major version in the host. Clone the handles from one instance, adapter, device and queue. Handles from a different device cannot share GPU resources. Create the renderer once, outside the frame loop.

```rust
use scraps_ui::{Gpu, Renderer, Result, prelude::*, wgpu};

fn attach(instance: &wgpu::Instance, adapter: &wgpu::Adapter,
          device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Embedded> {
    let gpu = Gpu::from_device(
        instance.clone(), adapter.clone(), device.clone(), queue.clone(),
    );
    let runtime = Runtime::new(Theme::dark(), |ui| {
        // Keep the root transparent to show your scene around this panel.
        col![text("Inspector").bg(ui.theme().surface).rounded(8.).p(12.)]
            .items_start().p(16.)
    });
    Embedded::new(runtime, Renderer::new(gpu)?)
}

fn draw_overlay(ui: &mut Embedded, scale: f32, now: f64,
                encoder: &mut wgpu::CommandEncoder, destination: &wgpu::TextureView,
                format: wgpu::TextureFormat) -> Result<()> {
    ui.scale = scale;
    ui.encode_overlay(encoder, destination, format, now)?;
    Ok(())
}
```

1. Render your scene first. End its render pass. If you use MSAA, resolve to a single-sample color view.
2. Pass the full base-level 2D view with `RENDER_ATTACHMENT` usage and the actual view format. The compositor loads the existing color and blends the UI over it. The shader accounts for sRGB attachments.
3. Submit the finished encoder through the same queue, then present using your existing surface code. Submit before recording another frame with this UI renderer. The renderer reuses instance and mask buffers.
4. Keep `scale` equal to physical pixels per logical unit. Pass absolute, monotonic seconds from one clock. On minimize, skip zero-sized frames. The internal target follows the destination size.

[The complete overlay example](../examples/starter/src/bin/overlay.rs) draws a scene and the same counter used by the native window. It submits once. A final readback saves the image for inspection.

```bash
cargo run --manifest-path examples/starter/Cargo.toml --no-default-features --bin overlay -- overlay.png
```

`Embedded::encode_at` records into the host encoder and returns an RGBA8 target that you can sample later in that encoder. Set `ui.clear = Some(Color::TRANSPARENT)` for a transparent texture. Its storage can be overwritten on the next frame. If you need two independently retained frames, copy it or use another destination. `texture_at` handles submission for you.

## Input and scheduling

Use `WindowInput::default()` once per winit window. Inside `ApplicationHandler::window_event`, call `input.handle(&mut ui.runtime, &event, window.scale_factor(), now)`. It handles physical-to-logical conversion, keyboard modifiers, text composition, mouse, wheel, dropped files and a primary touch. Its result indicates whether the UI consumed input and whether to request a frame.

Reserve consumed input for the UI. Continue forwarding pointer releases, focus changes and IME events even if the cursor leaves a control. Handle window close, resize, redraw and surface errors in your own loop.

Without winit, send `Input` values to `Runtime::handle_at` directly. Use logical pointer and wheel coordinates. For keyboard input, send the key first and use `runtime.key_handled()` before injecting printable text from that key. A composition uses `Input::Preedit` followed by `Input::Commit`. Send `Input::Focused(false)` on focus loss so pressed state and capture clear.

```rust
use scraps_ui::prelude::*;

let flag = Signal::new(false);
let button_flag = flag.clone();
let mut rt = Runtime::new(Theme::dark(), move |_| {
    col![checkbox(button_flag.clone()).key("enabled")].center()
});
rt.frame(vec2(320., 200.), 1., 0.)?;
let center = rt.bounds("enabled").unwrap().center();
rt.handle_at(Input::Pointer(center), 0.01);
assert!(rt.wants_pointer_input());
rt.handle_at(Input::Mouse(Button::Primary, true), 0.02);
rt.handle_at(Input::Mouse(Button::Primary, false), 0.03);
assert!(flag.get());
# Ok::<(), scraps_ui::Error>(())
```

- Drain `runtime.requests()` after input and frames. Honor `Copy` and `Paste` through your clipboard service, supplying `Input::Paste` for the result. Route window, cursor, link and application messages according to host policy. `runtime.on_request` can consume selected messages before they reach the host.
- Use `runtime.wants_keyboard_input()` and `runtime.wants_pointer_input()` for input routing. For a native IME, update the window's IME state and cursor rectangle. [The desktop host](../src/app.rs) shows the full translation.
- Honor `runtime.needs_frame(now)` and `runtime.next_frame()`, which uses the same absolute clock. Use `set_waker` with an `Arc<dyn Fn() + Send + Sync>` that sends an event into the loop when a signal changes on a worker. Keep rendering on the owner thread.
- To use the built-in window renderer from your own application handler, call `WindowRenderer::attach` with an `Arc<Window>` in `resumed` and `draw(&mut runtime, now)` on redraw. Skip this adapter when you already own the window's surface.

## Export a PNG

```rust,no_run
use scraps_ui::prelude::*;

let mut app = Embedded::offscreen(Theme::light(), |ui| {
    col![primary("Export", ui.theme())].center()
})?;
app.scale = 2.;
app.save(800, 500, 0., "export.png")?;
# Ok::<(), scraps_ui::Error>(())
```

This renders a 400 × 250 logical view to 800 × 500 physical pixels. `render_at` returns tightly packed, top-down premultiplied RGBA8. `save` converts to straight alpha for image files. Readback waits for the GPU. For live display use a view on the GPU to avoid that wait.

## Native extensions

A Rust-only custom pass can implement `gpu::GpuSurface`. A trusted existing native plugin can use [the surface ABI](../include/bamboo/native/native_surface_c.h). `unsafe NativeSurface::load` opens a library and `unsafe NativeSurface::linked` accepts a linked query function.

Read the safety contracts on both functions. Use the matching ABI version, pointers and lifetimes. Keep callbacks valid until the instance and any producer work have stopped. Never load a binary path supplied by untrusted document data.

```rust
use scraps_ui::{Result, native::{Config, NativeSurface}};

/// # Safety
/// The library must be trusted and implement the bundled ABI.
unsafe fn mount(path: &std::path::Path) -> Result<NativeSurface> {
    // SAFETY: the caller supplies the trusted matching library.
    unsafe { NativeSurface::load(path, Config::default()) }
}
```

The four modes are pixels, primitives, GPU commands and shared textures. Check `metadata()`, `mode()` and `last_error()`. Platform import details are in [compatibility](compatibility.md). A shared frame can use a host-provided importer or pixel fallback. [The gallery equalizer](../examples/gallery/pages/equalizer.rs) shows a statically linked Rust producer.

For a C caller, build `cargo build -p scraps_ui_ffi` and use [embedded_c.h](../include/bamboo/embedded_c.h). [The C test](../ffi/tests/embedded.c) shows ownership transfer of elements, stride and destruction. The wrapper is a separate workspace package. It has a small element API and a synchronous readback path.

The optional extensions in [embedded_rust.h](../include/bamboo/embedded_rust.h) let C and C++ hosts load documents, exchange state and send input. See [the C and C++ guide](hosts.md) for a runnable example. Rust hosts get the full API from `scraps_ui` directly.
