# Arch Linux and Omarchy

[Omarchy](https://omarchy.org/manual/) uses Arch Linux and [Hyprland](https://archlinux.org/packages/extra/x86_64/hyprland/). scrapsUI opens a native Wayland window. Hyprland handles tiling, placement, workspaces and window rules. You can keep your Omarchy theme and keybindings. Native Wayland needs neither a compositor plugin nor XWayland.

## Start here

If you have Rust 1.96 or newer and a working Vulkan driver, open a terminal in your desktop session. Run the gallery from the repository root.

```bash
SCRAPS_UI_WINDOW_BACKEND=wayland WGPU_BACKEND=vulkan SCRAPS_UI_BENCH=1 cargo run --locked --example gallery
```

The first frame prints `display=wayland` and `gpu=Vulkan` on stderr. Ctrl+1 through Ctrl+6 switch pages. Use the editor on page 5 to check keyboard input. Close the window to stop. You can leave the environment variables out of your normal launch command. To build a Rust app that depends on the library, follow the [counter tutorial](getting-started.md).

### Dependencies on a fresh Arch installation

Check `cargo --version` and `rustc --version`. Use Rust 1.96 or newer. On a system using rustup, keep using that toolchain. If you have no Rust toolchain, install Arch's [rust package](https://archlinux.org/packages/extra/x86_64/rust/) or rustup. Avoid installing both.

```bash
sudo pacman -Syu --needed base-devel wayland libxkbcommon vulkan-icd-loader vulkan-tools
vulkaninfo --summary
```

For a managed installation such as Omarchy, follow the distribution's regular update procedure. Keep your existing working driver. If `vulkaninfo` lists no physical device, select the driver appropriate to your hardware. The [Vulkan loader](https://archlinux.org/packages/extra/x86_64/vulkan-icd-loader/) needs a driver to enumerate adapters.

| Hardware | Driver package on Arch |
| --- | --- |
| AMD with Mesa | [vulkan-radeon](https://archlinux.org/packages/extra/x86_64/vulkan-radeon/) |
| Intel with Mesa | [vulkan-intel](https://archlinux.org/packages/extra/x86_64/vulkan-intel/) |
| NVIDIA proprietary stack | [nvidia-utils](https://archlinux.org/packages/extra/x86_64/nvidia-utils/) with the matching kernel driver |
| VM or continuous integration | [vulkan-swrast](https://archlinux.org/packages/extra/x86_64/vulkan-swrast/) for CPU rendering |

If you want to use the X11 backend, provide `libx11`, `libxcursor`, `libxrandr`, `libxi`, `libxcb` and `libxkbcommon-x11`, and a running X server. On Hyprland that also requires XWayland. The X11 backend is optional for Wayland users.

## Optional desktop integrations

To try **Workbench** from source, run this command in a graphical session.

```bash
cargo run --locked --example workbench --features services,pdf -- --layout target/field-layout.json
```

If you installed the local gallery package, use `scraps_ui_gallery --workbench --layout "$HOME/field-layout.json"`.

The desktop host uses the session accessibility bus when an AT-SPI client connects. The `services` feature uses the session bus for notifications, StatusNotifierItem and the desktop file portal.

- Keep your desktop's existing portal and notification provider.
- If you use Waybar, enable its tray module to see tray menus.
- Install Zenity for message dialogs and a fallback file chooser.
- For right-to-left text, install fonts that cover your languages.

The PDF viewer renders files locally.

## Run the prebuilt gallery

The repository contains source code. To build a local archive on x86-64 Arch, install Python 3, Cargo and `base-devel`. Run the following commands from the repository root as your regular user.

```bash
python3 scripts/package-linux.py
cd dist
```

The script builds the gallery, inspector and `scraps_ui`. From `dist`, choose a portable build or an Arch package. Both options use the same gallery.

**Portable, no installation**

```bash
tar -xzf scraps_ui-linux-x86_64-0.4.0.tar.gz
./scraps_ui-linux-x86_64-0.4.0/AppRun
```

**Local Arch package**

Before installing, check for a conflicting `scraps_ui` command. The generated PKGBUILD checks the SHA-256 of the portable archive. Run `makepkg` as your normal user.

```bash
makepkg
sudo pacman -U ./scraps_ui_gallery_bin-0.4.0-1-x86_64.pkg.tar.zst
scraps_ui_gallery
```

The local package has no signature. It includes a desktop launcher, hicolor icons and the commands `scraps_ui_gallery` and `scraps_ui`. To remove the package, use `sudo pacman -R scraps_ui_gallery_bin`.

The separate [C and C++ host archive](hosts.md#run-the-hosts) includes `libscraps_ui_ffi.so` and its headers. Neither the gallery nor your Rust Cargo builds require it.

Run `scraps_ui_gallery --windows` for two native windows sharing a document. To try tab detachment, run `scraps_ui_gallery --page editor` and press Ctrl+Shift+D. Use Ctrl+N for a separate gallery, Ctrl+W to close the focused window and **Dock** to return a detached tab. See [multiple native windows](windows.md).

## Configure the window in Rust

```rust,no_run
use scraps_ui::prelude::*;

fn main() -> scraps_ui::Result<()> {
    let window = WindowOptions::new("Notebook", 920, 640)
        .app_id("dev.example.Notebook")
        .linux_display(LinuxDisplay::Auto);
    App::run(window, Theme::dark(), |_| {
        col![text("Ready").text_size(24.)].center()
    })
}
```

- For tiling, pick a useful default size and allow the compositor to resize the window. Avoid large minimum dimensions. Global position, always-on-top and undecorated settings depend on compositor policy.
- `LinuxDisplay::Auto` allows `SCRAPS_UI_WINDOW_BACKEND=wayland` or `x11`. An explicit `LinuxDisplay::Wayland` or `LinuxDisplay::X11` takes precedence. These settings only affect the bundled Linux desktop loop.
- The Linux default is the executable name with nonportable characters replaced by underscores. Set a stable app ID and give your desktop file the same basename, for example `dev.example.Notebook.desktop`. The gallery uses `io.github.naieum.scrapsUI.Gallery`. With it running, `hyprctl clients` should show its class and `xwayland: 0`. The ID is also used to group windows and resolve matching icons. See [iconpack](tools.md#application-identity).
- Layout and pointer input use logical units. The renderer sizes the backbuffer in physical pixels. Winit receives scale factor changes automatically. Let the compositor choose the scale.
- Native text input is the default. The optional `ibus` feature adds a direct D-Bus connection for sessions that require one. Start the IBus daemon before you set `SCRAPS_UI_IME_BACKEND=ibus`. Clipboard support uses arboard with its Wayland data control support. Availability of data control depends on the compositor.
- App shortcuts are local to the focused window. Hyprland receives its own reserved shortcuts first. The framework does not modify your keybindings or desktop configuration.

## Check a build

```bash
cargo build --locked --release --example gallery
scripts/linux-smoke.sh target/release/examples/gallery wayland
# Optional check from a session with DISPLAY set
scripts/linux-smoke.sh target/release/examples/gallery x11
```

The script opens a gallery window and checks the display, first frame, Vulkan backend and PNG signature. It then closes the window and prints the capture and log paths. It removes `DISPLAY` for the Wayland check. On slow virtual machines, try `SCRAPS_UI_SMOKE_TIMEOUT=300`.

For an offscreen check, use a graphics adapter without starting a desktop session.

```bash
WGPU_BACKEND=vulkan cargo run --release --example gallery -- --capture target/gallery
```

If adapter selection fails, run `vulkaninfo --summary` in the same environment. On hybrid systems, set `WGPU_ADAPTER_NAME` to part of an adapter name. The match ignores case. Remove the variable to restore automatic selection.

If the window fails before adapter selection, check `WAYLAND_DISPLAY` and `XDG_RUNTIME_DIR` in your desktop session. Run the app from that session without `sudo`. For a Wayland trace, temporarily set `WAYLAND_DEBUG=1`. Review the trace locally because it can contain input and other sensitive data.

## Arch test results

The Arch and Omarchy captures below show the 0.3 release, before the rename to scrapsUI. Use the [current window IDs](#window-ids) for new Hyprland rules.

![The 0.3 gallery at 1010 × 754 in a native Hyprland tile](images/arch-hyprland.png)

The desktop app and release gallery presented frames in an x86-64 Arch VM with Mesa 26.3.3 software rendering and Vulkan. Hyprland 0.57.2-6 ran on a virtual KMS monitor with XWayland off. The first pass used a minimal compositor configuration. The tests did not cover physical Linux GPUs or a full Omarchy installation.

- On Wayland, `hyprctl clients -j` reported `"class": "art.bamboui.RustGallery"` and `"xwayland": false`. The gallery read the image above from the GPU after presentation.
- In the private Hyprland session, Unicode text went both ways between arboard and `wl-copy` / `wl-paste`.
- Under Xvfb, the installed gallery passed the X11 presentation and PNG readback tests.

In this VM the implicit Mesa device-selection layer crashed in `vkEnumeratePhysicalDevices` on Hyprland with VKMS. The standalone `vulkaninfo --summary` tool also crashed. The layer's installed manifest named `NODEVICE_SELECT=1` as its switch. Disabling it **only for the software-rendered process** allowed the test to pass. Standard Wayland under Weston and X11 passed with the default settings. If you see that specific failure in a similar VM, try

```bash
NODEVICE_SELECT=1 vulkaninfo --summary
NODEVICE_SELECT=1 SCRAPS_UI_WINDOW_BACKEND=wayland WGPU_BACKEND=vulkan scraps_ui_gallery
```

Leave this diagnostic setting out of normal launches. It can change GPU choice on machines with more than one adapter.

## Omarchy configuration test

A second pass used the [v4.6.3 Hyprland configuration](https://github.com/omacom/omarchy/blob/470ba00c2fc246eaa5903863d9a81c48225687e1/config/hypr/hyprland.lua) and [Omarchy defaults](https://github.com/omacom/omarchy/blob/470ba00c2fc246eaa5903863d9a81c48225687e1/default/hypr/omarchy.lua) in the same guest. Hyprland loaded the original monitor, input, shortcut and window rules. The test skipped launching the external desktop services, applied the supplied no-animations setting for software rendering and kept XWayland off. The host computer kept its original configuration.

Hyprland reported no configuration errors and listed 252 bindings. It chose 2× scale on the 1024 × 768 virtual display, leaving 488 × 360 logical units for the application. The gallery switches to a compact layout at small sizes. Use the search button for the component list, the sliders button for shader and scene settings, or **Preview** to toggle the Markdown view.

![The gallery at 2× with Omarchy's window rules](images/omarchy-catalog.png)

A virtual Wayland keyboard sent Ctrl+5 and F12. Hyprland mapped the editor and inspector as separate 237 × 360 tiles. Both reported `xwayland: false`. The `grim` tool captured these two images from the compositor inside the VM.

![Editor and live inspector tiled together on Hyprland](images/omarchy-inspector.png)

### Two windows in one Rust application

With the same Omarchy rules, `hyprctl clients -j` reported **Poster settings** and **Live preview** as two mapped, tiled Wayland windows from one process. Each tile measured 237 × 360 logical units. The virtual keyboard replaced the title with “Mount Whitney” in settings. The other window updated without receiving input. The capture below came directly from `grim` after both tiles had presented their new frames.

![Settings and live preview showing the same title in two native Wayland windows](images/omarchy-windows.png)

### Restoring a detached grid

The [Workbench example](workbench.md) reopened a saved layout with the **Rainfall** chart and the **Records** grid in separate windows. Hyprland reported the same process ID and `art.bamboui.RustGallery` class for both windows, each with `xwayland` set to `false`. This `grim` capture shows the two 237 × 360 tiles. The month and editable 2026 value fit together. Use the horizontal scrollbar for the previous year.

![The restored chart and Records grid in two native Wayland tiles](images/omarchy-workbench.png)

Close the **Records** window with Ctrl+W to put the grid back in the main window. In the verification run, an edit in the detached grid also changed the chart in the other window. [Repeat the save and restore checks](testing.md#workbench) with a temporary layout directory. These checks change the example’s in-memory data and write a test layout.

The [window tests](testing.md#multiple-application-windows) also exercised shared GPU resources, vetoing a close, reopening settings and detaching all three editor tabs. This VM used the standard Arch keyboard definitions. XKB reported that it ignored Omarchy’s optional `omarchy:shift_caps_compose` setting. The tests did not exercise that custom Compose key or a full Omarchy session.

## Window IDs

The application IDs are `io.github.naieum.scrapsUI.Gallery` for the example, `io.github.naieum.scrapsUI.Inspector` for the inspector and `io.github.naieum.scrapsUI.Preview` for `scraps_ui dev`. Give your own apps their own IDs. This test covers Omarchy's Hyprland configuration on Arch. It does not validate every Omarchy service or hardware driver.
