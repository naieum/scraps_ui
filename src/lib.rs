//! scrapsUI is an independent Rust port of [BamboUI](https://bamboui.art/), the C++
//! framework by [Scrakk-Team and the BamboUI contributors](https://github.com/Scrakk-Team/bamboui).
//! It uses `wgpu` for rendering.
//!
//! [Guides](https://naieum.github.io/scraps_ui/) ·
//! [First app](https://naieum.github.io/scraps_ui/getting-started.html) ·
//! [Multiple windows](https://naieum.github.io/scraps_ui/windows.html) ·
//! [Embedding](https://naieum.github.io/scraps_ui/embedding.html) ·
//! [Source](https://github.com/naieum/scraps_ui) ·
//! [Credits](https://naieum.github.io/scraps_ui/credits.html)
//!
//! Start with [`prelude`]. A view produces an owned [`Element`] tree using
//! [`Ui`] for state, themes and component construction. Use [`Runtime`] for
//! input and layout, [`Embedded`] for a texture or host-owned command
//! encoder, or the `desktop` feature for a native window.
//!
//! ```no_run
//! # #[cfg(feature = "desktop")]
//! # fn main() -> scraps_ui::Result<()> {
//! use scraps_ui::prelude::*;
//! scraps_ui::run("My application", |ui| {
//!     let count = ui.signal("count", 0_u32);
//!     col![
//!         text("").bind_text(count.clone()).text_size(32.),
//!         primary("Add one", ui.theme())
//!             .on_click(move |_| count.update(|n| *n += 1)),
//!     ].center().gap(12.)
//! })
//! # }
//! # #[cfg(not(feature = "desktop"))]
//! # fn main() {}
//! ```
//!
//! [`Component`] is the extension point for typed Rust views.
//! [`components`] contains the built-in catalog. [`Canvas2D`],
//! [`gpu::GpuSurface`], [`shader`] and [`scene3d`] support custom rendering.
//! Use the [`wgpu`] and [`glam`] re-exports to keep host types compatible.
#![deny(unsafe_op_in_unsafe_fn)]

pub use accesskit;
pub mod accessibility;
pub use accessibility::{AccessAction, AccessCtx};
pub use anyhow;
pub use anyhow::{Error, Result};
pub use glam;
pub use serde_json;
pub use wgpu;
mod placement;
pub use placement::WindowPlacement;
pub mod dock;
pub use dock::{DockArea, DockLayout, DockNode, DockPosition, DockSplit, FloatingPanel};
pub mod component;
pub use component::Component;
#[cfg(feature = "desktop")]
pub use component::run;
pub mod identity;
pub mod localization;
pub mod media;
pub use localization::{Direction, FluentArgs, FluentValue, Locale};
pub mod paint;
pub mod text;
pub use identity::{AppIdentity, AppManifest};

pub use glam::{Vec2, vec2};
pub use media::{Animation, Image};
pub use paint::*;
pub use text::{Span, Text, TextAlign, TextStyle, TextSystem};

pub mod prelude {
    pub use crate::Embedded;
    pub use crate::components::{CanvasPreset, canvas};
    pub use crate::components::{
        ColorPicker, DynamicTexture, color_picker, dynamic_image, gif, icon, image,
    };
    pub use crate::components::{CountUp, aurora, count_up, shiny_text};
    pub use crate::components::{Markdown, block_editor, markdown, markdown_editor};
    pub use crate::components::{
        MenuItem, context_menu, draggable, menu, overlay, select, tooltip,
    };
    pub use crate::components::{
        Slider, VirtualColumn, base, button, checkbox, container, primary, range_slider, scroll,
        slider, switch, virtual_list,
    };
    pub use crate::components::{code_editor, input, multiline_input};
    pub use crate::components::{dot_grid, particles, waves};
    pub use crate::components::{inline, selectable, shape, split, splitter, titlebar};
    pub use crate::components::{spotlight_card, tilted_card, tilted_image};
    #[cfg(feature = "services")]
    pub use crate::services::{
        FileAction, FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel,
        TrayItem, TrayMenu, TrayStatus, notify,
    };
    pub use crate::{AccessAction, AccessCtx, accesskit};
    pub use crate::{
        Animation, BorderBeam, Brush, ClipPath, Color, Image, Rect, Shadow, Span, Text, TextStyle,
        Theme, Vec2, oklch, rgb, rgba, vec2,
    };
    #[cfg(feature = "desktop")]
    pub use crate::{App, LinuxDisplay, WindowHandle, WindowInfo, WindowManager, WindowOptions};
    pub use crate::{AppIdentity, AppManifest, LiveView, components::PartStyle};
    pub use crate::{
        Axis, BarMode, Button, Canvas, Canvas2D, Change, Cursor, Effect, Element, Event, EventCtx,
        Fit, Input, Key, Modifiers, MotionCtx, PaintCtx, Request, ScrollFrame, ScrollOptions,
        ScrollStyle, Shape, Signal, State, TextAlign, col, div, pct, row, spacer, text,
    };
    pub use crate::{
        Chart, ChartKind, ChartSeries, GraphEdge, GraphNode, GraphScene, NodeGraph, Timeline,
        TimelineClip, TimelineTrack,
    };
    pub use crate::{Clip, Easing, Playback, Transition};
    pub use crate::{Component, Props, Registry, Runtime, Ui};
    pub use crate::{CursorPosition, Editor, EditorSession};
    pub use crate::{DataGrid, GridCell, GridColumn, GridEdit, GridRow, GridSort};
    pub use crate::{Design, DesignPosition, Designer, Document, ViewNode};
    pub use crate::{DiffKind, DiffLine, DiffMode, DiffView, RichText};
    pub use crate::{Direction, FluentArgs, FluentValue, Locale};
    pub use crate::{DockArea, DockLayout, DockNode, DockPosition, DockSplit, WindowPlacement};
    pub use crate::{NativeSurface, components::native_surface};
    #[cfg(feature = "pdf")]
    pub use crate::{PdfDocument, PdfViewer};
    pub use crate::{
        Scene3D,
        components::{scene_surface, scene3d},
    };
    pub use crate::{
        ShaderSurface,
        components::{shader, shader_surface},
    };
    pub use crate::{Terminal, components::terminal};
    pub use accesskit::Role;
}
pub mod designer;
mod json_file;
pub use designer::{Design, DesignPosition, Designer};
pub mod grid;
pub use grid::{DataGrid, GridCell, GridColumn, GridEdit, GridRow, GridSort};
pub mod visuals;
pub use visuals::{
    Chart, ChartKind, ChartSeries, GraphEdge, GraphNode, GraphScene, NodeGraph, Timeline,
    TimelineClip, TimelineTrack,
};
pub mod gpu;
pub use gpu::{Gpu, Renderer};
pub mod canvas;
pub mod effect;
pub use canvas::{Canvas, Canvas2D, Fit, Shape};
pub use effect::Effect;
pub mod state;
pub use state::{Signal, State, untracked};
pub mod event;
pub use event::{
    Button, Change, Cursor, DropEvent, Event, EventCtx, Input, Interaction, Key, Modifiers, Request,
};
pub mod element;
pub mod scrollbar;
pub use element::{
    AUTO, Align, Axis, Element, Justify, Length, MotionCtx, PaintCtx, ScrollOptions, Style, col,
    div, pct, row, spacer, taffy, text,
};
pub use scrollbar::{BarMode, ScrollFrame, ScrollStyle};
pub mod components;
pub mod readers;
pub use readers::{DiffKind, DiffLine, DiffMode, DiffView, RichText};
#[cfg(feature = "pdf")]
pub use readers::{PdfDocument, PdfViewer};
pub mod registry;
pub use registry::{Manifest, Props, Registry, Ui};
pub mod devtools;
pub mod runtime;
pub use runtime::{FrameStats, NodeInfo, Runtime, UpdateMode};
pub mod embedded;
pub use embedded::Embedded;
#[cfg(feature = "desktop")]
pub mod app;
#[cfg(feature = "services")]
pub use app::services;
#[cfg(feature = "desktop")]
pub use app::{
    App, EventResponse, LinuxDisplay, WindowHandle, WindowInfo, WindowInput, WindowManager,
    WindowOptions, WindowRenderer,
};
#[cfg(feature = "desktop")]
pub use winit;
pub mod editor;
pub mod ime;
pub use editor::{CursorPosition, EditBuffer, Editor, EditorSession, Selection};
pub use ime::{ImeBackend, ImeConfig, ImeService};
pub mod scene3d;
pub use scene3d::Scene3D;
pub mod shader;
pub use shader::ShaderSurface;
pub mod terminal;
pub use terminal::Terminal;
pub mod native;
pub use native::NativeSurface;
pub mod animation;
pub use animation::{Clip, Easing, Playback, Transition};
pub mod document;
pub use document::{Document, ViewNode};
pub mod reload;
pub use reload::LiveView;
// Compile the public guides against the same feature set as consumers.
// Keep the prose in one place without adding public module names.
#[cfg(doctest)]
mod guide_examples {
    #[cfg(feature = "desktop")]
    #[doc = include_str!("../README.md")]
    mod quick_start {}
    #[cfg(feature = "desktop")]
    #[doc = include_str!("../docs/getting-started.md")]
    mod getting_started {}
    #[cfg(feature = "desktop")]
    #[doc = include_str!("../docs/arch.md")]
    mod linux {}
    #[cfg(feature = "desktop")]
    #[doc = include_str!("../docs/windows.md")]
    mod windows {}
    #[cfg(feature = "desktop")]
    #[doc = include_str!("../docs/workbench.md")]
    mod workbench {}
    #[doc = include_str!("../docs/views.md")]
    mod views {}
    #[doc = include_str!("../docs/components.md")]
    mod components {}
    #[doc = include_str!("../docs/renderer.md")]
    mod renderer {}
    #[doc = include_str!("../docs/embedding.md")]
    mod embedding {}
}
