use super::*;

pub fn theme(light: bool) -> Theme {
    if light {
        Theme {
            bg: rgb(0xeff3f5),
            surface: Color::WHITE,
            surface_alt: rgb(0xf3f6f8),
            fg: rgb(0x1e2a35),
            fg_muted: rgb(0x556877),
            primary: rgb(0x087562),
            primary_fg: Color::WHITE,
            border: rgb(0xdbe3e7),
            success: rgb(0x087562),
            ..Theme::light()
        }
    } else {
        Theme {
            bg: rgb(0x101419),
            surface: rgb(0x181e25),
            surface_alt: rgb(0x202831),
            fg: rgb(0xf2f6f7),
            fg_muted: rgb(0xa3b2c0),
            border: rgb(0x2e3843),
            primary: rgb(0x80e0bd),
            primary_fg: rgb(0x0f312c),
            success: rgb(0x70d6b5),
            ..Theme::dark()
        }
    }
}

pub const PANELS: [(&str, &str); 9] = [
    ("chart", "Rainfall"),
    ("graph", "Flow"),
    ("design", "Designer"),
    ("grid", "Records"),
    ("timeline", "Timeline"),
    ("diff", "Changes"),
    ("notes", "Field notes"),
    ("pdf", "PDF"),
    ("tools", "Tools"),
];

pub fn layout(compact: bool) -> Result<DockLayout> {
    let d = DockArea::new("field", PANELS)?;
    if !compact {
        d.place("notes", "chart", DockPosition::Right, 0.286)?;
        d.place("pdf", "notes", DockPosition::After, 0.5)?;
        d.place("tools", "pdf", DockPosition::After, 0.5)?;
        d.place("grid", "chart", DockPosition::Bottom, 0.421)?;
        d.place("timeline", "grid", DockPosition::After, 0.5)?;
        d.place("diff", "timeline", DockPosition::After, 0.5)?;
        d.show("notes")?;
        d.show("grid")?;
    }
    d.show("chart")?;
    Ok(d.layout())
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const CURRENT: [f64; 12] = [52., 68., 57., 73., 94., 88., 62., 39., 50., 74., 79., 92.];
const PREVIOUS: [f64; 12] = [38., 42., 30., 54., 64., 53., 42., 29., 35., 48., 58., 64.];

pub fn series_colors(t: Theme) -> [Color; 2] {
    [
        t.primary,
        if t.bg.0[0] < 0.5 {
            rgb(0x9bafff)
        } else {
            rgb(0x4e62bb)
        },
    ]
}

/// The chart and the grid show the same readings. Edits in a month row
/// refresh the corresponding chart series even across native windows.
pub fn observations(t: Theme) -> Result<(Chart, DataGrid, Signal<String>)> {
    let colors = series_colors(t);
    let chart = Chart::new(
        "rain",
        ChartKind::Area,
        MONTHS,
        [
            ChartSeries::new("2026", colors[0], CURRENT),
            ChartSeries::new("2025", colors[1], PREVIOUS),
        ],
    )?;
    chart.select(Some(4))?;
    let rows = (0..4).map(|q| {
        let children = (q * 3..q * 3 + 3).map(|i| {
            let note = [
                "Frost", "Thaw", "Mixed", "Showers", "Runoff", "Showers", "Clear", "Dry", "Fog",
                "Mixed", "Showers", "Frost",
            ][i];
            GridRow::new(
                format!("m{i}"),
                [
                    MONTHS[i].to_owned(),
                    CURRENT[i].to_string(),
                    PREVIOUS[i].to_string(),
                    format!("SC-{:02}", i + 1),
                    note.to_owned(),
                ],
            )
        });
        GridRow::new(
            format!("q{q}"),
            [
                format!("Quarter {}", q + 1),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ],
        )
        .read_only()
        .children(children)
    });
    let grid = DataGrid::new(
        "records",
        [
            // Keep the month and the current reading together in a 237px tile.
            GridColumn::new("Period", 108.),
            GridColumn::new("2026 · mm", 104.).numeric().editable(),
            GridColumn::new("2025 · mm", 104.).numeric().editable(),
            GridColumn::new("Sample", 118.),
            GridColumn::new("Conditions", 185.).editable(),
        ],
        rows,
    )?;
    grid.freeze_columns(1);
    for i in 0..4 {
        grid.set_expanded(&format!("q{i}"), true)?;
    }
    let notice = Signal::new("Double-click a reading to edit the plot".to_owned());
    let values = Signal::new([CURRENT, PREVIOUS]);
    let update = chart.clone();
    let status = notice.clone();
    grid.validate_edit(|edit| {
        if (1..=2).contains(&edit.cell.column) {
            ensure!(
                (0.0..=10_000.).contains(&edit.new.trim().parse::<f64>()?),
                "Enter rainfall between 0 and 10,000 mm"
            );
        }
        Ok(())
    });
    grid.on_edit(move |edit| {
        if let Some(index) = edit
            .cell
            .row
            .strip_prefix('m')
            .and_then(|s| s.parse::<usize>().ok())
        {
            if (1..=2).contains(&edit.cell.column)
                && let Ok(value) = edit.new.trim().parse::<f64>()
            {
                let year = edit.cell.column - 1;
                let data = values.update(|v| {
                    v[year][index] = value;
                    v[year].to_vec()
                });
                if let Err(e) = update.update(year, data) {
                    status.set(e.to_string());
                    return;
                }
                let _ = update.select(Some(index));
            }
            status.set(format!(
                "Updated {}  ·  {} → {}",
                MONTHS[index], edit.old, edit.new
            ));
        }
    });
    Ok((chart, grid, notice))
}

pub fn graph() -> Result<NodeGraph> {
    let graph = NodeGraph::new(
        "flow",
        [
            GraphNode::new("station", "Rain gauge", vec2(32., 50.))
                .outputs(["Rainfall", "Time"])
                .color(rgb(0x4bb997)),
            GraphNode::new("baseline", "Reference", vec2(32., 210.))
                .outputs(["Monthly"])
                .color(rgb(0x909def)),
            GraphNode::new("join", "Compare", vec2(306., 114.))
                .inputs(["Sample", "Baseline"])
                .outputs(["Delta"])
                .color(rgb(0xe3a963)),
            GraphNode::new("result", "Report", vec2(584., 88.))
                .inputs(["Series", "Date"])
                .color(rgb(0x7aa8f6)),
        ],
    )?;
    graph.connect(GraphEdge::new("station", 0, "join", 0))?;
    graph.connect(GraphEdge::new("baseline", 0, "join", 1))?;
    graph.connect(GraphEdge::new("join", 0, "result", 0))?;
    Ok(graph)
}
pub fn timeline() -> Result<Timeline> {
    let mint = rgb(0x48b995);
    let blue = rgb(0x889bee);
    let gold = rgb(0xe8a251);
    let t = Timeline::new(
        "schedule",
        60.,
        [
            TimelineTrack::new(
                "Fieldwork",
                [
                    TimelineClip::new("arrival", "Set up", 0., 10., mint),
                    TimelineClip::new("collect", "Sample", 12., 26., mint),
                    TimelineClip::new("finish", "Pack up", 47., 12., mint),
                ],
            ),
            TimelineTrack::new(
                "Gauge",
                [
                    TimelineClip::new("calibrate", "Calibrate", 5., 10., blue),
                    TimelineClip::new("scan", "Measure", 17., 22., blue),
                ],
            ),
            TimelineTrack::new(
                "Log",
                [
                    TimelineClip::new("note", "Weather", 10., 14., gold),
                    TimelineClip::new("review", "Review", 38., 17., gold),
                ],
            ),
        ],
    )?;
    t.set_snap(0.5)?;
    t.set_looping(true);
    t.seek(23.);
    Ok(t)
}
pub fn language() -> Result<Locale> {
    let l = Locale::new("en", include_str!("assets/en.ftl"))?;
    l.add("es", include_str!("assets/es.ftl"))?;
    l.add("ar", include_str!("assets/ar.ftl"))?;
    Ok(l)
}
