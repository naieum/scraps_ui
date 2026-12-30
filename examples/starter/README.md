# scrapsUI starter

This directory is an independent Cargo workspace. It has one direct dependency. Run these commands from `examples/starter`.

```sh
cargo run --bin counter
cargo test
cargo run --no-default-features --bin overlay -- overlay.png
```

Both applications use the same [counter component](src/lib.rs). The [desktop binary](src/main.rs) runs a native event loop. The [overlay binary](src/bin/overlay.rs) draws over an existing WebGPU scene. Its windowless build omits the desktop and PTY features. The host app submits the command buffer and can forward events through `Embedded::input`.

If you copy the starter outside the repository, replace its `scraps_ui` path dependency in `Cargo.toml` with this entry. Keep the existing `[features]` section.

```toml
[dependencies]
scraps_ui = { git = "https://github.com/naieum/scraps_ui", tag = "v0.4.0", default-features = false }
```

Use the library's [embedding guide](../../docs/embedding.md) to connect a window, scheduler and clipboard.
