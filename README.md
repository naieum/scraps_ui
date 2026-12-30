# BamboUI for Rust

I wanted to use [BamboUI](https://bamboui.art/) in my Rust apps. [The original](https://github.com/Scrakk-Team/bamboui) is for C++, so I ported the framework and its renderer to Rust.

You can add it with Cargo. The renderer uses `wgpu`, so if your app already has a render loop, you can [draw the UI over your own scene](docs/embedding.md).

[Docs](https://naieum.github.io/bamboui-rs/) · [Rust API](https://naieum.github.io/bamboui-rs/api/bamboui/) · [Examples](docs/examples.md) · [C and C++](docs/hosts.md)

## Try it

You'll need Rust 1.96 or newer.

```sh
git clone https://github.com/naieum/bamboui-rs.git
cd bamboui-rs
cargo run --locked --example windows
```

This opens two windows. Change the title or move the sun in one and watch the poster update in the other. Close either window and you can bring it back from the one you left open.

[![Poster settings and a live preview of Mount Whitney, tiled side by side in Hyprland](docs/images/omarchy-windows.png)](docs/windows.md)

## Add it to a Rust application

I haven't published it to crates.io yet. Run this from your app's directory.

```sh
cargo add bamboui --git https://github.com/naieum/bamboui-rs --tag v0.3.0
```

Here's a counter you can paste into `src/main.rs` and run with `cargo run`.

```rust,no_run
use bamboui::prelude::*;

fn main() -> bamboui::Result<()> {
    bamboui::run("Counter", |ui| {
        let clicks = ui.signal("clicks", 0_u32);
        col![
            text("Counter").text_size(24.).bold(),
            text("").bind_text(clicks.clone()).text_size(44.),
            primary("Add one", ui.theme())
                .on_click(move |_| clicks.update(|n| *n += 1)),
        ]
        .center()
        .gap(16.)
    })
}
```

The [starter project](examples/starter) adds a reset button. It shows how to draw the counter in your own render pass and test both buttons without opening a window.

## Workbench

If you want to see more of the controls, run this from the repo.

```sh
cargo run --locked --example workbench --features pdf,services -- --layout target/workspace.json
```

Double-click the **Records** tab to move it into its own window. Change the January reading from 52 to 81 and the chart in the other window updates. Close the main window and run it again. It remembers where you put the panels. The sample data resets.

[![Workbench with the rainfall chart, monthly readings and field notes](docs/images/workbench.png)](docs/workbench.md)

## Offline docs

[Download the docs](https://github.com/naieum/bamboui-rs/archive/refs/heads/gh-pages.zip) and unzip the file. Open `index.html` for the guides or `api/bamboui/index.html` for the Rust API.

You can also build the API reference from the repo.

```sh
cargo doc --locked -p bamboui --all-features --no-deps --open
```

## What I've tested

- **[macOS](docs/macos.md)** on Apple Silicon with Metal.
- **[Arch Linux](docs/arch.md)** with Wayland and X11. I also tried [Omarchy's Hyprland config](docs/arch.md#omarchy-configuration-test) in a VM with Mesa software rendering. I haven't tried a full Omarchy install on hardware yet.
- **[Windows](docs/windows-platform.md)** with Direct3D 12 on Intel and NVIDIA. The tests ran over SSH with GDI handling presentation. I still need to test it on a visible Windows desktop.

The API can still change. If you're coming from C++, check [what's different](docs/compatibility.md). You can also [embed the renderer in a C or C++ app](docs/hosts.md). The Workbench controls use the Rust API.

## License

[Apache 2.0](LICENSE). See [NOTICE](NOTICE) and [credits](docs/credits.md) for the original project, fonts and other bundled files.
