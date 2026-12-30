# Renderer and animation

scrapsUI records its own display list and builds GPU batches with Rust and WGSL. `wgpu` supplies the device, validation, command encoders and native backend. There is no HTML layout engine or browser in the rendering path.

## One frame

1. `Runtime::frame` reconciles a view when structure or tracked reads change. Otherwise it applies changed bindings and motion. Taffy computes layout for dirty branches.
2. Positioning resolves nested offsets, scrolling, transforms and clips. Painting writes ordered commands to `Runtime::canvas`. `Runtime::stats` reports the work done. Unchanged automatic frames can return immediately.
3. `Renderer::encode` resolves images and glyph masks and creates instances, clip data and ordered draw batches. Rectangles, per-corner borders, shadows, gradients, glyphs and images use [the UI shader](../shaders/ui.wgsl). Analytic edge coverage supplies antialiasing. A texture change, isolated layer or custom GPU operation can split the batch.
4. A `Target` stores premultiplied RGBA8. `Renderer::render` submits a frame. `Renderer::present` replaces a destination, and `Renderer::composite` blends over its existing color. For a host-managed sequence see [embedding](embedding.md).

The default text stack uses cosmic-text for shaping and layout, with Swash glyph rasterization. scrapsUI includes Inter and Lilex. `TextSystem::new(false)` avoids platform font discovery for repeatable tests. Use system fonts when a language needs extra glyph coverage.

`baked-atlas` supplies Inter coverage masks at common sizes and weights. Other glyphs and subpixel positions use the dynamic atlas. `cargo run --example bake_atlas -- --check` checks the committed masks.

## Draw a custom control

The canvas uses logical coordinates. `c.bounds` starts at the node's local origin, `c.content` accounts for padding, and `c.interaction.pointer` is local to the control. The runtime applies parent transforms. `.paint` runs under children, `.paint_above` over them.

```rust
use scraps_ui::prelude::*;

fn meter(value: Signal<f32>) -> Element {
    canvas(move |c| {
        let level = value.get().clamp(0., 1.);
        let r = c.bounds.inset(3.);
        c.canvas.rect(r, 6., c.theme.surface);
        if level > 0. {
            c.canvas.rect(Rect::new(r.x, r.y, r.w * level, r.h),
                          6., c.theme.primary);
        }
    }).size(240., 22.)
}
```

Use `Canvas2D::scope` to isolate transforms, alpha and clips. Paths include rounded rectangles, ellipses and polygons. The canvas also supports arcs, polylines, cubics, regular polygons, images, rich text and recorded sublists. Use `c.animate(hz)` for continuous movement or `c.repaint_after(seconds)` for a single deadline. Reading a `Signal` inside a paint closure schedules paint when the value changes. Reading nonreactive state like a `Cell` requires your own invalidation.

## Motion

```rust
use scraps_ui::{animation::Driver, prelude::*};

let button = button("Next").animate("button/feedback/hover_nudge")?;
let progress = Signal::new(0.5_f32);
let clip = Clip::named("button/feedback/hover_nudge")?;
let preview = text("Scrub").play(Playback::new(clip)
    .driver(Driver::Manual(progress.clone())));
let row = row![button, preview, slider(progress, 0., 1., 0.01)].gap(12.);
# Ok::<(), scraps_ui::Error>(())
```

`Clip::named` resolves the ID **inside** an animation manifest. `Clip::parse` accepts custom JSON. Presets include legacy numeric channels and CSS-style keyframes.

`Playback` supports clock, hover, press, click, toggle, state and manual progress. Keep its `control` signal to pause, seek, cancel or restart. `Transition` interpolates a CSS property toward a signal target.

Clip delays, durations and seeks are in milliseconds. Runtime and shader clocks are in seconds. `.motion` is available for a custom per-element transform.

## Shader surfaces

```rust
use scraps_ui::{shader::{HEADER, Preset}, prelude::*};
use std::rc::Rc;

let code = r#"
@fragment fn fs_main(v: Varyings) -> @location(0) vec4f {
    let phase = 0.5 + 0.5 * sin(u.time + 8.0 * v.uv.x);
    return vec4f(0.12, 0.4 + 0.3 * phase, 0.85, 1.0);
}"#;
let preset = Preset::parse(r#"{
    "id":"pulse","schema":1,"paint_hz":30,"alpha_mode":"opaque"
}"#, format!("{HEADER}\n{code}"))?;
let surface = Rc::new(ShaderSurface::new(preset)?);
let control = shader_surface(surface).size(440., 260.).rounded(12.);
# Ok::<(), scraps_ui::Error>(())
```

`Preset::parse` takes the complete WGSL source. [The supplied header](../shaders/surface_header.wgsl) defines the vertex shader, `Varyings`, `u`, a sampled image and a sampler. Attach your fragment entry point as above. Use `set_params(theme, &json)` to pack declared uniforms, `set_texture` for a source image, and `reset_state` to clear simulation history. Avoid constructing a new surface on every view rebuild. Keep an `Rc<ShaderSurface>` in app state.

The surface manifest supports up to four persistent state textures and eight passes. A pass reads the previous texture and writes into a different target. The [shader tests](../src/shader/mod.rs) include state feedback and pause/resume cases. See the gallery's [Tidal Bloom manifest](../examples/gallery/assets/tide.json), [fragment code](../examples/gallery/assets/tide.wgsl) and [Rust controller](../examples/gallery/studio.rs) for interaction and dynamic parameters.

## Effects and 3D

```rust
use scraps_ui::prelude::*;

let scene = scene3d(Scene3D::named("demo_cube")?).size(520., 320.);
let lit = scene.effect(Effect::named("bloom")?);
let frosted = div().size(240., 80.).rounded(14.)
    .backdrop(Effect::blur(9.)).child("Background blur");
# Ok::<(), scraps_ui::Error>(())
```

Effects on a widget isolate its content. Backdrop effects sample the scene behind it. Both may require extra render targets and passes. The `bloom`, `crt` and `dither` presets use [effect manifests](../shaders/effects). `Effect::from_manifest` takes an explicit shader resolver.

The 3D renderer has its own camera, depth target, lighting, meshes, OBJ import, transforms, instanced draws and custom materials. The build script embeds the [scene presets](../scenes).

For a custom pass, implement `scraps_ui::gpu::GpuSurface::render`. The supplied `SurfaceFrame` borrows the renderer's GPU, command encoder and a target. End all passes before returning. Pass the same `Rc` to `Canvas::surface` each frame.

Returning `Some(revision)` lets the renderer reuse a surface until its size, identity or revision changes. Return `None` for continuously changing content. Schedule updates on the host separately.

## Diagnostics and limits

- `SCRAPS_UI_BENCH=1` logs the first desktop presentation and frame counters. `Runtime::stats` includes node, layout, binding, measure and display list counts. `Renderer::stats` reports instances, draws, passes, glyph and image uploads, rendered surfaces and recoveries.
- `WGPU_BACKEND=vulkan` selects Vulkan on Linux. `WGPU_ADAPTER_NAME` filters compatible adapters by a case-insensitive name fragment. The wgpu power preference parser reads `WGPU_POWER_PREF`. An explicitly requested adapter must be available.
- `SCRAPS_UI_GPU_LIMITS` accepts a path to a JSON file. Example content is `{"max_offscreen_dimension":4096,"pipeline_cache_entries":128}`. Unknown fields and invalid limits are errors. These budgets apply to scrapsUI allocations and still respect hardware limits.
- `Renderer::new` and `Renderer::headless` return errors for invalid shaders. The desktop renderer enables recovery for failed custom resources. Check `diagnostics()` and the inspector if a fallback appears. `Gpu::shader_diagnostics` exposes shader compiler messages.
- A bounded cache reuses successful pipelines and records failures. Persisting a native driver cache is optional and device-specific. Only restore trusted, private bytes created by the same compatible driver, as required by the unsafe API. WGSL is the default. The optional `baked-spirv` build uses Naga to compile the built-in UI, presentation and filter WGSL into validated SPIR-V.

The benchmark includes both CPU-only updates and a GPU completion wait. See [testing](testing.md) for the protocol.
