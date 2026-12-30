# C and C++ hosts

The primary interface is the Rust crate. A C11 or C++17 application can also host the Rust renderer through `libscraps_ui_ffi`. This is a separate Cargo package. A normal Rust dependency never builds this shared library.

Include [`scraps_ui.h`](../include/scraps_ui.h) for the embedded C interface and the Rust extensions. The headers retain BamboUI’s `bamboo_*` names for source compatibility. If you used `libbamboo`, relink your host with `scraps_ui_ffi`.

| Interface | Header or module | Scope |
| --- | --- | --- |
| Rust | `scraps_ui::prelude` | [Multiple native windows](windows.md), application views and signals, input, rendering, embedding and direct wgpu access |
| Original embedded C ABI | [embedded_c.h](../include/bamboo/embedded_c.h) | Eight functions for a view callback, parent and child elements, text, pointer events and offscreen readback |
| Optional Rust host extensions for C or C++ | [embedded_rust.h](../include/bamboo/embedded_rust.h) | Data-defined components, view replacement, state queries, checked rendering, text, keys, scrolling and host requests |
| Plugin producer | [native_surface_c.h](../include/bamboo/native/native_surface_c.h) | A C, C++ or Rust library can contribute content to an existing Rust UI |

A C++ host can call both C headers directly. The original framework's C++ classes, headers and callbacks are a separate source interface. A C++ app using those classes will need to migrate its view code to Rust or use the embedded interface for new views. Do not load two different libraries exporting the same `bamboo_*` symbols into a single process.

## Run the hosts

On macOS or Linux, with a working GPU adapter and native compilers available, run these commands from the source workspace.

```bash
cargo build --locked -p scraps_ui_ffi
scripts/test-hosts.sh target/debug target/hosts
```

The [C host](../ffi/tests/embedded.c) uses an ordinary callback. The [C form](../ffi/tests/document.c) checks UTF-8 editing, state updates, document replacement, request handling and output buffer validation.

The [C++ example](../ffi/examples/counter.cpp) uses RAII and starts the counter at 40. It clicks the button, presses Space and writes the final count of 42 to a PPM image. To run it separately, use a C++17 compiler.

```bash
c++ -std=c++17 -Iinclude ffi/examples/counter.cpp -Ltarget/debug -lscraps_ui_ffi \
    "-Wl,-rpath,$PWD/target/debug" -o target/counter
target/counter target/count.ppm
```

![The C++ host after mouse and keyboard activation](images/cpp-counter.png)

## Use a local archive

The [packaging scripts](testing.md#packaging-checks) create archives for Linux x86-64, macOS arm64 and Windows x64 in `dist`. Each archive includes the compiled library and all three examples. After you build one, run the commands for your platform from `dist`.

```bash
# Arch Linux or another compatible x86-64 Linux system
tar -xzf scraps_ui_hosts-linux-x86_64-0.4.0.tar.gz
(cd scraps_ui_hosts-linux-x86_64-0.4.0 && scripts/test-hosts.sh lib build)

# Apple Silicon
tar -xzf scraps_ui_hosts-macos-arm64-0.4.0.tar.gz
(cd scraps_ui_hosts-macos-arm64-0.4.0 && scripts/test-hosts.sh lib build)
```

On macOS the library uses `@rpath/libscraps_ui_ffi.dylib`. When shipping a host app, copy the library to the app’s `Contents/Frameworks` directory and add `@executable_path/../Frameworks` to the executable’s runpath. The sample script uses the extracted archive’s absolute library directory for local testing.

On [Windows](windows-platform.md) use PowerShell with x64 MinGW-w64 GCC and G++ on your path. The [host script](../scripts/test-hosts.ps1) compiles all three consumers, copies the DLL beside them, and writes `build\count.ppm`.

```powershell
Expand-Archive .\scraps_ui_hosts-windows-x86_64-0.4.0.zip -DestinationPath .
Set-Location .\scraps_ui_hosts-windows-x86_64-0.4.0
.\scripts\test-hosts.ps1 -Library lib -Output build
```

Link MinGW applications with `lib\libscraps_ui_ffi.dll.a` and deploy `lib\scraps_ui_ffi.dll` beside the executable. The package includes `lib\scraps_ui_ffi.def` for generating an import library with a different linker. In an x64 Visual Studio developer prompt, the command is `lib.exe /def:lib\scraps_ui_ffi.def /machine:X64 /out:lib\scraps_ui_ffi.lib`. Compile the UTF-8 fixtures with `/utf-8` when using MSVC.

The host package is separate from the gallery. You do not have to install either package into system directories. For GPU setup see [Arch Linux and Omarchy](arch.md). The prebuilt library uses the windowless feature set. It needs a compatible GPU driver but can render without a desktop session.

## Host contract

1. Own one `BambooEmbedded*` on the thread that creates it. Do not call into a host concurrently or re-enter it from the build callback. Keep callbacks and user data valid through destruction. Never unwind a C++ exception across the ABI.
2. For a callback view, return a freshly allocated root or null. `bamboo_element_add_child` transfers ownership. The callback transfers its root to the host. Use `bamboo_element_destroy` only for unused elements you still own.
3. For a [document](tools.md#a-document), pass a NUL-terminated UTF-8 JSON string to `bamboo_embedded_create_document`. Declare initial entries in `state`. `bamboo_embedded_set_state` accepts a JSON value, so the C literal `"\"Ada\""` sets a string. A failed parse or invalid replacement returns zero and leaves the previous view intact.
4. Render once to establish bounds. Feed pointer coordinates in logical units. Use `bamboo_embedded_mouse` for the primary button. Use `bamboo_embedded_key` for navigation and shortcuts and `bamboo_embedded_text` for inserted text. Drain `bamboo_embedded_requests` regularly and decide how to handle host actions. A link or message is data for the host.
5. Choose a single clock. `bamboo_embedded_render` uses elapsed time. `bamboo_embedded_render_at` takes time in seconds, scale and buffer capacity. Both wait for a GPU readback of tightly packed, top-down, premultiplied RGBA8. Allocate at least four bytes per physical pixel and check for size overflow. Reuse the buffer each frame.
6. Check return values. `bamboo_last_error` returns the last diagnostic on this thread. State and request queries borrow thread-local UTF-8 storage. Copy a result you want to retain before the next query. Never free a returned string.
7. Destroy the host once with `bamboo_embedded_destroy`.

The C interface returns pixels in a CPU buffer. For a GPU-only path in an existing Rust app use [Embedded::encode_overlay](embedding.md). For native producer integration, see the [shared texture limits](compatibility.md#shared-textures).
