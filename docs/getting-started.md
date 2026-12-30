# Build a counter

This app has a label and two buttons. You can run the app in a native window or test the buttons without a display.

## Create the project

Use Rust 1.96 or newer and a native linker. To open a window, you also need a desktop session and a graphics adapter that `wgpu` supports. See the setup notes for [Arch Linux and Omarchy](arch.md), [macOS](macos.md) or [Windows](windows-platform.md).

1. Create a binary crate.

   ```sh
   cargo new counter
   ```

2. Open the crate directory.

   ```sh
   cd counter
   ```

3. Add [scrapsUI](https://crates.io/crates/scraps_ui) from crates.io.

   ```sh
   cargo add scraps_ui
   ```

If you already have a local checkout next to `counter`, you can use `cargo add --path ../scraps_ui` for step 3. To build from the [0.4.0 Git tag](https://github.com/naieum/scraps_ui/tree/v0.4.0), use `cargo add scraps_ui --git https://github.com/naieum/scraps_ui --tag v0.4.0`.

## Write the view

Replace `src/main.rs` with this file.

```rust,no_run
use scraps_ui::prelude::*;

fn main() -> scraps_ui::Result<()> {
    scraps_ui::run("Counter", counter)
}

fn counter(ui: &mut Ui) -> Element {
    let clicks = ui.signal("clicks", 0_u32);
    let add = clicks.clone();
    let reset = clicks.clone();

    col![
        text("").bind_text(clicks).text_size(44.),
        row![
            primary("Add one", ui.theme())
                .key("add")
                .on_click(move |_| add.update(|n| *n += 1)),
            primary("Reset", ui.theme())
                .key("reset")
                .on_click(move |_| reset.set(0)),
        ]
        .gap(10.),
    ]
    .center()
    .gap(16.)
}

#[test]
fn add_then_reset() -> scraps_ui::Result<()> {
    let mut app = Runtime::new(Theme::dark(), counter);
    let size = vec2(480., 320.);
    app.frame(size, 1., 0.)?;
    let clicks = app.ui.signal("clicks", 0_u32);

    for (button, expected) in [("add", 1), ("add", 2), ("reset", 0)] {
        assert!(app.click_key(button));
        app.frame(size, 1., 0.1)?;
        assert_eq!(clicks.get(), expected);
    }
    Ok(())
}
```

`scraps_ui::run` opens the window and calls `counter` to build its contents. The outer `col!` puts the label above the buttons. The inner `row!` puts the buttons side by side.

## Run the app

1. Start the app.

   ```sh
   cargo run
   ```

2. Click **Add one** twice. The label changes from 0 to 1 to 2.
3. Click **Reset**. The label returns to 0.
4. Close the window to return to the terminal.

## Test it without a window

```sh
cargo test
```

Look for `test add_then_reset ... ok`. The first call to `frame` calculates the button positions. `click_key("add")` looks up the button by its key and clicks its center. The test checks the count after each click. It needs neither a window nor a GPU.

## How the buttons share the count

`ui.signal("clicks", 0_u32)` creates a value the first time the view asks for it. Later calls with the same key and type in this runtime return the same value. Cloning the signal gives each callback a handle to that value.

The label uses `bind_text` to display the current count. The **Add one** callback changes the count with `update`. The **Reset** callback replaces it with `set`.

The string `"clicks"` identifies the stored value. The keys `"add"` and `"reset"` identify elements in the view. Use a different state key for each independent counter in the same runtime.

## Try another example

- [Move a view into its own component](views.md) to reuse it in several places.
- [Share state across native windows](windows.md) to edit a poster in one window and preview it in another.
- [Render the counter over a scene](embedding.md) if your app already submits GPU commands.
- See [the standalone counter project](../examples/starter) for the complete source and tests.
