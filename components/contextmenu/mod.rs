use super::shared;
use crate::prelude::*;
use anyhow::Result;
use std::rc::Rc;

#[derive(Clone, Debug, Default)]
pub struct MenuItem {
    pub title: String,
    pub shortcut: String,
    pub disabled: bool,
    pub separator: bool,
    pub selected: bool,
    pub icon: Option<Image>,
}
impl MenuItem {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            title: label.into(),
            ..Default::default()
        }
    }
    pub fn separator() -> Self {
        Self {
            separator: true,
            ..Default::default()
        }
    }
    pub fn shortcut(mut self, s: impl Into<String>) -> Self {
        self.shortcut = s.into();
        self
    }
    pub fn disabled(mut self, v: bool) -> Self {
        self.disabled = v;
        self
    }
}
pub fn menu(
    items: Vec<MenuItem>,
    t: Theme,
    select: impl Fn(&mut EventCtx<'_>, usize) + 'static,
) -> Element {
    styled(items, t, &Props::new(), select)
}
pub(super) fn styled(
    items: Vec<MenuItem>,
    t: Theme,
    p: &Props,
    select: impl Fn(&mut EventCtx<'_>, usize) + 'static,
) -> Element {
    let select = Rc::new(select);
    let mut panel = col()
        .tag("contextmenu")
        .min_w(p.positive("min_width", 180.))
        .gap(shared::num(p, "gap", 2.))
        .p(shared::num(p, "padding", 5.))
        .bg(p.color("background", t, t.surface))
        .corners(shared::corners(p, 11.));
    panel = super::part::decorate_shadow(panel, p, t, Some(Shadow::lg(t)));
    if p.number("width") > 0. {
        panel = panel.w(p.number("width"));
    }
    if !p.has("border") || p.boolean("border") {
        panel = panel.border(
            shared::num(p, "border_width", 1.),
            p.color("border_color", t, t.border),
        );
    }
    let enabled = Rc::new(
        items
            .iter()
            .enumerate()
            .filter_map(|(i, v)| (!v.separator && !v.disabled).then_some(i))
            .collect::<Vec<_>>(),
    );
    for (i, item) in items.into_iter().enumerate() {
        if item.separator {
            panel = panel.child(
                col()
                    .h(p.positive("separator_height", 9.))
                    .justify_center()
                    .child(div().h(1.).bg(p.color("separator_color", t, t.border))),
            );
            continue;
        }
        let (f, enabled) = (select.clone(), enabled.clone());
        let mut cell = row()
            .role(Role::MenuItem)
            .items_center()
            .shrink(0.)
            .h(p.positive("item_height", 32.))
            .px(p.positive("item_padding", 10.))
            .gap(p.positive("item_icon_gap", 8.))
            .rounded(shared::num(p, "item_radius", 6.))
            .bg(if item.selected {
                p.color("selected_background", t, t.primary.opacity(0.15))
            } else {
                p.color("item_background", t, Color::TRANSPARENT)
            })
            .hover_bg(p.color("item_hover_background", t, t.surface_alt))
            .disabled(item.disabled)
            .on_click(move |ctx| f(ctx, i))
            .on_event(move |ctx, e| {
                let Event::KeyDown(k) = e else {
                    return;
                };
                let Some(j) = enabled.iter().position(|v| *v == i) else {
                    return;
                };
                let dst = match k {
                    Key::Down => (j + 1) % enabled.len(),
                    Key::Up => (j + enabled.len() - 1) % enabled.len(),
                    Key::Home => 0,
                    Key::End => enabled.len() - 1,
                    _ => return,
                };
                if let Some((prefix, _)) = ctx.key.rsplit_once('/') {
                    ctx.focus(format!("{prefix}/{}", enabled[dst]));
                }
                ctx.stop();
            });
        if p.boolean("item_border") {
            cell = cell.border(
                shared::num(p, "item_border_width", 1.),
                p.color("item_border_color", t, t.border),
            );
        }
        if let Some(img) = item.icon {
            let color = p.color("item_icon_color", t, t.fg);
            let size = p.positive("item_icon_size", 15.);
            cell = cell.child(div().size(size, size).paint(move |ctx| {
                ctx.canvas
                    .image_tinted(ctx.bounds, &img, Fit::Contain, [0.; 4], Some(color))
            }));
        }
        cell = cell
            .label(&item.title)
            .child(
                text(item.title)
                    .weight(shared::weight(p.string("item_weight")))
                    .text_color(p.color("item_text_color", t, t.fg))
                    .text_size(p.positive("item_text_size", 14.))
                    .ellipsis(),
            )
            .child(spacer());
        if item.selected {
            cell = cell.child(text("✓").text_color(t.primary));
        }
        if !item.shortcut.is_empty() {
            cell = cell.child(
                text(item.shortcut)
                    .text_color(p.color("item_shortcut_color", t, t.fg_muted))
                    .text_size(p.positive("item_shortcut_size", 11.)),
            );
        }
        panel = panel.child(cell);
    }
    panel
}
/// Positions a menu inside the viewport and dismisses it on outside click or Escape.
pub fn popup(
    ctx: &mut EventCtx<'_>,
    position: Vec2,
    width: f32,
    items: Vec<MenuItem>,
    f: impl Fn(&mut EventCtx<'_>, usize) + 'static,
) {
    popup_styled(ctx, position, width, items, &Props::new(), f);
}
pub(super) fn popup_styled(
    ctx: &mut EventCtx<'_>,
    position: Vec2,
    width: f32,
    items: Vec<MenuItem>,
    style: &Props,
    f: impl Fn(&mut EventCtx<'_>, usize) + 'static,
) {
    let width = width.max(100.).min((ctx.window.x - 12.).max(1.));
    let h = (items
        .iter()
        .map(|v| if v.separator { 11. } else { 34. })
        .sum::<f32>()
        + 10.)
        .min((ctx.window.y - 12.).max(1.));
    let p = position
        .min(ctx.window - vec2(width, h) - Vec2::splat(6.))
        .max(Vec2::splat(6.));
    let panel = styled(items, ctx.theme, style, move |c, i| {
        c.dismiss();
        f(c, i);
    })
    .min_w(0.)
    .size(width, h)
    .at(p.x, p.y)
    .scroll_y();
    let scrim = div().size_full().inset(0.).on_event(|ctx, e| {
        if matches!(e, Event::Click | Event::ContextMenu) {
            ctx.dismiss();
            ctx.stop();
        }
    });
    ctx.show_overlay(scrim.child(panel), true);
}
pub fn context_menu(
    element: Element,
    items: Vec<MenuItem>,
    f: impl Fn(&mut EventCtx<'_>, usize) + 'static,
) -> Element {
    let f = Rc::new(f);
    element.on_event(move |ctx, e| {
        if *e == Event::ContextMenu {
            let f = f.clone();
            popup(ctx, ctx.pointer, 210., items.clone(), move |c, i| f(c, i));
            ctx.stop();
        }
    })
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    Ok(styled(
        shared::string_list(p, "items")
            .into_iter()
            .map(MenuItem::new)
            .collect(),
        ui.theme,
        p,
        |ctx, i| ctx.change(Change::Index(i)),
    ))
}
