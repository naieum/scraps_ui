use anyhow::{Context, Result};
use scraps_ui::{
    Renderer, TextSystem,
    animation::{Driver, PRESETS},
    prelude::*,
};
fn sample(ui: &Ui, id: &str) -> Result<Element> {
    let mut p = Props::new().set("key", "sample");
    match id {
        "markdown" => {
            p = p.set(
                "source",
                "# Notes\nA **bold** word and :heart:.\n\n|Item|Value|\n|---|---|\n|View|Rust|",
            )
        }
        "terminal" => {
            ui.signal("terminal/sample", Terminal::default())
                .peek()
                .feed("\x1b[32m$ \x1b[0mready");
        }
        "input" | "text" | "multilineinput" => p = p.set("value", "Example"),
        "code_editor" => {
            p = p
                .set("value", "fn main() {\n    println!(\"hello\");\n}")
                .set("language", "rs")
        }
        "dynamicimage" => {
            ui.signal("dynamicimage/sample", Some(Image::icon("heart", 64)?));
        }
        "imagecontainer" => p = p.set("src", include_str!("../assets/icons/home.svg")),
        "overlay" | "contextmenu" => p = p.set("visible", true),
        _ => (),
    }
    let mut e = ui.create(id, p)?;
    if matches!(
        id,
        "base" | "containers" | "scroll" | "overlay" | "effects" | "dragdrop"
    ) {
        e = e.child(text("View"));
    }
    Ok(e)
}
#[test]
fn validates_every_manifest_and_builds_every_default() -> Result<()> {
    let ui = Ui::default();
    assert_eq!(ui.components.manifests().len(), 39);
    let mut count = 0;
    for manifest in ui.components.manifests() {
        let id = &manifest.id;
        let widget = ui
            .create(id, Props::new())
            .with_context(|| format!("default {id}"))?;
        assert_eq!(&widget.tag, id);
        for (key, prop) in &manifest.props {
            let invalid = if prop.kind == "string" {
                serde_json::json!(0)
            } else {
                serde_json::json!("bad")
            };
            assert!(
                ui.components
                    .resolve(id, Props::new().set(key, invalid))
                    .is_err()
            );
            count += 1;
        }
    }
    println!("validated {count} property schemas");
    assert!(count > 1900);
    Ok(())
}
#[test]
#[ignore = "requires WebGPU"]
fn mount_and_render_catalog() -> Result<()> {
    let mut renderer = Renderer::headless()?;
    let target = renderer.gpu.target(480, 360)?;
    let mut host = Runtime::with_text(Theme::dark(), |_| div(), TextSystem::new(false));
    for m in Ui::default().components.manifests() {
        let id = m.id.clone();
        let widget = sample(&host.ui, &id)?.size(390., 270.);
        host.set_view(move |_| col().center().child(widget.clone()));
        for t in [0., 0.6] {
            host.render(&mut renderer, &target, 1., t)
                .with_context(|| format!("render {id}"))?;
            assert!(host.bounds("sample").unwrap().extent().is_finite(), "{id}");
        }
        if !matches!(id.as_str(), "gifviewer" | "native_surface" | "contextmenu") {
            assert!(!host.canvas.is_empty(), "{id} emitted no display list");
        }
    }
    Ok(())
}
#[test]
#[ignore = "requires WebGPU"]
fn render_css_catalog() -> Result<()> {
    let mut renderer = Renderer::headless()?;
    let target = renderer.gpu.target(320, 240)?;
    let mut host = Runtime::with_text(Theme::dark(), |_| div(), TextSystem::new(false));
    for &(id, _) in PRESETS {
        let clip = Clip::named(id)?;
        if !clip.is_css() {
            continue;
        }
        let playback = Playback::new(clip).driver(Driver::Manual(Signal::new(0.37)));
        host.set_view(move |_| {
            col().center().child(
                text("CSS")
                    .bg(0x556699)
                    .size(150., 90.)
                    .play(playback.clone()),
            )
        });
        host.render(&mut renderer, &target, 1., 0.)
            .with_context(|| format!("render {id}"))?;
    }
    Ok(())
}
