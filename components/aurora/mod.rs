use crate::prelude::*;
use anyhow::Result;
use serde_json::json;
use std::rc::Rc;
pub fn aurora() -> Element {
    shader("aurora").expect("built-in aurora").tag("aurora")
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let mut preset = crate::shader::Preset::named("aurora")?;
    if !p.boolean("intro") {
        preset.manifest.time.intro_ms = 0.;
    }
    if p.number("paint_hz") >= 0. {
        preset.manifest.paint_hz = p.number("paint_hz");
    }
    preset.manifest.pointer.interactive = p.boolean("mouse_interaction");
    let s = ShaderSurface::new(preset)?;
    let mut params = json!({
        "flip":i32::from(p.string("direction")=="bottom"),"light_mode":i32::from(p.boolean("light_mode")),
        "height":p.number("wave_height"),"color_count":p.number("stop_count")
    });
    for k in [
        "color_stop_1",
        "color_stop_2",
        "color_stop_3",
        "color_stop_4",
        "color_stop_5",
        "amplitude",
        "blend",
        "speed",
        "scale",
        "glow",
        "brightness",
        "layers",
    ] {
        params[k] = p.get(k).cloned().unwrap_or_default();
    }
    for (k, alias) in [
        ("color_stop_1", "color_a"),
        ("color_stop_2", "color_b"),
        ("color_stop_3", "color_c"),
    ] {
        if !p.string(alias).is_empty() {
            params[k] = json!(p.string(alias));
        }
    }
    if p.number("intensity") >= 0. {
        params["brightness"] = json!(p.number("intensity"));
    }
    s.set_params(ui.theme, &params)?;
    s.paused.set(p.boolean("paused"));
    Ok(shader_surface(Rc::new(s))
        .size(p.number("width"), p.number("height"))
        .opacity(p.number("opacity"))
        .rounded(p.number("radius")))
}
