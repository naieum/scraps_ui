# What carries over from BamboUI

The comparison point is [Scrakk-Team/BamboUI 0.0.1](https://github.com/Scrakk-Team/bamboui/tree/e884c61662c8fdb6d9f8746970a2a2143275a2c2). The Rust implementation has its own public API, runtime and renderer. It shares selected file formats and the embedded and native plugin C interfaces. This is a pre-1.0 implementation. A successful catalog test means the component builds and renders. It does not establish identical behavior for every property combination, input method or GPU.

## Application model

| Area | Rust implementation | Migration notes |
| --- | --- | --- |
| Distribution | `scraps_ui` Cargo dependency, optional `scraps_ui_cli` and `scraps_ui_ffi` workspace packages | Use [the Git tag or a local checkout](getting-started.md#create-the-project). |
| Views and state | Owned `Element` trees, `Component`, closures, `Signal<T>` and retained per-window state | Port existing C++ views to Rust. The types have separate ownership rules and no shared binary layout. |
| Desktop windows | [One native event loop for multiple windows](windows.md), window-local runtime and input, shared GPU on compatible displays, [docking and layout restore](workbench.md#docking-and-persistence) | `WindowOptions` adds `maximized` in 0.2. Dock layouts use application panel keys. Window placement on Wayland depends on the compositor. |
| Layout | Taffy flex, grid and block layout, scrollbars, clipping, transforms, virtualized rows | Float rounding, intrinsic text sizes and line breaks can differ. Stable keys preserve interaction state. |
| Component registry | 39 discovered component directories, typed functions and `ui.create` | The 31 standard manifests preserve upstream schema data. Eight visual components have independent implementations. Some advanced part styles, editor and Markdown options have different defaults or limited behavior. Registry entries can carry extra metadata. |
| Animations | All 116 bundled clips, legacy channels, CSS keyframes, easing, playback controls, scroll and view progress, transitions | Use the manifest ID. CSS values and interpolation follow the supported subset in [animation/css](../src/animation/css). |
| Drawing | Instanced WGSL UI renderer, dynamic and baked text atlases, images, Canvas2D, custom passes, post effects, shader surfaces and Scene3D | The device layer uses wgpu 30. Dawn handles and private GPU data structures are incompatible. Shaders must match their declared bindings. |
| Live preview | Rust Cargo builders, HTML and schema 1 documents | A compiler process returns a serialized view. Arbitrary running Rust code, closures and binary plugins cannot be swapped this way. |
| Inspector | Separate `scraps_ui` process, snapshot export, live tree selection, layout view, logging and overlay | F11 and F12 are application shortcuts. A desktop compositor may reserve a shortcut before the window sees it. |
| C interoperability | Callback and document hosts, native surface plugins | See [C and C++ hosts](hosts.md). The CPU readback interface is synchronous. Rust callers can share GPU commands without a CPU copy. |

The [view guide](views.md) maps common C++ concepts to Rust. The [component index](components.md) lists all 39 IDs. The [credits](credits.md) list the assets and manifests from the C++ project. Aurora, Dot Grid, Particles, Waves, Tilted Card, Spotlight Card, Count Up and Shiny Text, as well as several shader presets, use original visuals. Expect different pixels and parameter ranges.

The [Workbench controllers](workbench.md) extend the original catalog. Rust users construct them directly. They have no corresponding numeric C ABI entry, and serialized dock layouts and design projects have their own versioned formats.

## Updating from bamboui 0.3

The Rust port is now **scrapsUI**. Use `scraps_ui` for the repository, Cargo package, Rust imports and CLI. You can still build the [0.3.0 source](https://github.com/naieum/scraps_ui/tree/v0.3.0) with the old names.

1. Replace the old `bamboui` entry under `[dependencies]`. Keep any `features` and `default-features` settings your app needs.

   ```toml
   scraps_ui = { git = "https://github.com/naieum/scraps_ui", tag = "v0.4.0" }
   ```

2. Change `bamboui::` to `scraps_ui::` in your Rust files and update feature paths such as `scraps_ui/desktop` in Cargo.toml. Run `cargo check` to refresh your lockfile.
3. If you use the inspector or live preview, build it with `cargo build --locked -p scraps_ui_cli` in the framework repository. Run `scraps_ui` in place of `bui`. Existing `.bui.json` views still load.
4. Change the prefix on runtime settings from `BAMBOO_` to `SCRAPS_UI_`. For example, use `SCRAPS_UI_WINDOW_BACKEND=wayland`. See [Arch and Omarchy](arch.md) for the new gallery and inspector window IDs.
5. For C and C++ hosts, build `scraps_ui_ffi` and [link the new library](hosts.md#run-the-hosts). The original `bamboo_*` function names, layouts and native plugin ABI stay the same.

## Updating from Rust 0.2

1. Follow the [0.3 migration steps](#updating-from-bamboui-03) above. If you use a path dependency with a version constraint, update the constraint to `0.4`.
2. Add an `Event::Access` arm to exhaustive event matches. Custom controls can handle value changes, increments, selection and expansion from assistive technology. See [screen reader integration](workbench.md#screen-readers).
3. Views that use builders can keep using them. If you construct literal elements or contexts, account for the new accessibility, direction, theme and scrolling fields. The framework supplies the paint, event and motion contexts to callbacks.
4. Enable `services` for system dialogs, tray and notifications or `pdf` for PDF rendering. Existing document views still use schema 1. The [layout file](workbench.md#docking-and-persistence) is a separate file with its own version.
5. On Windows, framework-created devices default to Direct3D 12. See [Windows presentation and diagnostics](windows-platform.md#presentation) if you choose a different backend.

The C embedding headers keep their 0.2 entry points. The new high-level widgets, docking and desktop services are available directly in Rust.

## Text, editing and imports

- Text uses cosmic-text and Swash. Widget geometry, cursor stops and fallback fonts can differ from the upstream stack. The bundled Latin faces do not cover every script. Install suitable fallback fonts for your languages.
- Text editing includes selection, composition, undo, redo and keyboard navigation. The code editor uses Syntect syntax definitions. Language servers, project indexes and application command palettes belong to the host.
- Markdown uses pulldown-cmark with extensions for reading, annotations and block editing. Front matter supports a limited property syntax. Math has a native fallback. The app resolves images. An Obsidian vault, full YAML evaluator, browser DOM and TeX engine are outside this model.
- The terminal handles VT sequences and scrollback. Process launching is explicit through `Terminal::spawn` with the `pty` feature. The gallery terminal is a local echo demonstration.
- The [HTML importer](tools.md#import-local-html-and-css) maps supported structure, styles and keyframes. Unsupported constructs can produce gap reports. Port JavaScript behavior manually. Treat Cargo projects and binary plugins as executable code and only use trusted inputs.

## Desktop verification

| Platform | Verification in this workspace |
| --- | --- |
| macOS arm64 | Multiple native windows, tab tear-off and Metal, offscreen rendering, GPU completion benchmarks, C and C++ consumers, C++ plugin, IOSurface import |
| Arch Linux x86-64 | Virtual machine with Mesa software Vulkan, multiple native windows on both Wayland (Hyprland) and X11 (Xvfb), application ID and clipboard tests, local package installation, C and C++ consumers |
| Omarchy configuration | [Omarchy v4.6.3](https://github.com/omacom/omarchy/tree/470ba00c2fc246eaa5903863d9a81c48225687e1) Hyprland configuration and window rules loaded in the Arch VM. External autostart services were omitted. A full Omarchy installation, its shell and physical GPUs remain unverified. |
| Debian arm64 | Virtual machine with Weston, X11, Vulkan, EGL, IBus, DMA-BUF and EGLImage tests |
| Windows x86-64 | Direct3D 12 rendering and shared textures on Intel UHD 630 and NVIDIA GTX 1660 SUPER. Multi-window restore, UI Automation and C and C++ DLL clients ran in a noninteractive SSH session. [Visible swap-chain presentation](windows-platform.md#presentation) remains unverified. |

The target is native desktop Rust applications. There is no supported browser/Wasm build, mobile shell or C++ source compatibility layer. Use the [Linux guide](arch.md) for backend selection, diagnostic settings and the test VM's Mesa workaround.

## Shared textures

The host and producer agree on the [native surface ABI](../include/bamboo/native/native_surface_c.h), a compatible device, texture layout, lifetime and synchronization. A producer must keep handles valid through release. `NativeSurface` can also use a custom importer or a pixel fallback where available. The host does not make arbitrary driver handles safe. Read the import safety contracts before using these APIs.

| Backend | Built-in path | Constraints |
| --- | --- | --- |
| Linux Vulkan | DMA-BUF with an optional sync FD | One RGB plane. The DRM fourcc must match RGBA8, BGRA8 or RGBA16F. The driver must support the allocation's format and modifier. Multi-plane YUV needs a conversion. |
| Linux GLES | EGLImage and optional EGLSync or sync FD | Requires a compatible display and EGL extensions. |
| macOS Metal | IOSurface with optional MTLSharedEvent | Requires a compatible surface format, dimensions and Metal device. |
| Windows D3D12 | NT shared DXGI handles with optional shared fence | Single-sample 2D texture. [Windows tests](windows-platform.md#repeat-the-checks) verify both the shared handle and fence. Raw D3D11 pointers and keyed mutexes need a host-specific bridge. |

These are imports into the renderer. They do not promise a zero-copy presentation path on every device. [Native tests](../tests/native.rs) exercise explicit producer lifetimes, validation and fallback paths. [Testing](testing.md) documents the device prerequisites.
