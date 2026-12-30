use crate::gpu::uniforms::params;
use crate::prelude::*;
use anyhow::Result;
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let t = ui.theme;
    let mut e = div();
    let n = |k| p.number(k);
    let kind = p.string("kind");
    if matches!(kind, "blur" | "vibrancy" | "liquid_glass") && n("blur") > 0. {
        let mut b = Effect::blur(n("blur"));
        if p.has("mask_top") || p.has("mask_bottom") {
            b.params[0][1] = n("mask_top");
            b.params[0][2] = n("mask_bottom");
        }
        e = e.backdrop(b);
    }
    match kind {
        "blur" => (),
        "vibrancy" => {
            e = e.backdrop(Effect::color(
                n("vibrancy_brightness"),
                n("vibrancy_contrast"),
                n("vibrancy_saturation"),
                0.,
                p.color("vibrancy_tint", t, t.surface)
                    .opacity(n("vibrancy_tint_opacity")),
            ))
        }
        "liquid_glass" => {
            e = e.backdrop(Effect::glass_style(p, t, ""));
        }
        "grain" => {
            e = e.effect(Effect::grain(
                n("intensity"),
                n("grain_scale"),
                n("speed"),
                n("dither"),
            ))
        }
        "border_beam" => {
            let mut effect = Effect::beam(
                p.color("beam_from", t, t.primary),
                p.color("beam_to", t, t.fg),
                n("radius"),
            );
            effect.params[0] = [
                n("border_width"),
                n("beam_speed"),
                n("beam_angle").to_radians(),
                n("beam_softness"),
            ];
            effect.params[3] = [n("radius"), n("glow"), n("glow_strength"), n("beam_amount")];
            e = e.effect(effect);
        }
        "custom" | "post_process" => {
            e = e.effect(Effect::preset(
                p.string("custom_effect"),
                t,
                &params(p.string("custom_params"))?,
            )?)
        }
        _ => anyhow::bail!("unknown effect kind {kind}"),
    }
    Ok(e)
}
