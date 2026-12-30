# Build and test

Run commands from the source workspace. Use a native Rust 1.96 or newer toolchain and the checked-in lockfile. The core runtime, layout, state, editor, animation and document tests run without a window. GPU and native-device cases are opt-in.

## Routine checks

```bash
cargo fmt --all -- --check
rustfmt --edition 2024 --check components/*/mod.rs
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
cargo test --locked -p scraps_ui --no-default-features
cargo test --locked -p scraps_ui --doc --all-features
cargo test --locked --example gallery
cargo test --locked --example workbench --features pdf,services
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps --all-features
cargo run --locked --example bake_atlas -- --check
```

Cargo tests compile the Rust snippets in the public guides via [lib.rs](../src/lib.rs). The standalone [starter](../examples/starter) and [live builder](../examples/live/builder) deliberately have independent workspaces. Check both as external consumers.

```bash
cargo test --locked --manifest-path examples/starter/Cargo.toml
cargo run --locked --manifest-path examples/live/builder/Cargo.toml > target/preview.json
cargo run --locked -p scraps_ui_cli -- inspect target/preview.json
cargo test --locked --test reload -- --ignored
```

## Rendering and interaction

With a WebGPU adapter, including a compatible software Vulkan driver in CI, run

```bash
cargo test --locked -p scraps_ui --all-features --lib --test gpu --test pipeline --test catalog --test embedding -- --include-ignored --skip private_bus_roundtrip --test-threads=1
cargo run --locked --example gallery -- --capture target/gallery
cargo run --locked --example gallery -- --size 488x360 --scale 2 --capture target/tile
cargo run --locked --example gallery -- --light --size 320x280 --capture target/compact
```

The tests check pixel values, transformed clipping, hit testing, gradient borders, shader state and post-processing. They also cover error recovery, the glyph atlas, host command encoders, component factories and scene depth.

Gallery captures use fixed animation times. Rasterization, font fallback and display color management can vary across systems.

```bash
# On a desktop
cargo build --locked -p scraps_ui_cli
cargo run --locked --example gallery -- --screenshot target/window.png
cargo run --locked --manifest-path examples/starter/Cargo.toml --bin counter -- target/counter.png
# Windowless host-owned render path
cargo run --locked --manifest-path examples/starter/Cargo.toml --no-default-features --bin overlay -- target/overlay.png
```

See [Arch and Omarchy](arch.md#check-a-build) for Wayland and X11 checks. These cover display selection, Vulkan presentation and PNG output. To check live inspection, open a gallery window and press F12. Click the pick button and choose a node in the app.

## Multiple application windows

Run these from a desktop session with an available GPU. Each command opens real native windows, sends test input through the runtime and exits after the final close. The app writes GPU captures into the directory you supply.

```sh
cargo run --locked --example windows -- --verify target/window-check
cargo run --locked --example gallery -- --verify-tabs target/tab-check
```

The [settings and preview test](../examples/window_demo/check.rs) checks that both windows share the device and keep separate local state. It sends typed text to the preview without forcing a redraw. It also checks a close veto, a singleton window that reopens and a stale handle.

The [gallery test](../examples/gallery/verify.rs) needs an initial width of at least 320 logical units. It drags a tab out, edits the document, docks it again and checks the caret and undo history. It opens an independent project while the editor has focus and checks for repeats of the New window shortcut.

The test then detaches all three tabs and docks them together. Finally, it closes the original gallery while a detached editor stays open.

For an interactive check, edit the title in `cargo run --example windows` and watch the preview update without touching it. See [window behavior and shortcuts](windows.md).

## Workbench

Run the [save and restore check](../examples/desk/check.rs) in two processes. Use a disposable data directory. Both steps write captures and a layout.

```sh
cargo build --locked --example workbench --features pdf,services
target/debug/examples/workbench --verify save target/desk-check
target/debug/examples/workbench --verify restore target/desk-check
target/debug/examples/workbench --capture target/desk
target/debug/examples/workbench --size 237x360 --light --capture target/desk-tile
target/debug/examples/workbench --language ar --capture target/desk-ar
```

The first process drags the grid tab out of the window and edits January with F2. It checks that the main chart updates and saves both window positions. The second process restores the grid in a separate window. It checks that the windows share a GPU, docks the grid and checks the updated file.

A packaged binary takes the same flags after `--workbench`.

The Rust tests cover [docking](../tests/workspace.rs), [accessibility](../tests/accessibility.rs), [grid virtualization](../tests/grid.rs), [localization](../tests/localization.rs), [the visual editor](../tests/designer.rs), [document readers](../tests/readers.rs) and [chart, graph and timeline input](../tests/visuals.rs). The [example tests](../examples/desk/tests.rs) drive these together across window sizes.

On Linux, run the [desktop integration check](../scripts/test-linux-services.py) with Xvfb, xauth, a working Vulkan driver, dbus-run-session, AT-SPI, Python dbus and PyGObject.

```sh
cargo build --locked --example gallery --features services,pdf
python3 scripts/test-linux-services.py target/debug/examples/gallery
```

It uses its own X display, accessibility registry, home directory and D-Bus session. It checks window actions over AT-SPI and supplies test endpoints for the notification, tray and file chooser interfaces. It does not send alerts to your desktop. This checks the service protocols. Use an interactive screen reader and your desktop’s providers to evaluate the spoken experience and system presentation.

Set `SCRAPS_UI_TEST_DIALOG=1` with Zenity and xdotool installed to exercise the actual Linux message dialog. The test waits for it to appear on the private display, sends Return and checks the callback in the accessibility tree. For slow virtual machines increase `SCRAPS_UI_TEST_TIMEOUT` in seconds.

The Linux test also invokes **Detach Records** and **Dock** over AT-SPI. On Windows, [test-windows-access.ps1](../scripts/test-windows-access.ps1) exercises button names, theme switching and docking through UI Automation. Run it against a gallery executable using the [PowerShell commands](windows-platform.md#repeat-the-checks). These integration checks cover the accessible controls and their actions. Listening to screen-reader output and reviewing the reading order still require a manual check.

On macOS, run [`scripts/test-macos-access.sh`](../scripts/test-macos-access.sh) with the native Rust toolchain, Apple command-line tools and Python 3. A small [Rust app](../scripts/macos/access.rs) asks [AppKit](../scripts/macos/access.m) for the buttons in its own views. It presses **Detach Records** and **Dock** through `accessibilityPerformPress`, then finds **Readings** back in the original window. This check needs a desktop and a Metal device. It does not inspect other apps or change accessibility permissions.

## Native and platform fixtures

```bash
# macOS and Linux, requires C11 and C++17 compilers
cargo build --locked -p scraps_ui_ffi
scripts/test-hosts.sh target/debug target/hosts
# Adds a C++20 plugin and, on macOS, an IOSurface fixture
scripts/test-native.sh
# Unix with dbus-daemon installed, uses its own private message bus
cargo test --locked --features ibus --lib private_bus_roundtrip -- --ignored
```

These checks compile native fixtures and the separate shared library. They are unnecessary for ordinary Rust development. The [C and C++ guide](hosts.md) covers the ownership contract.

For Windows see [PowerShell checks and the DXGI texture test](windows-platform.md#repeat-the-checks). The test imports the same texture twice, waits for a shared fence and compares each frame with an independent byte buffer. The [MinGW host script](../scripts/test-hosts.ps1) exercises the DLL separately.

On Linux the following opt-in tests require appropriate system interfaces. The first needs access to `/dev/udmabuf` and an adapter with DMA-BUF support. The second needs an EGL device with EGLImage and fence extensions. The [test code](../tests/native.rs) imports real producer objects.

```bash
WGPU_BACKEND=vulkan cargo test --locked --test native vulkan_dma_buf -- --ignored
cargo test --locked --test native egl_image_and_fence -- --ignored
```

The clipboard test **overwrites clipboard contents**. Only run it in a disposable Wayland session with `wl-copy` and `wl-paste` and a compositor that supports the data control protocol.

```bash
env -u DISPLAY SCRAPS_UI_TEST_CLIPBOARD=1 cargo test --locked --test desktop wayland_clipboard_interoperates -- --ignored
```

## Performance

```bash
cargo run --locked --release --example bench -- --gpu --samples 180
```

[The benchmark](../examples/bench.rs) lays out 25 cards with 32 bars each, 877 nodes at 1280 × 900. Each case has eight warm-ups. Standard output is newline-delimited JSON with nearest-rank percentiles and last-frame counters. Omit `--gpu` for CPU cases only. Idle samples average 1,024 consecutive calls to avoid timer quantization. Other cases measure one call per sample.

One local Apple M1 Pro run with 180 samples gave the following times in microseconds, rounded. These measurements describe this synthetic scene, compiler and machine. They are not a cross-platform frame rate prediction.

| Work per sample | Median µs | 95th percentile µs |
| --- | ---: | ---: |
| Unchanged frame, batched average | 0.011 | 0.011 |
| Repaint | 88 | 92 |
| Tint all bars | 164 | 203 |
| Change one height | 142 | 151 |
| Change all 800 heights | 1,045 | 1,316 |
| Rebuild the view | 1,557 | 1,758 |
| Change all heights and wait for Metal completion | 2,737 | 3,252 |

The last GPU sample recorded 851 display commands and 1,026 instances in one draw and one render pass. It waited for device completion after submission. There is no swapchain, window presentation or image readback in this benchmark. Custom surfaces, textures and isolated filters can increase the draw and pass counts. For a desktop run use `SCRAPS_UI_BENCH=1` to inspect presentation and renderer counters.

## Build the guides and Rust API

Use Python 3 and mdBook 0.5.4. The [documentation script](../scripts/build-docs.py) reads the same Markdown files as GitHub. It builds the API with all Cargo features for your current platform.

1. Install mdBook if you need it.

   ```sh
   cargo install mdbook --locked --version 0.5.4
   ```

2. Build the [guides](README.md) and API reference.

   ```sh
   python3 scripts/build-docs.py
   ```

3. Serve the generated files locally.

   ```sh
   python3 -m http.server 8000 --bind 127.0.0.1 --directory target/site
   ```

4. Open `http://127.0.0.1:8000/`. Press `/` to search the guides. Choose **Rust API** to search the crate.
5. Press Ctrl+C in the terminal to stop the server.

To add a guide, include it in [SUMMARY.md](SUMMARY.md). For a page with Rust snippets, include it in the test module in [lib.rs](../src/lib.rs).

## Packaging checks

```bash
cargo package --locked -p scraps_ui --allow-dirty
cargo package --list -p scraps_ui --allow-dirty
```

Cargo packages the Rust library, build script and embedded assets. The CLI, FFI library and independent Cargo examples need the source workspace. Extract a local `.crate` with `tar -xzf` and point your Cargo path dependency at the directory that contains `Cargo.toml`.

If the distribution includes `SHA256SUMS`, run `sha256sum -c SHA256SUMS` or `shasum -a 256 -c SHA256SUMS` from that directory.

The packaging scripts use Python 3, Cargo and the workspace lockfile. They write to `dist` locally.

- Run `python3 scripts/package-source.py` to verify the library package, check the independent Cargo manifests and build both `scraps_ui.zip` and the `.crate`. The script includes local edits in the source directories. Review those changes before distributing either file.
- Run `python3 scripts/package-linux.py` on x86-64 Linux for the gallery, PKGBUILD and host library archive.
- On macOS, `python3 scripts/package-macos.py` builds the gallery and inspector. It applies and verifies an ad-hoc signature without a signing identity or network timestamp. It archives the app and packages the C and C++ library and examples.
- With the 64-bit Windows GNU toolchain, `python scripts/package-windows.py` creates a portable gallery and host library zip. It checks the DLL exports against both public headers and includes the matching import library.
