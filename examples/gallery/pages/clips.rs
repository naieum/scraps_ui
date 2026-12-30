use super::*;
use scraps_ui::animation::{PRESETS, css::Geometry};

pub fn motion(ui: &Ui) -> Element {
    let t = ui.theme();
    let selected = ui.signal("clip", "global/css/accumulate_ring".to_owned());
    let play = ui.signal("loop", true);
    let phase = ui.signal("phase", 0f32);
    let mut ids = PRESETS.iter().map(|p| p.0.to_owned()).collect::<Vec<_>>();
    ids.sort_by_key(|s| !s.starts_with("global/css/"));
    let reset = phase.clone();
    let left = library(
        ui,
        "motion",
        "Animations",
        selected.clone(),
        ids,
        move || reset.set(0.),
    );
    let small = compact(ui);
    let tight = small || ui.size.y < 520.;
    let tiny = ui.size.y < 325.;
    if small && ui.signal("browse/motion", false).get() {
        return left;
    }
    let clip = Clip::named(&selected.get()).unwrap();
    let id = clip.id.clone();
    let duration = clip.timing.duration_ms.max(1.);
    let heading = title(
        id.rsplit('/').next().unwrap().replace('_', " "),
        if tight { 16. } else { 20. },
        t.fg,
    )
    .ellipsis()
    .min_w(0.);
    let top = row()
        .px(if tight { 10. } else { 22. })
        .h(if tight { 50. } else { 68. })
        .items_center()
        .gap(12.)
        .shrink(0.)
        .child_if(small, || browse(ui, "motion", "Browse clips"))
        .child(heading)
        .child(spacer())
        .child_if(!small, || {
            caption(
                t,
                if clip.is_css() {
                    "CSS · v2"
                } else {
                    "Keyframes · v1"
                },
            )
        })
        .child(small_button(t, "copy", "Copy animation ID").on_click(move |c| c.copy(&id)));
    let go = play.clone();
    let position = phase.clone();
    let mint = rgb(0xaeffd4);
    let visual = div()
        .size(
            if tiny {
                86.
            } else if tight {
                130.
            } else {
                218.
            },
            if tiny {
                54.
            } else if tight {
                84.
            } else {
                150.
            },
        )
        .rounded(24.)
        .center()
        .gap(16.)
        .bg(Brush::linear(rgb(0x48ebbd), mint, 140.))
        .shadow(Shadow::new(0., 18., 52., rgba(0x1cd9c8, 50)))
        .child(glyph(
            "logo",
            if tiny {
                28.
            } else if tight {
                40.
            } else {
                66.
            },
            rgb(0x0c3534),
        ))
        .motion(move |el, c| {
            if go.get() {
                c.animate(60.);
                let epoch = c.state.signal("epoch", c.time);
                let dt = (c.time - epoch.replace(c.time)).max(0.);
                position.set((position.peek() + dt as f32 * 1000. / duration).rem_euclid(1.));
            } else {
                c.state.remove("epoch");
            }
            let sample = clip.sample(clip.timing.easing.sample(position.get()));
            sample.apply(el, Geometry::from(&*c));
        });
    let stage = div()
        .flex_1()
        .clip()
        .center()
        .bg(rgb(0x0a101b))
        .paint(|c| {
            let r = c.bounds;
            for x in 0..=(r.w / 26.) as usize {
                for y in 0..=(r.h / 26.) as usize {
                    c.canvas.circle(
                        vec2(13. + x as f32 * 26., 13. + y as f32 * 26.),
                        1.,
                        rgba(0x8aadc1, 54),
                    );
                }
            }
        })
        .child(visual);
    let paused = !play.get();
    let run = play.clone();
    let meter = phase.clone();
    let position = div().w(127.).h(28.).paint(move |c| {
        let v = meter.get();
        c.canvas.text(
            c.bounds,
            Text::styled(
                format!("{:4.0} / {:.0} ms", duration * v, duration),
                TextStyle::new(13., t.fg_muted).mono().single_line(),
            ),
            t.fg_muted,
        );
    });
    let rewind = phase.clone();
    let scrub = slider(phase, 0., 1., 0.001)
        .flex_1()
        .key("seek")
        .on_change(move |_, _| play.set(false));
    let controls = row()
        .h(if tight { 56. } else { 74. })
        .px(if tight { 12. } else { 22. })
        .gap(if tight { 8. } else { 15. })
        .items_center()
        .shrink(0.)
        .child(
            div()
                .size(38., 38.)
                .center()
                .rounded(20.)
                .bg(t.primary)
                .hover_bg(t.primary.mix(t.fg, 0.18))
                .child(glyph(
                    if paused { "play" } else { "pause" },
                    18.,
                    t.primary_fg,
                ))
                .key("loop")
                .on_click(move |_| run.set(paused)),
        )
        .child(
            small_button(t, "reset", "Rewind")
                .key("rewind")
                .on_click(move |_| rewind.set(0.)),
        )
        .child(scrub)
        .child_if(ui.size.x > 445., || position);
    row()
        .gap(20.)
        .child_if(!small, || left)
        .child(card(t).flex_1().child(top).child(stage).child(controls))
}
