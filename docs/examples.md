# Examples

Use Rust 1.96 or newer. Clone the repository once, then run the commands below from its root.

```sh
git clone https://github.com/naieum/scraps_ui.git
cd scraps_ui
```

## Two windows

```sh
cargo run --locked --example windows
```

Change the title in **Poster settings**. The preview redraws as you type. Close the preview, then click **Preview** to open it again. The title stays the same.

[![Poster settings next to the preview in Hyprland](images/omarchy-windows.png)](windows.md)

See [how the windows share the title](windows.md) or read the [poster source](../examples/window_demo/mod.rs).

## A counter

For a single window, run [hello.rs](../examples/hello.rs).

```sh
cargo run --locked --example hello
```

The [starter project](../examples/starter) has its own `Cargo.toml` and one direct dependency. It uses the same [counter component](../examples/starter/src/lib.rs) in a window and in a render pass.

| To | Run |
| --- | --- |
| Open the window | `cargo run --locked --manifest-path examples/starter/Cargo.toml --bin counter` |
| Draw into a texture and save `overlay.png` | `cargo run --locked --manifest-path examples/starter/Cargo.toml --no-default-features --bin overlay -- overlay.png` |
| Test the buttons without a GPU | `cargo test --locked --manifest-path examples/starter/Cargo.toml` |

## Gallery

```sh
cargo build --locked -p scraps_ui_cli
cargo run --locked --example gallery
```

Press Ctrl+1 through Ctrl+6 to switch pages. Use Command on macOS. F11 shows layout bounds. F12 opens the [inspector](tools.md) if you built `scraps_ui`. In a narrow window, use the page menu to switch views.

| Page | What to try |
| --- | --- |
| 1. [Playground](images/studio.png) | Change the shader parameters and watch the preview. |
| 2. [Surfaces](images/surfaces.png) | Compare post-processing effects. |
| 3. [Scene 3D](images/scene.png) | Inspect the depth-tested 3D scene. |
| 4. [Motion](images/motion.png) | Search the 116 animation clips and scrub the timeline. |
| 5. [Editor](images/editor.png) | Drag a tab out of the window. Click **Dock** to return it. |
| 6. [Catalog](images/catalog.png) | Search all 39 component IDs. |

To start on a specific page, use `--page` with `studio`, `surfaces`, `scene`, `motion`, `editor` or `catalog`.

```sh
cargo run --locked --example gallery -- --page scene
```

![Scene page of the gallery with a 3D trefoil and material controls](images/scene.png)

To capture all six pages without opening a window, choose an output directory. The second command simulates a small window at twice the pixel density. Both commands require a graphics adapter.

```sh
cargo run --locked --example gallery -- --capture target/gallery
cargo run --locked --example gallery -- --size 488x360 --scale 2 --capture target/tile
```

## Workbench

```sh
cargo run --locked --example workbench --features pdf,services -- --layout target/workspace.json
```

Double-click **Records** to detach the grid. Edit a reading and press Enter. The chart in the other window updates. Close the main window and run the command again to restore the layout.

[![Chart, grid and field notes in Workbench](images/workbench.png)](workbench.md)

See the [Workbench guide](workbench.md) for docking, PDF files, the node editor, localization and desktop services.

## Live reload

```sh
cargo run --locked -p scraps_ui_cli -- dev examples/live/counter.bui.json
```

Edit the [counter document](../examples/live/counter.bui.json) and save it. See [the development tools guide](tools.md) for the reload rules and the Rust view builder.
