use super::{
    contextmenu::{MenuItem, popup_styled},
    shared,
};
use crate::prelude::*;
use anyhow::Result;
use std::rc::Rc;
pub fn select<S: Into<String>>(
    value: Signal<String>,
    options: impl IntoIterator<Item = S>,
) -> Element {
    styled(
        value,
        options.into_iter().map(Into::into).collect(),
        Props::new(),
    )
}
fn styled(value: Signal<String>, options: Vec<String>, p: Props) -> Element {
    let semantic = value.clone();
    let options = Rc::new(options);
    let values = options.clone();
    let label = value.clone();
    let change = value.clone();
    let gap = shared::num(&p, "menu_offset", 6.);
    let menu_style = Props::new().set("selected_background", p.string("selected_background"));
    let size = p.positive("chevron_size", 14.);
    let mark = super::icon::glyph(p.string("chevron"), size).ok();
    let fallback = if p.string("placeholder").is_empty() {
        "Choose…"
    } else {
        p.string("placeholder")
    }
    .to_owned();
    let mut e = div()
        .tag("select")
        .accessible(move |a| a.node.set_value(semantic.peek()))
        .size(p.positive("width", 200.), p.positive("height", 40.))
        .rounded(shared::num(&p, "radius", 8.))
        .shrink(0.)
        .on_click(move |ctx| {
            if options.is_empty() {
                return;
            }
            let v = value.clone();
            let key = ctx.key.to_owned();
            let items = options
                .iter()
                .map(|s| MenuItem {
                    selected: *s == v.peek(),
                    ..MenuItem::new(s.clone())
                })
                .collect();
            let values = options.clone();
            let y = if ctx.bounds.bottom() + gap + (options.len() * 34 + 10) as f32 > ctx.window.y
                && ctx.bounds.y > ctx.window.y * 0.5
            {
                ctx.bounds.y - gap - (options.len() * 34 + 10) as f32
            } else {
                ctx.bounds.bottom() + gap
            };
            popup_styled(
                ctx,
                vec2(ctx.bounds.x, y),
                ctx.bounds.w,
                items,
                &menu_style,
                move |c, i| {
                    v.set(values[i].clone());
                    c.send(&key, Event::Change(Change::Text(values[i].clone())));
                },
            );
        })
        .on_event(move |ctx, e| {
            let Event::KeyDown(key) = e else {
                return;
            };
            if values.is_empty() {
                return;
            }
            let i = values.iter().position(|x| *x == change.peek()).unwrap_or(0);
            let dst = match key {
                Key::Down => (i + 1) % values.len(),
                Key::Up => (i + values.len() - 1) % values.len(),
                Key::Home => 0,
                Key::End => values.len() - 1,
                _ => return,
            };
            change.set(values[dst].clone());
            ctx.change(values[dst].clone());
            ctx.stop();
        });
    e.disabled = p.boolean("disabled");
    e.paint(move |ctx| {
        let t = ctx.theme;
        let r = ctx.bounds;
        ctx.canvas.box_style(
            r,
            shared::corners(&p, 8.),
            p.color("background", t, t.surface)
                .mix(t.surface_alt, ctx.interaction.hover),
            p.color("border_color", t, t.border),
            shared::num(&p, "border_width", 1.),
        );
        let s = label.get();
        let empty = s.is_empty();
        let fg = if empty {
            p.color("placeholder_color", t, t.fg_muted)
        } else {
            p.color("text_color", t, t.fg)
        };
        let mut style = TextStyle::new(p.positive("text_size", 14.), fg).single_line();
        style.weight = shared::weight(p.string("weight"));
        let padding = shared::num(&p, "chevron_padding", 10.);
        let x = shared::num(&p, "padding_x", 12.);
        ctx.canvas.text(
            Rect::new(
                x,
                (r.h - style.height()) * 0.5,
                (r.w - x - size - padding - 4.).max(0.),
                style.height(),
            ),
            Text::styled(if empty { fallback.clone() } else { s }, style),
            fg,
        );
        let center = vec2(r.w - padding - size * 0.5, r.h * 0.5);
        let color = p.color("chevron_color", t, t.fg_muted);
        if let Some(img) = &mark {
            return super::icon::glyph_at(ctx, img, center, size, color);
        }
        ctx.canvas.polyline(
            &[
                center + vec2(-4., -2.) * size / 14.,
                center + vec2(0., 2.) * size / 14.,
                center + vec2(4., -2.) * size / 14.,
            ],
            size * 0.11,
            color,
        );
    })
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let element = styled(
        p.signal(
            ui,
            ui.state_key("select", p),
            "value",
            p.string("value").to_owned(),
        ),
        shared::string_list(p, "options"),
        p.clone(),
    );
    Ok(super::part::decorate_shadow(element, p, ui.theme, None))
}
