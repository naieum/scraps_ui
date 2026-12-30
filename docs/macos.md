# macOS and Metal

The macOS examples use native windows and the Metal backend. The desktop tests ran on Apple Silicon. To start a new Rust app, follow the [counter tutorial](getting-started.md).

## Run the gallery

Use Rust 1.96 or newer and the Apple command line tools. Run these commands from the [repository root](examples.md).

1. Build the inspector.

   ```sh
   cargo build --locked -p scraps_ui_cli
   ```

2. Start the editor with Metal.

   ```sh
   WGPU_BACKEND=metal cargo run --locked --example gallery -- --page editor
   ```

3. Press Command+Shift+D to move the active tab to another window.
4. Click **Dock** to return the tab to the editor.
5. Press F12 in the gallery to inspect the view tree. If the top row controls system functions, use Fn+F12.

[![The gallery editor with a document in a separate window](images/detached.png)](windows.md#move-an-editor-between-windows)

## Capture an example

To save a counter image, run the [standalone starter](../examples/starter). It opens a window, captures a frame and exits.

```sh
cargo run --locked --manifest-path examples/starter/Cargo.toml --bin counter -- counter.png
```

To draw into a texture without a window, use the overlay example. It submits the scene and counter to the same Metal device.

```sh
cargo run --locked --manifest-path examples/starter/Cargo.toml --no-default-features --bin overlay -- overlay.png
```

See [embedding in Rust](embedding.md) for the render pass and [C and C++ hosts](hosts.md) for `libscraps_ui_ffi.dylib`.

## Build the app bundle

Run the [packaging script](../scripts/package-macos.py) with Python 3.

```sh
python3 scripts/package-macos.py
```

The script builds the gallery, inspector and host library. It creates a local app with an ad-hoc signature and verifies it. The app has no Apple notarization.

On Apple Silicon, open `dist/scraps_ui_gallery-macos-arm64-0.4.0.zip` to extract **scrapsUI Gallery.app**. From the directory that contains the app, run this command to start the two-window example.

```sh
"scrapsUI Gallery.app/Contents/MacOS/scraps_ui_gallery" --windows
```

## Run the platform checks

- `scripts/test-native.sh` tests the C and C++ examples, a C++20 plugin and IOSurface texture sharing.
- `scripts/test-macos-access.sh` checks AppKit accessibility actions in a small test app. It needs an active desktop session.

See [build and test](testing.md) for the GPU checks and [shared textures](compatibility.md#shared-textures) for format and synchronization requirements.
