# scrapsUI

scrapsUI is an independent Rust port of [BamboUI](https://bamboui.art/), the C++ UI framework by [Scrakk-Team and the BamboUI contributors](https://github.com/Scrakk-Team/bamboui).

The `scraps_ui` crate handles layout, text, input and rendering with `wgpu`. You can let it open windows or draw into a texture your app owns.

[Build a counter](getting-started.md) with Cargo, or [run the examples](examples.md) from the repository. The [Rust API reference](https://naieum.github.io/scraps_ui/api/scraps_ui/) lists the types, methods and feature flags.

[![A shader preview with controls for color, motion and film grain](images/studio.png)](examples.md#gallery)

## Build an app

| I want to | Start with |
| --- | --- |
| Add scrapsUI to a Rust app | [Cargo setup and a first test](getting-started.md) |
| Make a reusable view or port a C++ view | [Components, state and events](views.md) |
| Find a control by name | [Component index](components.md) |
| Share data between windows | [Multiple native windows](windows.md) |
| Detach tabs, edit a table or save a layout | [Workbench](workbench.md) |
| Support screen readers and other languages | [Accessibility](workbench.md#screen-readers) and [localization](workbench.md#localization-and-right-to-left-layout) |

## Render and embed

| I want to | Start with |
| --- | --- |
| Use an existing `winit` event loop or `wgpu` device | [Embedding and input](embedding.md) |
| Draw with shaders, animate a view or render to a texture | [Renderer and animation](renderer.md) |
| Call the renderer from C or C++ | [Host library and headers](hosts.md) |
| Choose which dependencies to include | [Cargo features](features.md) |

## Run and inspect

- [Examples and screenshots](examples.md)
- [Arch Linux and Omarchy](arch.md)
- [macOS and Metal](macos.md)
- [Windows and Direct3D 12](windows-platform.md)
- [Inspector, live reload and the `scraps_ui` CLI](tools.md)
- [Tests, benchmarks and packaging](testing.md)

## Compare implementations

- [Update from `bamboui` 0.3](compatibility.md#updating-from-bamboui-03)
- [Differences from the C++ framework](compatibility.md)
- [Comparison with Oscar Soirey’s Raven](raven.md)
- [Credits and licenses](credits.md)
