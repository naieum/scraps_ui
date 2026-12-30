use anyhow::Result;
use scraps_ui::{TextSystem, components::slider::Scale, prelude::*};
fn runtime(f: impl FnMut(&mut Ui) -> Element + 'static) -> Runtime {
    Runtime::with_text(Theme::dark(), f, TextSystem::new(false))
}
fn frame(rt: &mut Runtime, t: f64) -> Result<()> {
    rt.frame(vec2(640., 480.), 1., t)?;
    Ok(())
}

#[test]
fn slider_range_keyboard_and_pointer() -> Result<()> {
    let lo = Signal::new(10.);
    let hi = Signal::new(70.);
    let (a, b) = (lo.clone(), hi.clone());
    let mut r = runtime(move |_| {
        col().child(
            Slider::new(a.clone(), 0., 100., 5.)
                .range(b.clone(), 12.)
                .element()
                .key("s"),
        )
    });
    frame(&mut r, 0.)?;
    r.click(vec2(8., 14.));
    assert_eq!(lo.get(), 0.);
    r.handle(Input::key(Key::End));
    assert_eq!(lo.get(), 55.);
    r.handle(Input::key(Key::Tab));
    r.handle(Input::key(Key::Right));
    assert_eq!(hi.get(), 75.);
    r.handle(Input::key(Key::End));
    assert_eq!(hi.get(), 100.);
    r.handle(Input::Wheel(vec2(0., 24.)));
    assert_eq!(hi.get(), 95.);
    frame(&mut r, 0.1)?;
    assert!(!r.stats.built && !r.stats.layout);
    Ok(())
}
#[test]
fn snapping_and_range_constraints() {
    for step in [0., 0.1, 2., 8., 131.] {
        let s = Scale::new(-23., 106., step);
        assert_eq!(s.snap(s.max), s.max);
        for i in -60..160 {
            for index in [0, 1] {
                let [a, b] = s.set([12., 63.], index, i as f32, 13.);
                assert!(a >= s.min && b <= s.max && b - a >= 12.999);
            }
        }
    }
    assert_eq!(Scale::new(4., 4., 1.).fraction(4.), 0.);
}
#[test]
fn manifest_controls_and_bindings() -> Result<()> {
    let mut r = runtime(|ui| {
        let checked = ui.signal("on", false);
        let val = checked.clone();
        col()
            .child(
                ui.component("button", Props::new().set("key", "toggle"))
                    .on_click(move |_| val.update(|b| *b = !*b)),
            )
            .child(switch(checked.clone()).key("switch"))
            .child(checkbox(checked.clone()).key("check"))
            .child(text("").bind_text(checked).key("label"))
    });
    frame(&mut r, 0.)?;
    for (i, key) in ["toggle", "switch", "check"].iter().enumerate() {
        assert!(r.click_key(key));
        frame(&mut r, 0.2 + i as f64)?;
        assert_eq!(
            &*r.element("label").unwrap().text.as_ref().unwrap().value,
            if i % 2 == 0 { "true" } else { "false" }
        );
        assert!(!r.stats.built);
    }
    assert!(
        r.ui.create("button", Props::new().set("width", false))
            .is_err()
    );
    Ok(())
}

#[test]
fn anchored_menu_and_keyboard_selection() -> Result<()> {
    let selection = Signal::new("One".to_owned());
    let s = selection.clone();
    let log = Signal::new(String::new());
    let out = log.clone();
    let mut rt = runtime(move |_| {
        col().child(
            select(s.clone(), ["One", "Two", "Three"])
                .key("menu")
                .on_change({
                    let out = out.clone();
                    move |_, change| {
                        if let Change::Text(s) = change {
                            out.set(s.clone());
                        }
                    }
                }),
        )
    });
    frame(&mut rt, 0.)?;
    rt.click_key("menu");
    frame(&mut rt, 0.05)?;
    assert_ne!(rt.focused(), Some("menu"));
    rt.handle(Input::key(Key::Down));
    rt.handle(Input::key(Key::Enter));
    frame(&mut rt, 0.1)?;
    assert_eq!(selection.get(), "Two");
    assert_eq!(log.get(), "Two");
    assert_eq!(rt.focused(), Some("menu"));
    rt.click_key("menu");
    frame(&mut rt, 0.6)?;
    rt.handle(Input::key(Key::Escape));
    frame(&mut rt, 0.7)?;
    assert_eq!(rt.focused(), Some("menu"));
    Ok(())
}
#[test]
fn drag_group_and_split_handle() -> Result<()> {
    let dropped = Signal::new(false);
    let d = dropped.clone();
    let mut rt = runtime(move |_| {
        row().child(div().w(180.).draggable("file", "file")).child(
            div().w(240.).drop_target("file").on_event({
                let d = d.clone();
                move |_, e| {
                    if let Event::Drop(event) = e {
                        d.set(event.key == "file" && event.after);
                    }
                }
            }),
        )
    });
    frame(&mut rt, 0.)?;
    rt.handle(Input::Pointer(vec2(30., 10.)));
    rt.handle(Input::Mouse(Button::Primary, true));
    rt.handle(Input::Pointer(vec2(250., 400.)));
    rt.handle(Input::Mouse(Button::Primary, false));
    assert!(dropped.get());
    let ratio = Signal::new(0.5);
    let v = ratio.clone();
    let mut rt = runtime(move |_| {
        split(
            Axis::Horizontal,
            v.clone(),
            div().key("left"),
            div().key("right"),
        )
    });
    frame(&mut rt, 0.)?;
    let width = rt.bounds("left").unwrap().w;
    rt.handle(Input::Pointer(vec2(320., 150.)));
    rt.handle(Input::Mouse(Button::Primary, true));
    rt.handle(Input::Pointer(vec2(370., 150.)));
    rt.handle(Input::Mouse(Button::Primary, false));
    frame(&mut rt, 0.02)?;
    assert!((rt.bounds("left").unwrap().w - width - 50.).abs() < 0.1);
    assert!(!rt.stats.built && rt.stats.layout);
    Ok(())
}
#[test]
fn input_preedit_commit_undo_and_reload() -> Result<()> {
    let v = Signal::new(String::new());
    let edit = v.clone();
    let mut rt = runtime(move |_| col().child(input(edit.clone(), "enter").key("field")));
    frame(&mut rt, 0.)?;
    rt.focus("field");
    rt.handle(Input::Preedit("漢".into(), Some((0, 3))));
    frame(&mut rt, 0.1)?;
    assert_eq!(v.get(), "");
    assert!(rt.ime_rect.is_some());
    rt.handle(Input::Commit("漢".into()));
    rt.handle(Input::Text("字".into()));
    frame(&mut rt, 0.2)?;
    assert_eq!(v.get(), "漢字");
    rt.request_build();
    frame(&mut rt, 0.3)?;
    let cmd = Modifiers {
        meta: true,
        ..Default::default()
    };
    rt.handle(Input::shortcut(Key::Char("z".into()), cmd));
    assert_eq!(v.get(), "漢");
    rt.handle(Input::shortcut(Key::Char("a".into()), cmd));
    rt.handle(Input::shortcut(Key::Char("c".into()), cmd));
    assert!(rt.requests().contains(&Request::Copy("漢".into())));
    rt.handle(Input::Paste("abc\r\ndef".into()));
    assert_eq!(v.get(), "abc def");
    Ok(())
}
#[test]
fn editor_position_and_read_only() -> Result<()> {
    let v = Signal::new("fn main() {\n    // €\n}".to_owned());
    let editor = Editor::code(v.clone(), "rust").read_only(true);
    let cursor = editor.cursor.clone();
    let mut rt = runtime(move |_| col().child(editor.clone().element().key("edit")));
    frame(&mut rt, 0.)?;
    rt.focus("edit");
    rt.handle(Input::key(Key::Down));
    rt.handle(Input::key(Key::End));
    rt.handle(Input::Text("test".into()));
    assert_eq!(cursor.get().line, 2);
    assert_eq!(cursor.get().column, 9);
    assert_eq!(cursor.get().column_bytes, 10);
    assert!(!v.get().contains("test"));
    assert!(!scraps_ui::editor::highlight("const i: i32 = 100;", "rust", Theme::dark()).is_empty());
    Ok(())
}

#[test]
fn motion_restarts_from_baseline_and_hits_follow_perspective() -> Result<()> {
    let mut rt = runtime(|ui| {
        col().child(ui.component(
            "tilted_card",
            Props::new().set("intro", false).set("key", "tilt"),
        ))
    });
    frame(&mut rt, 0.)?;
    let start = rt.bounds("tilt").unwrap();
    rt.handle(Input::Pointer(vec2(280., 190.)));
    for tick in 1..50 {
        frame(&mut rt, tick as f64 / 60.)?;
    }
    let tilted = rt.bounds("tilt").unwrap();
    assert!(
        tilted.w > start.w && tilted.w < start.w * 1.25,
        "{tilted:?}"
    );
    assert_eq!(rt.pick(vec2(273., 70.)), Some("tilt"));
    assert_ne!(rt.pick(vec2(400., 190.)), Some("tilt"));
    assert!(!rt.stats.layout && !rt.stats.built);
    rt.handle(Input::Leave);
    for tick in 50..100 {
        frame(&mut rt, tick as f64 / 60.)?;
    }
    assert!(rt.bounds("tilt").unwrap().extent().distance(start.extent()) < 0.15);
    Ok(())
}

#[test]
fn slider_formats_marks_and_compact_sizes() -> Result<()> {
    let mut s = Slider::new(Signal::new(0.5), 0., 1., 0.1);
    s.props = Props::new()
        .set("ticks", "0:Min, 0.5 = Half, 1, , x")
        .set("prefix", "$")
        .set("suffix", " USD");
    assert_eq!(s.format(0.5), "$0.5 USD");
    assert_eq!(s.format(1.), "$1 USD");
    assert_eq!(s.marks()[1].label, "Half");
    assert_eq!(s.marks().len(), 3);
    s.props = s.props.set("value_format", "%.2f%%");
    assert_eq!(s.format(0.5), "$0.50% USD");
    assert_eq!(s.format_with(|_| "Half".into()).format(0.5), "Half");
    let mut rt = runtime(|ui| {
        col().child(
            ui.component(
                "slider",
                Props::new()
                    .set("key", "compact")
                    .set("compact", true)
                    .set("root_bg_gradient_from", "#ff0000")
                    .set("root_bg_gradient_mid", "primary")
                    .set("root_bg_gradient_to", "#0000ff")
                    .set("root_opacity", 0.75)
                    .set("root_radius_tl", 7)
                    .set("root_border_beam", true),
            ),
        )
    });
    frame(&mut rt, 0.)?;
    let e = rt.element("compact").unwrap();
    assert_eq!(rt.bounds("compact").unwrap().extent(), vec2(180., 22.));
    assert_eq!(e.visual.opacity, Some(0.75));
    assert!(e.visual.beam.is_some());
    assert_eq!(e.visual.radii, [7., 0., 0., 0.]);
    assert!(matches!(&e.visual.fill,Brush::Linear{stops,..}if stops.len()==3));
    Ok(())
}
#[test]
fn slider_preserves_active_thumb_and_resets_both_ends() -> Result<()> {
    let a = Signal::new(20.);
    let b = Signal::new(70.);
    let s = Slider::new(a.clone(), 0., 100., 1.).range(b.clone(), 5.);
    let mut rt = runtime(move |_| col().child(s.clone().element().key("range")));
    frame(&mut rt, 0.)?;
    assert!(rt.focus("range"));
    rt.handle(Input::key(Key::Tab));
    rt.request_build();
    frame(&mut rt, 0.1)?;
    rt.handle(Input::key(Key::Right));
    assert_eq!(b.peek(), 71.);
    rt.click(vec2(40., 14.));
    frame(&mut rt, 0.2)?;
    rt.click(vec2(40., 14.));
    assert_eq!((a.peek(), b.peek()), (0., 100.));
    Ok(())
}

#[test]
fn hex_input_preserves_alpha_and_hue_survives_black() -> Result<()> {
    let color = Signal::new(rgba(0x336699, 64));
    let picker = ColorPicker::new(color.clone()).named("swatch").with_alpha();
    let emitted = Signal::new(Vec::<Change>::new());
    let log = emitted.clone();
    let mut rt = runtime(move |ui| {
        let log = log.clone();
        col().child(
            picker
                .clone()
                .element(ui.theme)
                .on_change(move |_, v| log.update(|l| l.push(v.clone()))),
        )
    });
    frame(&mut rt, 0.)?;
    assert!(rt.focus("swatch.hex"));
    rt.handle(Input::shortcut(
        Key::Char("a".into()),
        Modifiers {
            ctrl: true,
            ..Default::default()
        },
    ));
    rt.handle(Input::Text("ff0080".into()));
    rt.handle(Input::key(Key::Enter));
    assert_eq!(color.peek().bytes(), [255, 0, 128, 64]);
    assert!(emitted.peek().iter().all(|v| matches!(v, Change::Color(_))));
    frame(&mut rt, 0.5)?;
    rt.click_key("swatch.copy");
    assert!(rt.requests().contains(&Request::Copy("#FF0080".into())));
    let field = rt.bounds("swatch.field").unwrap();
    rt.click(vec2(field.center().x, field.bottom() - 0.01));
    rt.focus("swatch.field");
    rt.handle(Input::key(Key::Home));
    rt.handle(Input::key(Key::Down));
    assert_eq!(color.peek().bytes(), [0, 0, 0, 64]);
    let hue = rt.bounds("swatch.hue").unwrap();
    rt.click(hue.origin() + vec2(hue.w / 3., hue.h * 0.5));
    rt.request_build();
    frame(&mut rt, 1.)?;
    rt.click(field.origin() + vec2(field.w * 0.98, 5.));
    assert!(color.peek().bytes()[1] > 240 && color.peek().bytes()[0] < 12);
    assert_eq!(color.peek().bytes()[3], 64);
    Ok(())
}
#[test]
fn picker_optional_parts_and_preset_columns() -> Result<()> {
    let mut r = runtime(|ui| {
        col().child(
            ui.component(
                "colorpicker",
                Props::new()
                    .set("key", "picker")
                    .set("compact", true)
                    .set("preset_columns", 2)
                    .set("show_hex", false)
                    .set("show_preview", true)
                    .set("show_gradient", false)
                    .set("presets", "#ff0,#f0f,invalid,#ffffff")
                    .set("panel_radius_tr", 5.)
                    .set("panel_shadow", false)
                    .set("copy_border_gradient_from", "primary")
                    .set("copy_border_gradient_to", "fg"),
            ),
        )
    });
    frame(&mut r, 0.)?;
    assert!(r.bounds("picker.hex").is_none() && r.bounds("picker.field").is_none());
    assert!(r.bounds("picker.preset.3").is_none());
    assert_eq!(r.bounds("picker.preview").unwrap().h, 24.);
    assert_eq!(r.bounds("picker.hue").unwrap().h, 14.);
    assert!(r.bounds("picker.preset.2").unwrap().y > r.bounds("picker.preset.1").unwrap().y);
    assert!(r.element("picker").unwrap().visual.shadows.is_empty());
    assert_eq!(r.element("picker").unwrap().visual.radii[1], 5.);
    assert_eq!(r.element("picker.copy").unwrap().visual.width, 1.);
    Ok(())
}

#[test]
fn manifest_splitter_resizes_and_survives_rebuilds() -> Result<()> {
    let mut rt = runtime(|ui| {
        row()
            .p(20.)
            .gap(4.)
            .child(div().key("left"))
            .child(
                ui.component(
                    "resize",
                    Props::new()
                        .set("key", "rail")
                        .set("handle", "hairline")
                        .set("line_thickness", 2)
                        .set("ratio", 0.3)
                        .set("min_a", 58)
                        .set("min_b", 85),
                ),
            )
            .child(div().key("right"))
    });
    frame(&mut rt, 0.)?;
    let rail = rt.bounds("rail").unwrap();
    assert_eq!(rail.w, 2.);
    assert!((rt.bounds("left").unwrap().w - 177.).abs() < 0.1);
    rt.handle(Input::Pointer(rail.center()));
    rt.handle(Input::Mouse(Button::Primary, true));
    rt.handle(Input::Pointer(rail.center() + vec2(100., 0.)));
    rt.handle(Input::Mouse(Button::Primary, false));
    frame(&mut rt, 0.1)?;
    assert!(!rt.stats.built && rt.stats.layout);
    assert!((rt.bounds("left").unwrap().w - 277.).abs() < 0.1);
    rt.request_build();
    frame(&mut rt, 0.2)?;
    assert!((rt.bounds("left").unwrap().w - 277.).abs() < 0.1);
    rt.handle(Input::key(Key::End));
    frame(&mut rt, 0.3)?;
    assert!((rt.bounds("left").unwrap().w - 505.).abs() < 0.1);
    assert!((rt.bounds("right").unwrap().w - 85.).abs() < 0.1);
    rt.handle(Input::key(Key::Home));
    frame(&mut rt, 0.4)?;
    assert!(
        (rt.bounds("left").unwrap().w - 58.).abs() < 0.1,
        "left {:?}, rail {:?}, right {:?}, focus {:?}, ratio {:?}",
        rt.bounds("left"),
        rt.bounds("rail"),
        rt.bounds("right"),
        rt.focused(),
        rt.element("rail").unwrap().splitter.as_ref().unwrap().ratio
    );
    Ok(())
}

#[test]
fn three_vertical_panes_respect_order_and_gaps() -> Result<()> {
    let mut rt = runtime(|ui| {
        col()
            .gap(1.)
            .child(div().key("a"))
            .child(splitter(Axis::Vertical, ui.signal("first", 0.5)))
            .child(div().key("b"))
            .child(splitter(Axis::Vertical, ui.signal("second", 0.25)))
            .child(div().key("c"))
    });
    frame(&mut rt, 0.)?;
    let unit = (480. - 4. - 2. * 12.) / 5.;
    for (key, height) in [("a", unit), ("b", unit), ("c", 3. * unit)] {
        assert!((rt.bounds(key).unwrap().h - height).abs() < 0.1, "{key}");
    }
    Ok(())
}

#[test]
fn manifest_decorations_and_overlay_order() -> Result<()> {
    let mut rt = runtime(|ui| {
        col()
            .child(
                ui.component(
                    "button",
                    Props::new()
                        .set("key", "styled")
                        .set("hover_text_color", "#330000")
                        .set("hover_border_color", "#000033")
                        .set("shadow", true)
                        .set("shadow_spread_x", 9)
                        .set("shadow_dy", -3),
                ),
            )
            .child(
                ui.component(
                    "overlay",
                    Props::new()
                        .set("index", 21)
                        .set("key", "top")
                        .set("gradient_to", "#ff0000"),
                ),
            )
            .child(ui.component(
                "overlay",
                Props::new().set("index", 19).set("key", "bottom"),
            ))
    });
    frame(&mut rt, 0.)?;
    let v = &rt.element("styled").unwrap().visual;
    assert_eq!(v.hover_text, Some(rgb(0x330000)));
    assert_eq!(v.hover_border, Some(rgb(0x000033)));
    assert_eq!(v.shadows[0].spread_xy, vec2(9., 0.));
    assert_eq!(v.shadows[0].offset.y, -3.);
    assert!(matches!(
        rt.element("top").unwrap().visual.fill,
        Brush::Linear { .. }
    ));
    assert_eq!(rt.pick(vec2(40., 40.)), Some("top"));
    Ok(())
}
