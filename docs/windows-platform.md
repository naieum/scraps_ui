# Windows desktop

## Run from source

Use 64-bit Windows, Rust 1.96 or newer, a native linker and a Direct3D 12 adapter. To add scrapsUI to an existing application, see [Cargo setup](getting-started.md). To run the examples, open PowerShell in the repository and choose a command.

```powershell
cargo run --locked --example windows
cargo run --locked --example gallery --features services,pdf
cargo run --locked --example workbench --features services,pdf -- --layout target\layout.json
```

The first command opens the poster editor and a preview. The second opens the gallery. For the F12 inspector, build `scraps_ui` with `cargo build --locked -p scraps_ui_cli` first.

## Try two windows in Workbench

1. Run the Workbench command above.
2. Double-click **Records** to open the grid in a second window.
3. Double-click a reading in the **2026** column.
4. Change the value and press Enter. The chart updates in the first window.
5. Close the main window.
6. Run the same command again. The layout file restores the panels and window positions. The sample readings reset.
7. Click **Dock** to return the grid to its tab group.

## Run a local archive

The repository contains source code. If you [build the Windows archives](#package-a-local-build), extract `scraps_ui_gallery-windows-x86_64-0.4.0.zip` from `dist`. This build has no code signature. Keep `scraps_ui.exe` next to `scraps_ui_gallery.exe` for the inspector.

Run one command at a time from the extracted directory. The Workbench example needs write access to save `layout.json`.

```powershell
.\scraps_ui_gallery.exe --workbench --layout .\layout.json
.\scraps_ui_gallery.exe --windows
.\scraps_ui_gallery.exe --page editor
```

For [C and C++ hosts](hosts.md#run-the-hosts), use `scraps_ui_hosts-windows-x86_64-0.4.0.zip`. Put `scraps_ui_ffi.dll` beside your executable. Your application owns the windows.

## Presentation

scrapsUI uses Direct3D 12 by default for its own Windows devices. A host that supplies an existing `wgpu` device controls its own backend. The `WGPU_BACKEND` environment variable overrides the default. Set `WGPU_ADAPTER_NAME` to a case-insensitive device-name substring to select a particular adapter. An unavailable named adapter is an error.

```powershell
$env:SCRAPS_UI_BENCH = '1'
.\scraps_ui_gallery.exe --workbench
Remove-Item Env:SCRAPS_UI_BENCH
```

The renderer normally presents through the window’s swap chain. Some sessions cannot create one. For example, [Microsoft documents a Session 0 restriction for DXGI](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgifactory-createswapchain).

If Direct3D 12 rejects the surface for an opaque window, scrapsUI can read the completed frame from the GPU. It then copies the frame to the Win32 client area with [GDI](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-stretchdibits). Each frame requires a GPU wait and a CPU copy. This path lacks swap-chain vsync and per-pixel transparency. Transparent windows require a working direct surface.

Use `WindowRenderer::uses_surface()` to check this path when driving a window yourself. If it returns `false`, use `WindowRenderer::draw` for presentation and leave surface textures to the renderer. With `SCRAPS_UI_BENCH=1` the fallback also reports its use on stderr. For headless rendering, use [Embedded](embedding.md) or the gallery’s `--workbench --capture` option.

### Tested configurations

The 0.3 x64 GNU build ran in a noninteractive Windows SSH session. The captures below predate the scrapsUI rename.

Direct3D 12 tests passed on an Intel UHD 630 and an NVIDIA GTX 1660 SUPER. Both adapters rendered frames, imported a shared texture and synchronized with the producer’s fence. The window tests used the GDI fallback and exercised opening two windows and restoring them in a new process. UI Automation found and invoked the controls. The Vulkan probe failed on this machine.

Direct3D 12 remains the default. A visible desktop swap chain, transparent windows and screen-reader speech still need an interactive check.

The two captures below come from the Windows GPU render targets in one process. The test moves **Records** to its own window, edits January from 52 to 81 and checks the chart in the first window. The second process restores the two windows and starts over with the sample data.

| Detached Records window | Updated chart in Workbench |
| --- | --- |
| ![The January reading changed to 81](images/dx12-edited-grid.png) | ![The chart shows January at 81](images/dx12-updated-chart.png) |

The Vulkan probe crashed in that session. Leave `WGPU_BACKEND` unset to use Direct3D 12. If your desktop uses an explicit Vulkan override and the process exits before the first frame, try `$env:WGPU_BACKEND = 'dx12'` in that PowerShell session.

## Repeat the checks

From the extracted gallery directory, these commands create short-lived test windows and write PNGs into new folders.

```powershell
.\scraps_ui_gallery.exe --workbench --verify save check\desk
.\scraps_ui_gallery.exe --workbench --verify restore check\desk
.\scraps_ui_gallery.exe --verify-tabs check\tabs
.\scraps_ui_gallery.exe --workbench --capture check\panels
```

Run the save and restore commands in order and use the same directory. The restore check redocks the grid and updates the layout file. Use a separate test folder to keep your own workspace intact.

Run the DXGI test from the source workspace. It creates a shared NT texture handle, reuses the resource with a shared fence and compares RGBA bytes from both imports.

```powershell
$env:WGPU_BACKEND = 'dx12'
cargo test --locked --test native dxgi_texture_and_fence -- --ignored --nocapture
```

To check accessibility, run the following from the source workspace. If you use a local archive, change the executable path. The script starts its own Workbench process, switches themes through UI Automation and invokes **Detach Records** by name. It finds the **Copy** and **Dock** buttons in the second window, redocks the grid and verifies **Copy** in the main window. It closes only the test process.

```powershell
cargo build --locked --example gallery --features services,pdf
.\scripts\test-windows-access.ps1 -Gallery .\target\debug\examples\gallery.exe
```

## Package a local build

The [Windows packaging script](../scripts/package-windows.py) uses the `x86_64-pc-windows-gnu` target, MinGW-w64, GNU objdump and Python 3. It checks exported symbols against the headers and writes both archives to `dist`. For a cross-compiled release, pass the build directory with `--artifacts`.

```powershell
python scripts/package-windows.py
```
