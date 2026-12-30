use anyhow::Result;
use scraps_ui::*;
fn runtime(f: impl FnMut(&mut Ui) -> Element + 'static) -> Runtime {
    Runtime::with_text(Theme::dark(), f, TextSystem::new(false))
}
fn frame(rt: &mut Runtime, t: f64) -> Result<bool> {
    rt.frame(vec2(440., 240.), 1., t)
}
#[test]
fn bindings_and_layout_classification() -> Result<()> {
    let size = Signal::new(80.);
    let bg = Signal::new(Color::WHITE);
    let label = Signal::new(100);
    let (w, c, t) = (size.clone(), bg.clone(), label.clone());
    let mut rt = runtime(move |_| {
        row()
            .p(20.)
            .gap(10.)
            .child(
                text("")
                    .key("box")
                    .size(80., 50.)
                    .bind_width(w.clone())
                    .bind_bg(c.clone())
                    .bind_text(t.clone()),
            )
            .child(div().flex_1().key("next"))
    });
    frame(&mut rt, 0.)?;
    assert_eq!(rt.bounds("box"), Some(Rect::new(20., 20., 80., 50.)));
    assert_eq!(rt.bounds("next").unwrap().x, 110.);
    assert!(!frame(&mut rt, 0.01)?);
    bg.set(Color::BLACK);
    label.set(12);
    frame(&mut rt, 0.02)?;
    assert_eq!(rt.stats.bindings, 1);
    assert!(!rt.stats.built && !rt.stats.layout);
    size.set(108.);
    frame(&mut rt, 0.03)?;
    assert!(rt.stats.layout && !rt.stats.built);
    assert_eq!(rt.bounds("next").unwrap().x, 138.);
    Ok(())
}
#[test]
fn rebuild_reparents_and_reorders() -> Result<()> {
    let flip = Signal::new(false);
    let s = flip.clone();
    let mut rt = runtime(move |_| {
        let a = col().key("parent");
        let b = col().key("child");
        if s.get() {
            b.child(a.child(text("two").key("leaf")))
        } else {
            a.child(b.child(text("one").key("leaf")))
        }
    });
    frame(&mut rt, 0.)?;
    flip.set(true);
    frame(&mut rt, 1.)?;
    assert!(rt.stats.built && rt.stats.structural > 0);
    assert_eq!(
        rt.element("leaf")
            .unwrap()
            .text
            .as_ref()
            .unwrap()
            .value
            .as_ref(),
        "two"
    );
    Ok(())
}
#[test]
fn focus_hit_test_capture_disabled() -> Result<()> {
    let count = Signal::new(0);
    let n = count.clone();
    let mut rt = runtime(move |_| {
        row()
            .items_start()
            .gap(10.)
            .child(
                div()
                    .key("btn")
                    .size(60., 40.)
                    .on_click({
                        let n = n.clone();
                        move |_| n.update(|v| *v += 1)
                    })
                    .child("Count"),
            )
            .child(
                div()
                    .size(60., 40.)
                    .key("no")
                    .on_click(|_| panic!())
                    .disabled(true),
            )
    });
    frame(&mut rt, 0.)?;
    rt.click_key("btn");
    rt.click_key("no");
    assert_eq!(count.get(), 1);
    rt.handle(Input::key(Key::Tab));
    rt.handle(Input::key(Key::Enter));
    assert_eq!(count.get(), 2);
    rt.handle(Input::Pointer(vec2(20., 10.)));
    rt.handle(Input::Mouse(Button::Primary, true));
    rt.handle(Input::Pointer(vec2(200., 10.)));
    rt.handle(Input::Mouse(Button::Primary, false));
    assert_eq!(count.get(), 2);
    Ok(())
}
#[test]
fn grid_and_scroll_clipped() -> Result<()> {
    let mut rt = runtime(|_| {
        col()
            .key("viewport")
            .scroll(ScrollOptions {
                smooth: false,
                ..Default::default()
            })
            .child(
                div()
                    .grid_cols(2)
                    .gap(10.)
                    .h(120.)
                    .shrink(0.)
                    .child(div().key("a"))
                    .child(div().key("b")),
            )
            .child(div().key("more").h(220.).shrink(0.))
    });
    frame(&mut rt, 0.)?;
    assert_eq!(rt.bounds("b").unwrap().x, 225.);
    rt.handle(Input::Pointer(vec2(10., 10.)));
    rt.handle(Input::Wheel(vec2(0., 200.)));
    frame(&mut rt, 0.02)?;
    assert_eq!(rt.scroll_offset("viewport"), Some(vec2(0., 100.)));
    assert_eq!(rt.bounds("more").unwrap().y, 20.);
    assert!(!rt.stats.layout);
    Ok(())
}
#[test]
fn paint_origin_does_not_double_parent_offset() -> Result<()> {
    use std::rc::Rc;
    let content = Rc::new(std::cell::Cell::new(Rect::default()));
    let out = content.clone();
    let mut r = runtime(move |_| {
        col().p(50.).child(div().p(8.).size(80., 50.).paint({
            let out = out.clone();
            move |ctx| out.set(ctx.content)
        }))
    });
    frame(&mut r, 0.)?;
    assert_eq!(content.get(), Rect::new(8., 8., 64., 34.));
    Ok(())
}

#[test]
fn scrollbar_gutters_only_take_space_on_overflow() -> Result<()> {
    let height = Signal::new(30.);
    let h = height.clone();
    let mut rt = runtime(move |_| {
        col()
            .key("pane")
            .scroll(ScrollOptions {
                reserve_space: true,
                left: true,
                smooth: false,
                ..Default::default()
            })
            .child(div().shrink(0.).key("item").bind_height(h.clone()))
    });
    frame(&mut rt, 0.)?;
    assert_eq!(rt.bounds("item").unwrap().w, 440.);
    height.set(420.);
    frame(&mut rt, 0.1)?;
    let item = rt.bounds("item").unwrap();
    assert_eq!((item.w, item.x), (428., 12.));
    rt.handle(Input::Pointer(vec2(240., 50.)));
    rt.handle(Input::Wheel(vec2(0., 75.)));
    frame(&mut rt, 0.2)?;
    assert_eq!(rt.scroll_offset("pane").unwrap().y, 75.);
    assert!(!rt.stats.layout);
    height.set(30.);
    frame(&mut rt, 0.4)?;
    assert_eq!(rt.bounds("item").unwrap().w, 440.);
    assert_eq!(rt.scroll_offset("pane"), Some(Vec2::ZERO));
    Ok(())
}
#[test]
fn dynamic_stacking_and_scroll_progress_are_current() -> Result<()> {
    let z = Signal::new(1);
    let z1 = z.clone();
    let progress = std::rc::Rc::new(std::cell::Cell::new(0.));
    let value = progress.clone();
    let mut rt = runtime(move |_| {
        let z = z1.clone();
        let v = value.clone();
        col()
            .key("outer")
            .scroll_y()
            .child(
                div()
                    .h(600.)
                    .shrink(0.)
                    .key("bottom")
                    .motion(move |_, ctx| v.set(ctx.scroll_progress.y)),
            )
            .child(
                div()
                    .key("changing")
                    .at(0., 0.)
                    .size(100., 100.)
                    .motion(move |e, _| e.z = z.get()),
            )
            .child(div().key("fixed").at(0., 0.).size(100., 100.))
    });
    frame(&mut rt, 0.)?;
    assert_eq!(rt.pick(vec2(10., 10.)), Some("changing"));
    z.set(0);
    frame(&mut rt, 0.1)?;
    assert_eq!(rt.pick(vec2(10., 10.)), Some("fixed"));
    rt.handle(Input::Pointer(vec2(200., 50.)));
    rt.handle(Input::Wheel(vec2(0., 75.)));
    frame(&mut rt, 0.2)?;
    let scroll = rt.scroll_offset("outer").unwrap().y;
    assert!(scroll > 0.);
    assert!((progress.get() - scroll / 360.).abs() < 1e-4);
    assert!(!rt.stats.layout);
    Ok(())
}

#[test]
fn variable_height_views_reveal_unmounted_rows() -> Result<()> {
    use components::VirtualColumn;
    let length = Signal::new(10_000);
    let count = length.clone();
    let mut rt = runtime(move |ui| {
        VirtualColumn::new("files", count.get(), 30.)
            .overscan(120.)
            .locate(|k| k.strip_prefix("file-")?.parse().ok())
            .element(ui, |i| {
                div()
                    .key(format!("file-{i}"))
                    .h(if i % 2 == 0 { 22. } else { 36. })
                    .child(text(format!("row {i}")))
            })
    });
    frame(&mut rt, 0.)?;
    assert!(rt.stats.nodes < 90);
    assert!(rt.bounds("file-8000").is_none());
    assert!(rt.reveal("file-8000"));
    for t in 1..=4 {
        frame(&mut rt, t as f64 / 60.)?;
    }
    assert!(rt.stats.nodes < 90);
    assert!(rt.bounds("file-0").is_none());
    assert_eq!(rt.bounds("file-8000").unwrap().y, 0.);
    assert!(!rt.needs_frame(1.));
    assert!(rt.scroll_to("files", vec2(0., 5_005.)));
    frame(&mut rt, 1.)?;
    assert!(
        rt.inspect_tree()
            .iter()
            .any(|e| e.key.starts_with("file-") && e.rect.y <= 1. && e.rect.bottom() >= 0.)
    );
    length.set(1);
    frame(&mut rt, 2.)?;
    assert_eq!(rt.bounds("file-0").unwrap().y, 0.);
    length.set(0);
    frame(&mut rt, 3.)?;
    assert_eq!(rt.scroll_offset("files"), Some(Vec2::ZERO));
    Ok(())
}
#[test]
fn coalesces_worker_writes_and_retires_subscriptions() -> Result<()> {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let series: Vec<_> = (0..64).map(|_| Signal::new(10.)).collect();
    let old = series[2].clone();
    let shown = series.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let woken = calls.clone();
    let mut rt = runtime(move |_| {
        col().children(shown.iter().enumerate().map(|(i, width)| {
            div()
                .key(format!("item-{i}"))
                .h(2.)
                .bind_width(width.clone())
        }))
    });
    rt.set_waker(Arc::new(move || {
        woken.fetch_add(1, Ordering::Relaxed);
    }));
    frame(&mut rt, 0.)?;
    std::thread::spawn(move || {
        for s in &series {
            s.set(27.);
            s.set(35.);
        }
    })
    .join()
    .unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert!(rt.needs_frame(0.1));
    assert!(rt.needs_frame(0.1));
    frame(&mut rt, 0.1)?;
    assert_eq!(rt.stats.bindings, 64);
    assert_eq!(rt.bounds("item-2").unwrap().w, 35.);
    assert!(!rt.needs_frame(0.2));
    old.set(70.);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    frame(&mut rt, 0.2)?;
    assert_eq!(rt.stats.bindings, 1);
    rt.set_view(|_| div());
    frame(&mut rt, 0.3)?;
    old.set(42.);
    assert!(!rt.needs_frame(0.4));
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    Ok(())
}

#[test]
fn changes_during_a_binding_schedule_another_pass() -> Result<()> {
    let width = Signal::new(10.);
    let flag = Signal::new(false);
    let trigger = flag.clone();
    let mut rt = runtime(move |_| {
        col()
            .child(div().key("first").h(10.).bind_width(width.clone()))
            .child(div().bind({
                let width = width.clone();
                let flag = flag.clone();
                move |_| {
                    if flag.get() {
                        width.set(55.);
                    }
                }
            }))
    });
    frame(&mut rt, 0.)?;
    trigger.set(true);
    frame(&mut rt, 0.1)?;
    assert_eq!(rt.bounds("first").unwrap().w, 10.);
    assert!(rt.needs_frame(0.2));
    frame(&mut rt, 0.2)?;
    assert_eq!(rt.bounds("first").unwrap().w, 55.);
    assert!(!rt.needs_frame(0.3));
    Ok(())
}
