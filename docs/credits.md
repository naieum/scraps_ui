# Credits and licensing

## Upstream framework

[Scrakk-Team and the BamboUI contributors](https://github.com/Scrakk-Team/bamboui) created [BamboUI](https://bamboui.art/), the original C++ framework and renderer. scrapsUI is an independent Rust port of [BamboUI 0.0.1](https://github.com/Scrakk-Team/bamboui/tree/e884c61662c8fdb6d9f8746970a2a2143275a2c2), revision `e884c61662c8fdb6d9f8746970a2a2143275a2c2`.

Copyright 2026 BamboUI Contributors. The repository includes the [Apache 2.0 license](../LICENSE) and [notice](../NOTICE).

scrapsUI implements the runtime, view tree, controls, renderer, tools and examples in Rust. See [what changed from C++](compatibility.md) for the differences between the two APIs.

The following files and assets come from BamboUI.

- C headers, native binding declarations from the headers and the optional C++ interoperability fixture in `ffi/tests`
- 116 animation clips, 31 component manifests, scene and canvas presets and six SVG icons
- Scene3D shader prelude and post-processing presets
- HTML importer registry data

The upstream project includes visual components from [React Bits](https://github.com/DavidHDev/react-bits/blob/main/LICENSE.md) by David Haz. This repository excludes those sources and ported shaders.

The Rust port implements Aurora, Tilted Card, Shiny Text, Count Up, Spotlight Card, Dot Grid, Particles and Waves independently. It also uses independent WGSL for Aurora, Plasma, Orb, Galaxy and Ripple Grid. The appearance, parameter ranges and defaults can differ. The gallery adds its own Tidal Bloom shader and trefoil material.

## Raven

Oscar Soirey created [Raven](https://github.com/oscar-soirey/Raven), a GUI library written in C. Its support for docking, saved layouts and editable grids helped shape the [Workbench](workbench.md) feature list. The [comparison](raven.md) links to the source and tests reviewed. scrapsUI implements these features in Rust and ships no Raven code or assets.

## Fonts

- [Inter](https://github.com/rsms/inter), Copyright 2020 The Inter Project Authors. The variable font comes from [Google Fonts](https://github.com/google/fonts/tree/main/ofl/inter). See [Inter OFL](../assets/fonts/Inter-OFL.txt). The optional baked atlas contains coverage masks generated from this face by [bake_atlas](../examples/bake_atlas.rs).
- [Lilex](https://github.com/mishamyrt/Lilex), Copyright 2019 The Lilex Project Authors. Upstream BamboUI includes the regular and bold files. See [Lilex OFL](../assets/fonts/Lilex-OFL.txt).

Each font retains its SIL Open Font License 1.1. When redistributing bundled fonts, keep their copyright notices and license text.

## Rust dependencies

Cargo resolves dependencies under their individual licenses. See [Cargo.toml](../Cargo.toml) for the direct dependencies and [Cargo.lock](../Cargo.lock) for the versions used by this workspace. Use `cargo metadata --format-version 1` for package license metadata with your selected features and target. The optional binary distributions include license texts and source archive links. Look in `usr/share/licenses/scraps_ui_gallery_bin` in the Linux application, `Contents/Resources/Licenses` in the macOS application, or `licenses` in the Windows gallery and all host archives. [Additional license files](../packaging/licenses) cover pinned dependencies and the MinGW-w64 runtime used for Windows builds.
