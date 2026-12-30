use super::*;
use scraps_ui::shader::{HEADER, Preset};
use serde_json::{Value, json};

const COLORS: [(&str, [u32; 3]); 5] = [
    ("Lagoon", [0xe7ff9c, 0x21edc1, 0x3259ff]),
    ("Flare", [0xffefa6, 0xff7556, 0xbf1666]),
    ("Iris", [0x91f7ff, 0x9879ff, 0xfc4dbe]),
    ("Solar", [0xfff8d5, 0xffb932, 0xfb4021]),
    ("Frost", [0xebfff9, 0x83cfff, 0x5860ef]),
];
const STUDIES: [&str; 3] = ["Tidal bloom", "Iris field", "Solar folds"];

#[derive(Clone)]
struct Settings {
    palette: Signal<usize>,
    twist: Signal<f32>,
    density: Signal<f32>,
    speed: Signal<f32>,
    grain: Signal<bool>,
    interactive: Signal<bool>,
    variant: Signal<usize>,
    paused: Signal<bool>,
}
impl Settings {
    fn read(ui: &Ui) -> Self {
        Self {
            palette: ui.signal("swatch", 0),
            twist: ui.signal("twist", 60.),
            density: ui.signal("density", 46.),
            speed: ui.signal("speed", 1.),
            grain: ui.signal("grain", true),
            interactive: ui.signal("interactive", true),
            variant: ui.signal("variant", 0),
            paused: ui.signal("paused", false),
        }
    }
    fn uniforms(&self) -> Value {
        let [a, b, c] = COLORS[self.palette.get()].1.map(|c| rgb(c).hex());
        json!({"first":a,"second":b,"third":c,"twist":self.twist.get()/100.,"density":self.density.get()/100.,
             "grain":u32::from(self.grain.get()),"interactive":u32::from(self.interactive.get()),"variant":self.variant.get()})
    }
    fn reset(&self) {
        self.palette.set(0);
        self.twist.set(60.);
        self.density.set(46.);
        self.speed.set(1.);
        self.grain.set(true);
        self.interactive.set(true);
        self.variant.set(0);
        self.paused.set(false);
    }
    fn navigate(&self, dir: isize) {
        let idx = (self.variant.peek() as isize + dir).rem_euclid(STUDIES.len() as isize) as usize;
        self.variant.set(idx);
        self.palette.set([0, 2, 1][idx]);
        self.twist.set([60., 27., 78.][idx]);
        self.density.set([46., 72., 22.][idx]);
    }
}
fn art_button(id: &'static str, help: &str) -> Element {
    div()
        .size(39., 39.)
        .rounded(20.)
        .center()
        .bg(rgba(0x171f2e, 189))
        .border(1., rgba(0xffffff, 37))
        .hover_bg(rgb(0x2b3747))
        .child(glyph(id, 19., Color::WHITE))
        .tooltip(help, 0.6)
}
fn preview(ui: &Ui, s: Settings, expanded: bool) -> Element {
    let t = ui.theme();
    let small = compact(ui);
    let surface = ui
        .state
        .get_or_init("tide", || {
            let preset = Preset::parse(
                include_str!("assets/tide.json"),
                format!("{}\n{}", HEADER, include_str!("assets/tide.wgsl")),
            )
            .unwrap();
            Rc::new(ShaderSurface::new(preset).unwrap())
        })
        .peek();
    let settings = s.clone();
    let art = shader_surface(surface.clone())
        .key("tide")
        .size_full()
        .bind(move |_| {
            surface.set_params(t, &settings.uniforms()).unwrap();
            surface.speed.set(settings.speed.get());
            surface.paused.set(settings.paused.get());
        });
    let expand = ui.signal("expand", false);
    let paused = s.paused.get();
    let pause = s.paused.clone();
    let index = s.variant.get();
    let prev = s.clone();
    let top = row()
        .absolute()
        .left(if small { 14. } else { 22. })
        .right(if small { 14. } else { 22. })
        .top(if small { 14. } else { 20. })
        .items_center()
        .child(
            row()
                .items_center()
                .gap(8.)
                .bg(rgba(0x0b1420, 183))
                .border(1., rgba(0xffffff, 28))
                .px(12.)
                .h(30.)
                .rounded(15.)
                .child(dot(if paused { rgb(0xecba77) } else { MINT }))
                .child(
                    label(if paused { "PAUSED" } else { "LIVE" }, 11., rgb(0xdfefeb))
                        .letter_spacing(1.2)
                        .weight(680),
                ),
        )
        .child(spacer())
        .child_if(small && !expanded, || {
            let panel = ui.signal("studio/panel", false);
            art_button("sliders", "Edit parameters")
                .mr(8.)
                .key("studio/settings")
                .on_click(move |_| panel.set(true))
        })
        .child(
            art_button(
                if expanded { "contract" } else { "expand" },
                if expanded {
                    "Exit preview"
                } else {
                    "Expand preview"
                },
            )
            .key("expand")
            .on_click(move |_| expand.set(!expanded)),
        );
    let micro = ui.size.x < 316.;
    let bottom = row()
        .absolute()
        .left(if small { 14. } else { 27. })
        .right(if small { 14. } else { 24. })
        .bottom(if small { 14. } else { 24. })
        .items_center()
        .gap(10.)
        .when(micro, Element::justify_center)
        .child_if(!micro, || {
            col()
                .gap(3.)
                .child(
                    label(
                        format!("STUDY  0{}   /   03", index + 1),
                        11.,
                        rgb(0x95a5b7),
                    )
                    .weight(620)
                    .letter_spacing(1.36),
                )
                .child(title(
                    STUDIES[index],
                    if ui.size.x < 380. {
                        17.
                    } else if small {
                        22.
                    } else {
                        28.
                    },
                    Color::WHITE,
                ))
        })
        .child_if(!micro, spacer)
        .child(
            art_button("prev", "Previous study")
                .key("prev")
                .on_click(move |_| prev.navigate(-1)),
        )
        .child(
            art_button(
                if paused { "play" } else { "pause" },
                if paused { "Play" } else { "Pause" },
            )
            .key("pause")
            .on_click(move |_| pause.set(!paused)),
        )
        .child(
            art_button("next", "Next study")
                .key("next")
                .on_click(move |_| s.navigate(1)),
        );
    div()
        .flex_1()
        .bg(rgb(0x080d17))
        .clip()
        .when(!expanded, |e| e.rounded(16.).border(1., t.border))
        .child(art)
        .child(top)
        .child_if(micro, || {
            row()
                .absolute()
                .left(0.)
                .right(0.)
                .bottom(63.)
                .center()
                .pointer_events(false)
                .child(
                    title(STUDIES[index], 16., Color::WHITE)
                        .bg(rgba(0x0b1420, 190))
                        .px(10.)
                        .py(3.)
                        .rounded(9.),
                )
        })
        .child(bottom)
}
fn swatches(t: Theme, value: Signal<usize>) -> Element {
    let i = value.get();
    let swatches = row()
        .wrap()
        .justify_between()
        .children(COLORS.iter().enumerate().map(|(j, &(name, colors))| {
            let v = value.clone();
            let [a, b, c] = colors.map(rgb);
            div()
                .size(44., 44.)
                .key(format!("swatch/{j}"))
                .rounded(24.)
                .center()
                .tooltip(name, 0.3)
                .hover_bg(t.surface_alt)
                .border(1.8, if j == i { t.fg } else { Color::TRANSPARENT })
                .child(div().size(34., 34.).rounded(18.).paint(move |ctx| {
                    let p = &mut *ctx.canvas;
                    let r = ctx.bounds;
                    p.ellipse(r, Brush::linear(a, c, 52.));
                    p.clip_rounded(r, [17.; 4]);
                    p.ellipse(Rect::new(-5., -11., 45., 38.), Brush::linear(a, b, 42.));
                }))
                .on_click(move |_| v.set(j))
        }));
    col()
        .gap(13.)
        .child(
            row()
                .items_center()
                .child(label("Palette", 14., t.fg))
                .child(spacer())
                .child(label(COLORS[i].0, 13., t.fg_muted)),
        )
        .child(swatches)
}
fn adjust(t: Theme, name: &str, id: &str, v: Signal<f32>, speed: bool) -> Element {
    let display = v.clone();
    let mut s = if speed {
        Slider::new(v, 0.1, 2., 0.05)
    } else {
        Slider::new(v, 0., 100., 1.)
    };
    s.props = s
        .props
        .set("show_bubble", false)
        .set("thumb_size", 15.)
        .set("track_height", 4.);
    let value = label("", 13., t.primary).mono().bind(move |e| {
        e.text.as_mut().unwrap().value = if speed {
            format!("{:.2}×", display.get())
        } else {
            format!("{:.0}%", display.get())
        }
        .into()
    });
    col()
        .gap(6.)
        .child(
            row()
                .items_center()
                .child(label(name, 14., t.fg))
                .child(spacer())
                .child(value),
        )
        .child(s.themed(t).label(name).full_width().h(22.).key(id))
}
fn settings(ui: &Ui, s: Settings) -> Element {
    let t = ui.theme();
    let reset = s.clone();
    let toggle = |name: &str, id: &str, v: Signal<bool>| {
        row()
            .items_center()
            .child(label(name, 14., t.fg))
            .child(spacer())
            .child(switch(v).key(id).label(name))
    };
    let params = row()
        .items_center()
        .gap(10.)
        .child(if super::compact(ui) {
            let panel = ui.signal("studio/panel", false);
            small_button(t, "prev", "Back to preview")
                .key("studio/back")
                .on_click(move |_| panel.set(false))
        } else {
            glyph("sliders", 20., t.primary)
        })
        .child(title(
            "Parameters",
            if ui.size.x < 320. { 14. } else { 19. },
            t.fg,
        ))
        .child(spacer())
        .child(
            small_button(t, "reset", "Restore defaults")
                .key("reset")
                .on_click(move |_| reset.reset()),
        );
    let compact = ui.size.y < 730.;
    let gap = if compact { 14. } else { 22. };
    let body = col().scroll_y().flex_1().child(
        col()
            .shrink(0.)
            .gap(gap)
            .px(if ui.size.x < 320. { 12. } else { 24. })
            .py(gap)
            .child(swatches(t, s.palette.clone()))
            .child(separator(t))
            .child(adjust(t, "Twist", "twist", s.twist.clone(), false))
            .child(adjust(t, "Density", "density", s.density.clone(), false))
            .child(adjust(t, "Speed", "speed", s.speed.clone(), true))
            .child(separator(t))
            .child(toggle("Film grain", "grain", s.grain.clone()))
            .child(toggle(
                "Follow pointer",
                "interactive",
                s.interactive.clone(),
            )),
    );
    let copied = ui.signal("copied", String::new());
    let done =
        !copied.get().is_empty() && copied.peek() == format!("{}{}", s.uniforms(), s.speed.get());
    let copied_label = copied.clone();
    let copy = action(
        t,
        if done { "Copied" } else { "Copy parameters" },
        if done { "check" } else { "copy" },
    )
    .key("copy")
    .on_click(move |c| {
        let params = s.uniforms();
        c.copy(
            serde_json::to_string_pretty(&json!({"params":params,"time_speed":s.speed.peek()}))
                .unwrap(),
        );
        copied_label.set(format!("{}{}", params, s.speed.peek()));
    });
    card(t)
        .w(if ui.size.x < 1000. { 304. } else { 324. })
        .shrink(0.)
        .child(
            params
                .mx(if ui.size.x < 320. { 6. } else { 23. })
                .my(if compact { 12. } else { 17. }),
        )
        .child(separator(t))
        .child(body)
        .child(copy.mx(24.).mt(8.).mb(if compact { 12. } else { 22. }))
}

pub fn view(ui: &Ui, full: bool) -> Element {
    let s = Settings::read(ui);
    if compact(ui) && !full && ui.signal("studio/panel", false).get() {
        return col().child(settings(ui, s).full_width().flex_1());
    }
    row()
        .gap(if ui.size.x < 1000. { 14. } else { 20. })
        .child(preview(ui, s.clone(), full))
        .child_if(!full && !compact(ui), || settings(ui, s))
}
