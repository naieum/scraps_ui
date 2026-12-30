use super::*;

fn gif_demo() -> Animation {
    use ::image::{Delay, Frame, Rgba, RgbaImage, codecs::gif::GifEncoder};
    let mut data = vec![];
    {
        let mut encoder = GifEncoder::new(&mut data);
        for i in 0..20 {
            let image = RgbaImage::from_fn(96, 96, |x, y| {
                let pos = vec2(x as f32 - 47.5, y as f32 - 47.5);
                let ring = pos.length();
                let mut color = rgb(0x0d1623);
                for j in 0..10 {
                    let dot =
                        Vec2::from_angle((j as f32 * 0.2 + i as f32 * 0.1) * std::f32::consts::PI)
                            * 30.;
                    if dot.distance(pos) < (3. + j as f32 * 0.5) {
                        color = rgb(0x5865fa).mix(MINT, j as f32 / 9.);
                    }
                }
                if ring < 9. {
                    color = MINT;
                }
                Rgba(color.bytes())
            });
            encoder
                .encode_frame(Frame::from_parts(
                    image,
                    0,
                    0,
                    Delay::from_numer_denom_ms(60, 1),
                ))
                .unwrap();
        }
    }
    Animation::gif(&data).unwrap()
}
fn drag(ui: &Ui) -> Element {
    let t = ui.theme();
    let state = ui.signal("side", false);
    let side = state.get();
    row().gap(14.).children([false, true].map(|right| {
        let v = state.clone();
        div()
            .size(165., 144.)
            .rounded(16.)
            .border(1., t.border)
            .bg(t.bg)
            .center()
            .drop_target("cards")
            .paint_above(move |c| {
                if c.interaction.drop_target {
                    c.canvas.stroke_rect(c.bounds, 16., 2., t.primary);
                }
            })
            .on_event(move |_, event| {
                if matches!(event, Event::Drop(_)) {
                    v.set(right);
                }
            })
            .child(if side == right {
                draggable(
                    div()
                        .size(116., 70.)
                        .center()
                        .rounded(12.)
                        .bg(t.primary)
                        .child(title("Drag me", 15., t.primary_fg)),
                    "sample-card",
                    "cards",
                )
            } else {
                label("Drop here", 14., t.fg_muted)
            })
    }))
}
fn example(ui: &Ui, id: &str) -> Element {
    let t = ui.theme();
    let p = Props::new().set("key", format!("sample/{id}"));
    let build = |props| ui.component(id, props);
    match id {
        "base" | "containers" => build(p.set("padding", 24).set("gap", 12))
            .size(330., 170.)
            .bg(t.bg)
            .rounded(14.)
            .child(title("A stack of elements", 18., t.fg))
            .child(label("16 points between columns", 13., t.fg_muted))
            .child(
                row().gap(16.).children(
                    [t.primary, t.success, t.danger]
                        .map(|color| div().flex_1().h(24.).rounded(6.).bg(color)),
                ),
            ),
        "button" => {
            let clicks = ui.signal("demo-count", 0usize);
            let num = clicks.clone();
            col()
                .items_center()
                .gap(15.)
                .child(
                    build(p.set("value", "Add one")).on_click(move |_| clicks.update(|v| *v += 1)),
                )
                .child(label("", 17., t.fg).mono().bind_text(num))
        }
        "checkbox" | "switch" => row()
            .gap(11.)
            .items_center()
            .child(build(p.set("checked", true)))
            .child(label("Show notifications", 15., t.fg)),
        "input" => build(p.set("placeholder", "Type a message")).w(320.),
        "multilineinput" => build(p.set("placeholder", "Write a few lines…")).w(368.),
        "code_editor" => build(
            p.set("value", include_str!("../../hello.rs"))
                .set("language", "rust"),
        )
        .w(pct(90.)),
        "markdown" => col()
            .size(pct(88.), pct(88.))
            .scroll_y()
            .child(markdown(ui, files::GUIDE).shrink(0.)),
        "terminal" => terminal(&files::echo(ui)).size(pct(90.), pct(85.)),
        "select" => build(
            p.set("options", serde_json::json!(["Rust", "WGSL", "Markdown"]))
                .set("value", "Rust"),
        ),
        "text" => build(
            p.set("value", "Select **bold**, *italic* and 'regular' text.")
                .set("markdown", true)
                .set("selectable", true)
                .set("size", 19),
        ),
        "icon" => row().gap(19.).children(
            ["home", "heart", "settings", "search", "user"]
                .map(|name| icon(name, 32., t.primary).unwrap()),
        ),
        "slider" => build(
            p.set("value", 25)
                .set("range", true)
                .set("upper_value", 65)
                .set("show_ticks", true)
                .set("tick_count", 11)
                .set("width", 322),
        ),
        "colorpicker" => build(
            p.set("value", "#64e6b4")
                .set("show_alpha", true)
                .set("compact", ui.size.y < 680.),
        ),
        "shapes" => build(
            p.set("shape", "polygon")
                .set("sides", 6)
                .set("angle", 30)
                .set("fill", "primary")
                .set("width", 168)
                .set("height", 168),
        ),
        "count_up" => build(
            p.set("to", 12580)
                .set("replay_on_hover", true)
                .set("size", 52),
        ),
        "shiny_text" => build(p.set("text", "Shine on").set("size", 46)),
        "tooltip" => tooltip(primary("Hover here", t), "A tooltip anchored to a button"),
        "overlay" => primary("Open dialog", t).key("dialog").on_click(move |c| {
            c.show_overlay(
                overlay(
                    card(t)
                        .p(24.)
                        .gap(20.)
                        .child(title("Modal overlay", 20., t.fg))
                        .child(
                            primary("Dismiss", t)
                                .key("dismiss")
                                .on_click(|c| c.dismiss()),
                        ),
                ),
                true,
            );
        }),
        "contextmenu" => {
            let selection = ui.signal("menu", String::from("Right-click here"));
            let names = ["Copy", "Paste", "Rename"];
            context_menu(
                div()
                    .size(234., 100.)
                    .center()
                    .bg(t.bg)
                    .rounded(13.)
                    .border(1., t.border)
                    .child(label("", 16., t.fg).bind_text(selection.clone())),
                names.map(MenuItem::new).to_vec(),
                move |_, i| selection.set(format!("Selected {}", names[i])),
            )
        }
        "resize" => split(
            Axis::Horizontal,
            ui.signal("resize", 0.42),
            div().bg(t.bg).rounded(14.).center().child(text("Left")),
            div()
                .bg(t.surface_alt)
                .rounded(14.)
                .center()
                .child(text("Right")),
        )
        .size(pct(78.), 170.),
        "dragdrop" => drag(ui),
        "titlebar" => build(
            p.set("title", "Drag this title bar")
                .set("show_close", false),
        )
        .w(pct(80.))
        .border(1., t.border),
        "effects" => div()
            .size(pct(90.), pct(86.))
            .clip()
            .rounded(16.)
            .center()
            .child(shader("plasma").unwrap().absolute().inset(0.).size_full())
            .child(
                build(p.set("kind", "liquid_glass").set("blur", 6))
                    .size(230., 125.)
                    .rounded(30.)
                    .center()
                    .child(title("Liquid glass", 23., Color::WHITE)),
            ),
        "scroll" => virtual_list(100_000, 36., move |i, c| {
            let r = c.bounds;
            if i % 2 == 0 {
                c.canvas.rect(r, 6., t.surface_alt);
            }
            c.canvas.label(
                vec2(16., r.y + 7.),
                format!("Virtual row {}", i + 1),
                14.,
                t.fg,
            );
        })
        .w(pct(76.))
        .h(pct(82.))
        .bg(t.bg),
        "gifviewer" => gif(
            ui.state.get_or_init("generated-gif", gif_demo).peek(),
            Fit::Contain,
        )
        .size(192., 192.)
        .rounded(17.),
        "imagecontainer" => image(
            Image::svg(include_bytes!("../assets/icon.svg"), Some((512, 512))).unwrap(),
            Fit::Contain,
        )
        .size(220., 220.),
        "dynamicimage" => {
            let texture = ui
                .state
                .get_or_init("demo-texture", || Some(Image::icon("heart", 190).unwrap()));
            let set = texture.clone();
            let n = ui.signal("texture-index", 0usize);
            col()
                .gap(22.)
                .items_center()
                .child(
                    dynamic_image(texture, Fit::Contain)
                        .size(128., 128.)
                        .bg(MINT)
                        .p(16.)
                        .rounded(18.),
                )
                .child(primary("Change image", t).on_click(move |_| {
                    let idx = n.update(|i| {
                        *i = (*i + 1) % 3;
                        *i
                    });
                    set.replace(Some(
                        Image::icon(["heart", "home", "user"][idx], 190).unwrap(),
                    ));
                }))
        }
        "native_surface" => {
            let model = ui
                .state
                .get_or_init("native_surface/sample/native_surface", equalizer::surface)
                .peek();
            col().items_center().gap(24.).child(build(p)).child(label(
                format!("{} · C ABI", model.metadata().name),
                13.,
                t.fg_muted,
            ))
        }
        _ => build(p),
    }
}

fn properties(ui: &Ui, m: &scraps_ui::Manifest) -> Element {
    let t = ui.theme();
    let q = ui.signal("prop-search", String::new());
    let term = q.get().to_lowercase();
    let items = m
        .props
        .iter()
        .filter(|(k, _)| k.contains(&term))
        .map(|(k, v)| (k.clone(), v.kind.clone(), v.default.to_string()))
        .collect::<Vec<_>>();
    let list = virtual_list(items.len(), 34., move |i, c| {
        let r = c.bounds;
        if i % 2 == 0 {
            c.canvas.rect(r, 6., t.bg);
        }
        let (key, kind, value) = &items[i];
        let style = TextStyle::new(13., t.fg).mono().single_line();
        for (x, w, name, fg) in [
            (0.0, 0.56, key, t.fg),
            (0.56, 0.18, kind, t.primary),
            (0.74, 0.26, value, t.fg_muted),
        ] {
            let cell = Rect::new(11. + r.w * x, r.y + 7., r.w * w - 12., 20.);
            c.canvas.scope(|p| {
                p.clip(cell);
                p.text(cell, Text::styled(name.clone(), style.clone()), fg);
            });
        }
    })
    .key(format!("defaults/{}/{term}", m.id));
    col()
        .p(18.)
        .gap(14.)
        .flex_1()
        .child(input(q, "Filter properties").h(37.).key("search-props"))
        .child(
            row()
                .child(caption(t, "Property").pl(11.).w(pct(56.)))
                .child(caption(t, "Type").pl(11.).w(pct(18.)))
                .child(caption(t, "Default").pl(11.)),
        )
        .child(list.flex_1())
}
pub fn catalog(ui: &Ui) -> Element {
    let t = ui.theme();
    let selected = ui.signal("component", "colorpicker".to_owned());
    let ids = ui
        .components
        .manifests()
        .map(|m| m.id.clone())
        .collect::<Vec<_>>();
    let small = compact(ui);
    let tight = small || ui.size.y < 505.;
    let props = ui.signal("show-props", false);
    let showing = props.get();
    let p = props.clone();
    let left = library(
        ui,
        "catalog",
        "Components",
        selected.clone(),
        ids,
        move || p.set(false),
    );
    if small && ui.signal("browse/catalog", false).get() {
        return left;
    }
    let id = selected.get();
    let spec = ui.components.manifest(&id).unwrap();
    let count = spec.props.len();
    let name = spec.name.clone();
    let top = row()
        .items_center()
        .h(if tight { 50. } else { 68. })
        .shrink(0.)
        .px(if tight { 10. } else { 20. })
        .gap(if tight { 8. } else { 12. })
        .child_if(small, || browse(ui, "catalog", "Browse components"))
        .child(
            title(name, if small { 16. } else { 20. }, t.fg)
                .min_w(0.)
                .ellipsis(),
        )
        .child(spacer())
        .child(
            row()
                .px(12.)
                .h(34.)
                .gap(8.)
                .items_center()
                .rounded(8.)
                .bg(t.surface_alt)
                .hover_bg(t.border)
                .child(glyph(if showing { "prev" } else { "code" }, 16., t.primary))
                .child_if(ui.size.x >= 435., || {
                    label(
                        if showing {
                            "Live example".into()
                        } else {
                            format!("{count} properties")
                        },
                        13.,
                        t.fg,
                    )
                })
                .key("properties")
                .on_click(move |_| props.set(!showing)),
        )
        .child_if(ui.size.x >= 295., || {
            small_button(t, "copy", "Copy component ID")
                .key("copy-id")
                .on_click({
                    let id = id.clone();
                    move |c| c.copy(id.clone())
                })
        });
    let stage = if showing {
        properties(ui, spec)
    } else {
        col()
            .scroll_y()
            .flex_1()
            .bg(t.bg.mix(t.surface, 0.35))
            .key(format!("live/{id}"))
            .child(
                col()
                    .size_full()
                    .min_h(218.)
                    .shrink(0.)
                    .center()
                    .child(example(ui, &id).max_w(pct(98.))),
            )
    };
    let meta = row()
        .px(22.)
        .gap(12.)
        .h(49.)
        .items_center()
        .shrink(0.)
        .child(dot(t.primary))
        .child(label(id, 13., t.fg_muted).mono())
        .child(spacer())
        .child(label(format!("v{}", spec.version), 12., t.fg_muted).mono());
    row().gap(20.).child_if(!small, || left).child(
        card(t)
            .flex_1()
            .child(top)
            .child(separator(t))
            .child(stage)
            .child_if(!tight, || separator(t))
            .child_if(!tight, || meta),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use scraps_ui::TextSystem;
    #[test]
    fn every_component_has_a_working_preview_and_reference() -> Result<()> {
        let mut rt = Runtime::with_text(palette(true), |ui| catalog(ui), TextSystem::new(false));
        let ids = rt
            .ui
            .components
            .manifests()
            .map(|m| m.id.clone())
            .collect::<Vec<_>>();
        let value = rt.ui.signal("component", String::new());
        let properties = rt.ui.signal("show-props", false);
        let mut stamp = 0.;
        for id in ids {
            value.set(id.clone());
            for show in [false, true] {
                properties.set(show);
                stamp += 0.5;
                rt.frame(vec2(1000., 650.), 1., stamp)
                    .with_context(|| format!("render {id}"))?;
                let nodes = rt.inspect_tree();
                let errors = nodes
                    .iter()
                    .filter(|n| n.tag == "component_error")
                    .collect::<Vec<_>>();
                assert!(errors.is_empty(), "{id}: {errors:?}");
                assert!(rt.bounds("properties").is_some());
                if id == "native_surface" && !show {
                    let surface = rt
                        .ui
                        .state
                        .get::<NativeSurface>("native_surface/sample/native_surface")
                        .unwrap()
                        .peek();
                    assert_eq!(surface.last_error(), None);
                    assert_eq!(surface.mode(), scraps_ui::native::Mode::Primitives);
                }
            }
        }
        Ok(())
    }
}
