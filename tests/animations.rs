use anyhow::{Context, Result};
use scraps_ui::{
    TextSystem,
    animation::{
        css::{Geometry, Value},
        *,
    },
    prelude::*,
};
#[test]
fn entire_catalog_and_references() -> Result<()> {
    assert_eq!(PRESETS.len(), 116);
    let mut css = 0;
    for (id, _) in PRESETS {
        let clip = Clip::named(id)?;
        assert_eq!(clip.id, *id);
        assert!(!clip.scope.is_empty() && clip.id.starts_with(&clip.scope));
        if clip.is_css() {
            css += 1;
        }
        for i in 0..=60 {
            let sample = clip.sample(i as f32 / 60.);
            let mut node = text("Clip").size(160., 80.);
            sample.apply(&mut node, Geometry::new(vec2(160., 80.)));
            assert!(
                node.visual.transform.is_finite()
                    && sample.scale.is_finite()
                    && sample.opacity.is_finite(),
                "invalid sample {id}"
            );
        }
    }
    assert_eq!(css, 37);
    let ui = Ui::default();
    for manifest in ui.components.manifests() {
        for (role, id) in &manifest.animations {
            Clip::named(id).with_context(|| format!("{}.{role}", manifest.id))?;
        }
    }
    Ok(())
}
#[test]
fn timing_fill_fractional_and_steps() -> Result<()> {
    let (timing, name) = Timing::shorthand("bounce 1s ease-in 120ms 2.25 alternate-reverse both")?;
    assert_eq!(name.as_deref(), Some("bounce"));
    assert_eq!(timing.at(0.).progress, 1.);
    assert_eq!(timing.at(420.).progress, 0.7);
    assert_eq!(timing.at(1320.).iteration, 1);
    let end = timing.at(2400.);
    assert_eq!(
        (end.iteration, end.progress, end.phase, end.applies),
        (2, 0.75, Phase::After, true)
    );
    let steps = "steps(4,jump-none)".parse::<Easing>()?;
    assert!((steps.sample(0.6) - 2. / 3.).abs() < 1e-5);
    assert!("steps(1,jump-none)".parse::<Easing>().is_err());
    assert!("cubic-bezier(1.4,0,1,2)".parse::<Easing>().is_err());
    let linear = "linear(0, 0.25 75%, 1)".parse::<Easing>()?;
    assert_eq!(linear.sample(0.75), 0.25);
    for family in [
        "quad", "cubic", "quart", "quint", "sine", "expo", "circ", "back", "elastic", "bounce",
    ] {
        for prefix in ["in_", "out_", "in_out_"] {
            let f = format!("{prefix}{family}").parse::<Easing>()?;
            assert_eq!(f.sample(0.), 0.);
            assert_eq!(f.sample(1.), 1.);
            assert!(f.sample(0.4).is_finite());
        }
    }
    Ok(())
}
#[test]
fn state_direct_and_reversal() -> Result<()> {
    let clip = Clip::named("global/feedback/lift")?;
    assert_eq!(clip.sample(0.).offset.y, 0.);
    assert!((clip.sample(0.5).offset.y + 7.).abs() < 0.01);
    let playback = Playback::new(clip).driver(Driver::Hover);
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |_| col().child(div().key("v").size(100., 100.).play(playback.clone())),
        TextSystem::new(false),
    );
    let frame = |rt: &mut Runtime, t| rt.frame(vec2(200., 200.), 1., t);
    frame(&mut rt, 0.)?;
    rt.handle(Input::Pointer(vec2(40., 40.)));
    frame(&mut rt, 0.09)?;
    assert!(rt.bounds("v").unwrap().y < -7.);
    assert!(!rt.stats.layout);
    rt.handle(Input::Leave);
    frame(&mut rt, 0.135)?;
    let y = rt.bounds("v").unwrap().y;
    assert!(y < 0. && y > -7.);
    frame(&mut rt, 0.24)?;
    assert_eq!(rt.bounds("v").unwrap().y, 0.);
    Ok(())
}
#[test]
fn layout_and_transition_do_not_drift() -> Result<()> {
    let amount = Signal::new(0.);
    let p = Playback::named("global/css/auto_height_card")?.driver(Driver::Manual(amount.clone()));
    let width = Signal::new(Value::parse("width", "100px")?);
    let mut transition = Transition::new("width", width.clone(), 1000.);
    transition.timing.easing = Easing::Linear;
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |_| {
            col().child(
                col()
                    .key("v")
                    .play(p.clone())
                    .transition(transition.clone())
                    .child(div().h(32.)),
            )
        },
        TextSystem::new(false),
    );
    let frame = |rt: &mut Runtime, t| rt.frame(vec2(400., 300.), 1., t);
    frame(&mut rt, 0.)?;
    assert_eq!(rt.bounds("v").unwrap().h, 32.);
    amount.set(0.5);
    width.set(Value::parse("width", "200px")?);
    frame(&mut rt, 0.05)?;
    let current = rt.bounds("v").unwrap().h;
    assert!(current > 32. && current < 132.);
    frame(&mut rt, 0.55)?;
    assert!((rt.bounds("v").unwrap().w - 150.).abs() < 0.001);
    assert_eq!(rt.bounds("v").unwrap().h, current);
    width.set(Value::parse("width", "50px")?);
    frame(&mut rt, 0.55)?;
    frame(&mut rt, 1.05)?;
    assert!((rt.bounds("v").unwrap().w - 100.).abs() < 0.01);
    Ok(())
}
#[test]
fn controls_lifecycle_and_scroll() -> Result<()> {
    let events = Signal::new(vec![]);
    let sink = events.clone();
    let p = Playback::named("global/css/spin_scale")?
        .duration(100.)
        .repeat(2.)
        .on_event(move |ev| sink.update(|e| e.push(ev)));
    let ctrl = p.control.clone();
    let scroller = Playback::named("global/css/scroll_progress_fade")?;
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |_| {
            col()
                .scroll_y()
                .key("scroller")
                .child(
                    div()
                        .key("scroll-card")
                        .h(80.)
                        .shrink(0.)
                        .play(scroller.clone()),
                )
                .child(div().key("spin").size(60., 60.).play(p.clone()).shrink(0.))
                .child(div().h(500.).shrink(0.))
        },
        TextSystem::new(false),
    );
    let frame = |rt: &mut Runtime, t| rt.frame(vec2(300., 240.), 1., t);
    frame(&mut rt, 0.)?;
    frame(&mut rt, 0.12)?;
    let transform = rt.element("spin").unwrap().visual.transform;
    ctrl.update(|c| c.paused = true);
    frame(&mut rt, 0.2)?;
    assert_eq!(rt.element("spin").unwrap().visual.transform, transform);
    ctrl.update(|c| c.seek(199.));
    frame(&mut rt, 0.3)?;
    assert_ne!(rt.element("spin").unwrap().visual.transform, transform);
    ctrl.update(|c| c.paused = false);
    frame(&mut rt, 0.4)?;
    assert_eq!(
        events.get(),
        [
            AnimationEvent::Start,
            AnimationEvent::Iteration(1),
            AnimationEvent::End
        ]
    );
    rt.scroll_to("scroller", vec2(0., 200.));
    frame(&mut rt, 0.41)?;
    assert!((rt.element("scroll-card").unwrap().visual.opacity.unwrap() - 0.575).abs() < 0.01);
    Ok(())
}
