use super::*;
mod knots;
pub use knots::scene;
mod clips;
pub use clips::motion;
pub mod files;
pub use files::editor;
mod catalog;
mod equalizer;
pub use catalog::catalog;

fn caption(t: Theme, text: &str) -> Element {
    label(text.to_uppercase(), 11., t.fg_muted)
        .weight(640)
        .letter_spacing(1.1)
}
fn section(t: Theme, heading: &str, extra: Element) -> Element {
    row()
        .h(42.)
        .shrink(0.)
        .items_center()
        .gap(12.)
        .child(title(heading, 25., t.fg))
        .child(spacer())
        .child(extra)
}
pub fn surfaces(ui: &Ui) -> Element {
    const NAMES: [(&str, &str); 6] = [
        ("plasma", "Plasma"),
        ("orb", "Orb"),
        ("waves", "Waves"),
        ("galaxy", "Galaxy"),
        ("aurora", "Aurora"),
        ("ripple_grid", "Ripple grid"),
    ];
    let t = ui.theme();
    let fx = ui.signal("post", "Original".to_owned());
    let filter = fx.get();
    let selected = ui.signal("selected/surface", None::<usize>);
    let only = selected.get();
    let small = compact(ui);
    let columns = if only.is_some() || ui.size.x < 410. {
        1
    } else if small {
        2
    } else {
        3
    };
    let rows = if only.is_some() { 1 } else { 6 / columns };
    let controls = row()
        .items_center()
        .gap(12.)
        .child_if(ui.size.x > 480., || label("Post effect", 13., t.fg_muted))
        .child(
            select(
                fx,
                ["Original", "Bloom", "Dither", "CRT", "Blur", "Monochrome"],
            )
            .key("effect")
            .w(if ui.size.x < 320. {
                (ui.size.x - 99.).max(116.)
            } else {
                165.
            })
            .h(37.),
        );
    let layout = div()
        .flex_1()
        .grid_cols(columns)
        .grid_rows(rows)
        .gap(if small { 10. } else { 18. });
    let grid = layout.children(
        NAMES
            .iter()
            .enumerate()
            .filter(|(i, _)| only.is_none_or(|j| j == *i))
            .map(|(i, &(id, name))| {
                let target = selected.clone();
                let art = if id == "waves" {
                    ui.component(
                        id,
                        Props::new()
                            .set("background_color", "#0b1323")
                            .set("line_color", "#639dfa")
                            .set("accent_color", "#6bfcce")
                            .set("spacing", 8),
                    )
                } else {
                    let handle = ui
                        .state
                        .get_or_init(format!("shader/{id}"), || {
                            Rc::new(ShaderSurface::named(id).unwrap())
                        })
                        .peek();
                    shader_surface(handle)
                }
                .size_full()
                .key(format!("preview/{id}"))
                .rounded(0.);
                let art = match filter.as_str() {
                    "Original" => art,
                    "Blur" => art.effect(Effect::blur(3.)),
                    "Monochrome" => art.effect(Effect::color(1., 1., 0., 0., Color::TRANSPARENT)),
                    name => art.effect(Effect::named(&name.to_ascii_lowercase()).unwrap()),
                };
                let toggle = small_button(
                    t,
                    if only.is_some() { "contract" } else { "expand" },
                    if only.is_some() {
                        "All surfaces"
                    } else {
                        "Expand"
                    },
                )
                .key(format!("zoom/{id}"))
                .on_click(move |_| target.set(if only.is_some() { None } else { Some(i) }));
                card(t)
                    .min_h(0.)
                    .min_w(0.)
                    .child(div().flex_1().clip().child(art))
                    .child(
                        row()
                            .h(if small { 44. } else { 58. })
                            .px(if small { 10. } else { 15. })
                            .gap(10.)
                            .items_center()
                            .shrink(0.)
                            .child(title(name, 16., t.fg))
                            .child(spacer())
                            .child_if(!small || only.is_some(), || {
                                caption(
                                    t,
                                    if id == "waves" {
                                        "Canvas 2D"
                                    } else if id == "orb" {
                                        "2 passes"
                                    } else {
                                        "WGSL"
                                    },
                                )
                            })
                            .child(toggle),
                    )
            }),
    );
    col()
        .gap(if small { 8. } else { 18. })
        .child(if ui.size.x < 320. {
            row()
                .items_center()
                .h(41.)
                .child(label("Effect", 14., t.fg))
                .child(spacer())
                .child(controls)
        } else {
            section(t, "Surfaces", controls)
        })
        .child(
            col()
                .scroll_y()
                .flex_1()
                .child(grid.min_h(rows as f32 * if only.is_some() { 155. } else { 180. })),
        )
}

fn browse(ui: &Ui, key: &'static str, help: &str) -> Element {
    let toggle = ui.signal(format!("browse/{key}"), false);
    small_button(ui.theme(), "search", help)
        .label(help)
        .bg(ui.theme().surface_alt)
        .key(format!("browse/{key}"))
        .on_click(move |_| toggle.set(true))
}

fn library(
    ui: &Ui,
    key: &'static str,
    heading: &str,
    current: Signal<String>,
    ids: Vec<String>,
    on_select: impl Fn() + 'static,
) -> Element {
    let t = ui.theme();
    let small = compact(ui);
    let show = ui.signal(format!("browse/{key}"), false);
    let q = ui.signal(format!("filter/{key}"), String::new());
    let filter = q.get().trim().to_lowercase().replace(' ', "_");
    let ids = ids
        .iter()
        .filter(|id| id.to_lowercase().contains(&filter))
        .collect::<Vec<_>>();
    let on_select = Rc::new(on_select);
    let mut list = col().gap(3.).p(10.).shrink(0.);
    if ids.is_empty() {
        list = list.child(label("No matches", 14., t.fg_muted).m(10.));
    }
    for id in &ids {
        let selected = current.get() == **id;
        let id = (*id).to_owned();
        let v = current.clone();
        let reset = on_select.clone();
        let close = show.clone();
        let (group, item) = id.rsplit_once('/').unwrap_or(("", &id));
        let fg = if selected { t.primary } else { t.fg };
        let row = row()
            .key(format!("choose/{id}"))
            .h(if group.is_empty() { 38. } else { 54. })
            .px(11.)
            .items_center()
            .gap(6.)
            .rounded(8.)
            .hover_bg(t.surface_alt)
            .when(selected, |el| el.bg(t.primary.opacity(0.11)))
            .child(
                col()
                    .gap(1.)
                    .flex_1()
                    .child(label(item.replace('_', " "), 14., fg).ellipsis())
                    .child_if(!group.is_empty(), || label(group, 11., t.fg_muted).mono()),
            )
            .child_if(selected, || glyph("next", 15., t.primary))
            .on_click(move |_| {
                v.set(id.clone());
                close.set(false);
                reset();
            });
        list = list.child(row);
    }
    card(t)
        .w(if ui.size.x < 960. { 231. } else { 271. })
        .when(small, |e| e.full_width())
        .shrink(0.)
        .child(
            col()
                .p(if small { 10. } else { 17. })
                .gap(if small { 8. } else { 16. })
                .shrink(0.)
                .child(
                    row()
                        .items_center()
                        .child_if(small, || {
                            small_button(t, "prev", "Back to preview")
                                .mr(10.)
                                .key(format!("back/{key}"))
                                .on_click(move |_| show.set(false))
                        })
                        .child(title(heading, 19., t.fg))
                        .child(spacer())
                        .child(label(ids.len().to_string(), 13., t.primary).mono()),
                )
                .child(
                    input(q, format!("Search {}", heading.to_lowercase()))
                        .key(format!("filter/{key}"))
                        .h(38.),
                ),
        )
        .child(separator(t))
        .child(
            col()
                .flex_1()
                .scroll_y()
                .key(format!("scroll/{key}/{filter}"))
                .child(list),
        )
}
