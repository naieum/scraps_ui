use crate::prelude::*;
use crate::scene3d::{Scene3D, SceneSurface};
use anyhow::Result;
use std::rc::Rc;
pub fn scene3d(scene: Scene3D) -> Element {
    scene_surface(Rc::new(SceneSurface::new(scene)), false, 0.)
}
pub fn scene_surface(surface: Rc<SceneSurface>, paused: bool, offset: f64) -> Element {
    div()
        .tag("scene3d")
        .size(360., 220.)
        .clip()
        .paint(move |ctx| {
            let hz = surface.scene.borrow().paint_hz;
            if !paused && hz > 0. {
                ctx.animate(hz);
                surface.set_time(offset + (ctx.age * hz).floor() as f64 / hz as f64);
            } else {
                surface.set_time(offset);
            }
            ctx.canvas
                .surface(ctx.id(), ctx.bounds, surface.clone(), [0.; 4]);
        })
}
pub fn build(_ui: &Ui, p: &Props) -> Result<Element> {
    let mut scene = Scene3D::named(p.string("preset"))?;
    if p.number("paint_hz") >= 0. {
        scene.paint_hz = p.number("paint_hz");
    }
    if p.number("resolution_scale") > 0. {
        scene.resolution_scale = p.number("resolution_scale");
    }
    scene.validate()?;
    Ok(scene_surface(
        Rc::new(SceneSurface::new(scene)),
        p.boolean("paused"),
        p.number("time_offset") as f64,
    )
    .size(p.number("width"), p.number("height"))
    .rounded(p.number("radius"))
    .opacity(p.number("opacity")))
}
