use crate::prelude::*;
use crate::shader::{Preset, ShaderSurface};
use anyhow::Result;
use std::rc::Rc;
pub fn shader_surface(surface: Rc<ShaderSurface>) -> Element {
    let interactive = surface.preset.manifest.pointer.interactive || surface.pointer_follow.get();
    let paint = surface.clone();
    let e = div()
        .tag("shader_surface")
        .size(320., 180.)
        .clip()
        .paint(move |c| {
            paint.advance(c.age as f64, c.theme);
            let hz = paint.preset.manifest.paint_hz;
            if !paint.paused.get() && hz > 0. {
                c.animate(hz);
            }
            c.canvas.surface(c.id(), c.bounds, paint.clone(), [0.; 4]);
        });
    if interactive {
        e.on_event(move |c, event| {
            surface.event(event, c.local / c.rect.extent().max(Vec2::ONE));
            c.repaint();
        })
    } else {
        e
    }
}
pub fn shader(id: &str) -> Result<Element> {
    Ok(shader_surface(Rc::new(ShaderSurface::named(id)?)))
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let mut preset = Preset::named(p.string("preset"))?;
    let m = &mut preset.manifest;
    if p.number("resolution_scale") > 0. {
        m.resolution_scale = p.number("resolution_scale").clamp(0.125, 4.);
    }
    if p.number("paint_hz") >= 0. {
        m.paint_hz = p.number("paint_hz");
    }
    let s = ShaderSurface::new(preset)?;
    if !p.string("texture").is_empty() {
        s.set_texture(Some(Image::load(p.string("texture"))?));
    }
    s.set_params(ui.theme, &crate::gpu::uniforms::params(p.string("params"))?)?;
    s.paused.set(p.boolean("paused"));
    s.pointer_follow.set(p.boolean("pointer_follow"));
    if p.number("time_override") >= 0. {
        s.time_override.set(Some(p.number("time_override")));
    }
    s.time_offset.set(p.number("time_offset"));
    s.speed.set(p.number("time_speed"));
    Ok(shader_surface(Rc::new(s))
        .size(p.number("width"), p.number("height"))
        .rounded(p.number("radius"))
        .opacity(p.number("opacity")))
}
