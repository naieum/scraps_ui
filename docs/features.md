# Cargo features

Cargo enables `desktop`, `pty` and `baked-atlas` by default. For a window with no terminal support, start with `desktop` alone.

```toml
[dependencies]
scraps_ui = { git = "https://github.com/naieum/scraps_ui", tag = "v0.4.0", default-features = false, features = ["desktop"] }
```

For a renderer without a window, omit `features = ["desktop"]` from that entry. The runtime, layout engine, text renderer, components and terminal emulator still work. You can [draw into a host texture or export a PNG](embedding.md).

## Available features

| Feature | Default | What it enables |
| --- | --- | --- |
| `desktop` | Yes | Native windows, `winit` input, AccessKit and the clipboard |
| `pty` | Yes | Starting processes in a pseudoterminal |
| `baked-atlas` | Yes | Precomputed masks for common Inter glyphs. The renderer draws other glyphs on demand. |
| `services` | No | File and message dialogs, tray icons and notifications. Enables `desktop`. |
| `pdf` | No | PDF reading and page rendering, including offscreen rendering |
| `ibus` | No | Direct IBus input over D-Bus on Unix |
| `spirv` | No | Validation and loading of SPIR-V shaders and pipelines |
| `baked-spirv` | No | Compiling the built-in UI, filter and presentation shaders to SPIR-V during the build. Enables `spirv`. |

To add PDF and desktop services to a project that already uses the default features, use this dependency.

```toml
[dependencies]
scraps_ui = { git = "https://github.com/naieum/scraps_ui", tag = "v0.4.0", features = ["pdf", "services"] }
```

Run `cargo tree -e features -i scraps_ui` in your app to see which dependencies enable each feature.

## Use matching types

scrapsUI re-exports `wgpu` 30 and `glam`. With `desktop` it also re-exports `winit`. Use `scraps_ui::wgpu` for device handles if your app already has a render loop. Cargo can resolve two major versions of `wgpu` in one app, but their device types differ.

## Optional workspace packages

A dependency on `scraps_ui` builds the Rust library. Build the [`scraps_ui` development tools](tools.md) and [`scraps_ui_ffi` for C and C++ hosts](hosts.md) separately if you need them. You do not need the original C++ project to build a Rust app.
