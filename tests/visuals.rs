use scraps_ui::{Result, TextSystem, prelude::*};
fn frame(rt: &mut Runtime, t: f64) -> Result<()> {
    rt.frame(vec2(820., 414.), 1., t)?;
    Ok(())
}
fn drag(rt: &mut Runtime, a: Vec2, b: Vec2) {
    rt.handle(Input::Pointer(a));
    rt.handle(Input::Mouse(Button::Primary, true));
    rt.handle(Input::Pointer(b));
}
fn release(rt: &mut Runtime) {
    rt.handle(Input::Mouse(Button::Primary, false))
}

#[test]
fn chart_legend_selection_validation_and_dynamic_values() -> Result<()> {
    let series = ChartSeries::new("Samples", rgb(0x2bad90), [-2., 10., 5.]);
    assert!(Chart::new("bad", ChartKind::Line, ["a", "b"], [series.clone()]).is_err());
    let chart = Chart::new(
        "plot",
        ChartKind::Line,
        ["a", "b", "c"],
        [
            series,
            ChartSeries::new("Other", rgb(0x755ac1), [0., 2., -5.]),
        ],
    )?;
    let paint = chart.clone();
    let mut rt = Runtime::with_text(
        Theme::light(),
        move |ui| paint.element(ui),
        TextSystem::new(false),
    );
    frame(&mut rt, 0.)?;
    assert!(rt.focus("plot"));
    rt.handle(Input::key(Key::Right));
    assert_eq!(chart.selected(), Some(0));
    rt.handle(Input::key(Key::End));
    assert_eq!(chart.describe(2).as_deref(), Some("c, Samples 5, Other -5"));
    assert!(rt.click_key("plot/series/0"));
    assert_eq!(chart.describe(2).as_deref(), Some("c, Other -5"));
    assert!(chart.update(1, vec![0., 1., f64::INFINITY]).is_err());
    assert!(chart.update(1, vec![0.]).is_err());
    chart.update(1, vec![0.; 3])?;
    chart.set_kind(ChartKind::Area);
    frame(&mut rt, 1.)?;
    chart.set_kind(ChartKind::Bar);
    frame(&mut rt, 2.)?;
    let center = rt.bounds("plot").unwrap().center();
    drag(&mut rt, center, center);
    release(&mut rt);
    assert_eq!(chart.selected(), Some(1));
    chart.set_visible(1, false)?;
    frame(&mut rt, 3.)?;
    assert_eq!(chart.describe(1).as_deref(), Some("b"));
    Ok(())
}
fn graph() -> Result<NodeGraph> {
    NodeGraph::new(
        "graph",
        [
            GraphNode::new("a", "Textures", vec2(25., 50.)).outputs(["First", "Second"]),
            GraphNode::new("b", "Filter", vec2(380., 128.))
                .inputs(["Source"])
                .outputs(["Image"]),
        ],
    )
}
#[test]
fn node_drag_and_wire_from_pointer_and_keyboard() -> Result<()> {
    let graph = graph()?;
    let paint = graph.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |ui| paint.element(ui),
        TextSystem::new(false),
    );
    frame(&mut rt, 0.)?;
    let output = graph.port_key("a", true, 0);
    let input = graph.port_key("b", false, 0);
    let a = rt.bounds(&output).unwrap().center();
    let b = rt.bounds(&input).unwrap().center();
    drag(&mut rt, a, b);
    frame(&mut rt, 0.05)?;
    release(&mut rt);
    assert_eq!(graph.scene().edges, [GraphEdge::new("a", 0, "b", 0)]);
    assert_eq!(graph.scene().nodes[0].position, vec2(25., 50.));
    assert!(rt.focus(&input));
    rt.handle(Input::key(Key::Delete));
    assert!(graph.scene().edges.is_empty());
    assert!(rt.focus(&graph.port_key("a", true, 1)));
    rt.handle(Input::key(Key::Enter));
    assert!(rt.focus(&input));
    rt.handle(Input::key(Key::Enter));
    assert_eq!(graph.scene().edges, [GraphEdge::new("a", 1, "b", 0)]);
    let node = graph.node_key("a");
    let at = rt.bounds(&node).unwrap().center();
    drag(&mut rt, at, at + vec2(60., -20.));
    frame(&mut rt, 0.1)?;
    assert_eq!(graph.scene().nodes[0].position, vec2(85., 30.));
    rt.cancel_pointer();
    assert_eq!(graph.scene().nodes[0].position, vec2(25., 50.));
    rt.handle(Input::key(Key::Left));
    rt.handle(Input::key(Key::Left));
    assert_eq!(graph.scene().nodes[0].position, vec2(9., 50.));
    graph.zoom_at(vec2(10., 10.), 1.3);
    frame(&mut rt, 0.2)?;
    let at = rt.bounds(&node).unwrap().center();
    drag(&mut rt, at, at + vec2(130., 65.));
    release(&mut rt);
    assert!(graph.scene().nodes[0].position.distance(vec2(109., 100.)) < 0.01);
    graph.fit(vec2(820., 414.));
    let saved = graph.scene();
    graph.remove("a")?;
    assert!(graph.scene().edges.is_empty());
    graph.apply(serde_json::from_str(&serde_json::to_string(&saved)?)?)?;
    assert_eq!(graph.scene(), saved);
    assert!(graph.connect(GraphEdge::new("a", 2, "b", 0)).is_err());
    assert!(graph.connect(GraphEdge::new("b", 0, "b", 0)).is_err());
    assert!(graph.connect(GraphEdge::new("a", 0, "b", 1)).is_err());
    assert!(graph.add(saved.nodes[0].clone()).is_err());
    assert_eq!(graph.scene(), saved);
    Ok(())
}

fn timeline() -> Result<Timeline> {
    Timeline::new(
        "time",
        10.,
        [
            TimelineTrack::new(
                "First",
                [TimelineClip::new("a", "Title", 2., 3., rgb(0xeb675e))],
            ),
            TimelineTrack::new("Second", []),
        ],
    )
}

#[test]
fn scrub_move_trim_cancel_and_play() -> Result<()> {
    let tl = timeline()?;
    tl.set_snap(0.25)?;
    let paint = tl.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |ui| paint.element(ui),
        TextSystem::new(false),
    );
    frame(&mut rt, 0.)?;
    let body = rt.bounds("time").unwrap();
    let x = body.w / 10.;
    drag(&mut rt, vec2(body.x + x, 8.), vec2(body.x + x * 7.5, 8.));
    release(&mut rt);
    assert!((tl.position() - 7.5).abs() < 0.05);
    let key = tl.clip_key("a");
    let clip = rt.bounds(&key).unwrap();
    drag(&mut rt, clip.center(), clip.center() + vec2(x * 1.22, 50.));
    frame(&mut rt, 0.1)?;
    release(&mut rt);
    assert_eq!(tl.selected().as_deref(), Some("a"));
    let (track, c) = tl.clip("a").unwrap();
    assert_eq!((track, c.start, c.duration), (1, 3.25, 3.));
    let clip = rt.bounds(&key).unwrap();
    let end = vec2(clip.right() - 3., clip.center().y);
    drag(&mut rt, end, end + vec2(1.02 * x, 0.));
    release(&mut rt);
    assert_eq!(tl.clip("a").unwrap().1.duration, 4.);
    frame(&mut rt, 0.2)?;
    let start = vec2(clip.x + 3., clip.center().y);
    drag(&mut rt, start, start + vec2(2. * x, 0.));
    assert_eq!(tl.clip("a").unwrap().1.duration, 2.);
    rt.cancel_pointer();
    assert_eq!(tl.clip("a").unwrap().1.duration, 4.);
    assert!(rt.focus("time"));
    rt.handle(Input::key(Key::Space));
    frame(&mut rt, 1.)?;
    assert!(tl.is_playing());
    frame(&mut rt, 2.)?;
    assert!((tl.position() - 8.5).abs() < 0.05);
    frame(&mut rt, 4.)?;
    assert!(!tl.is_playing());
    assert_eq!(tl.position(), 10.);
    tl.set_looping(true);
    tl.play();
    tl.advance(20.5);
    assert_eq!(tl.position(), 0.5);
    Ok(())
}
#[test]
fn timeline_is_bounded_and_transactional() -> Result<()> {
    let tl = timeline()?;
    let saved = tl.tracks();
    assert!(tl.place("a", 2, 0., 1.).is_err());
    assert!(tl.place("a", 0, 2., 9.).is_err());
    assert!(tl.place("a", 0, 2., 0.).is_err());
    assert!(tl.place("a", 0, f64::NAN, 1.).is_err());
    assert!(tl.set_snap(-0.5).is_err());
    assert!(tl.replace_tracks(vec![saved[0].clone(); 2]).is_err());
    assert_eq!(tl.tracks(), saved);
    tl.zoom_at(4., 2.);
    assert_eq!(tl.visible_range(), 2.0..7.0);
    tl.pan_by(5.);
    assert_eq!(tl.visible_range(), 5.0..10.0);
    tl.place("a", 1, 5., 2.)?;
    tl.remove("a")?;
    assert!(tl.clip("a").is_none());
    Ok(())
}
