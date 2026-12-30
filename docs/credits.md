# Credits and licensing

## Upstream framework

This is an independent Rust port of [Scrakk-Team/BamboUI](https://github.com/Scrakk-Team/bamboui/tree/e884c61662c8fdb6d9f8746970a2a2143275a2c2), version 0.0.1, revision `e884c61662c8fdb6d9f8746970a2a2143275a2c2`. Copyright 2026 BamboUI Contributors. The repository includes the [Apache 2.0 license](../LICENSE) and [notice](../NOTICE).

The port implements the runtime, retained view tree, controls, renderer, shader surface host, device integration, tools and examples in Rust. The two frameworks have separate APIs. See [the original source](https://github.com/Scrakk-Team/bamboui) for the C++ implementation.

These files and assets follow the upstream distribution.

- C headers, native binding declarations from the headers and the optional C++ interoperability fixture in `ffi/tests`
- 116 animation clips, 31 component manifests, scene and canvas presets and six SVG icons
- Scene3D shader prelude and post-processing presets
- HTML importer registry data

The upstream project includes visual components from [React Bits](https://github.com/DavidHDev/react-bits/blob/main/LICENSE.md) by David Haz. This repository excludes those sources and ported shaders.

The Rust port implements Aurora, Tilted Card, Shiny Text, Count Up, Spotlight Card, Dot Grid, Particles and Waves independently. It also uses independent WGSL for Aurora, Plasma, Orb, Galaxy and Ripple Grid. The appearance, parameter ranges and defaults can differ. The gallery adds its own Tidal Bloom shader and trefoil material.

## Fonts

- [Inter](https://github.com/rsms/inter), Copyright 2020 The Inter Project Authors. The variable font comes from [Google Fonts](https://github.com/google/fonts/tree/main/ofl/inter). See [Inter OFL](../assets/fonts/Inter-OFL.txt). The optional baked atlas contains coverage masks generated from this face by [bake_atlas](../examples/bake_atlas.rs).
- [Lilex](https://github.com/mishamyrt/Lilex), Copyright 2019 The Lilex Project Authors. Upstream BamboUI includes the regular and bold files. See [Lilex OFL](../assets/fonts/Lilex-OFL.txt).

Each font retains its SIL Open Font License 1.1. When redistributing bundled fonts, keep their copyright notices and license text.

## Rust dependencies

Cargo resolves dependencies under their individual licenses. See [Cargo.toml](../Cargo.toml) for the direct dependencies and [Cargo.lock](../Cargo.lock) for the versions used by this workspace. Use `cargo metadata --format-version 1` for package license metadata with your selected features and target. The optional binary distributions include license texts and source archive links. Look in `usr/share/licenses/bamboui-gallery-bin` in the Linux application, `Contents/Resources/Licenses` in the macOS application, or `licenses` in the Windows gallery and all host archives. [Additional license files](../packaging/licenses) cover pinned dependencies and the MinGW-w64 runtime used for Windows builds.
