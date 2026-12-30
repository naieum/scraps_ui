use super::*;

impl Desk {
    pub(super) fn panel(self: &Rc<Self>, ui: &Ui, id: &str) -> Element {
        match id {
            "chart" => self.plot(ui),
            "grid" => self.records(ui),
            "notes" => self.notes(ui),
            "graph" => self.flow(ui),
            "timeline" => self.schedule(ui),
            "diff" => self.diff.element(ui),
            "design" => self.design.element(ui),
            #[cfg(feature = "pdf")]
            "pdf" => self.pdf.get().element(ui),
            #[cfg(not(feature = "pdf"))]
            "pdf" => text("Enable the pdf Cargo feature to display the field report.")
                .p(22.)
                .text_color(ui.theme().fg_muted),
            _ => self.tools(ui),
        }
    }

    fn plot(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let small = ui.signal("desk/chart-small", ui.size.x < 510. || ui.size.y < 390.);
        let compact = small.get();
        let mut head = row().items_center().shrink(0.).h(31.).gap(4.).scroll_x();
        if !compact {
            head = head
                .child(
                    text("Monthly rainfall")
                        .weight(660)
                        .text_size(18.)
                        .shrink(0.),
                )
                .child(text("mm").text_size(13.).text_color(t.fg_muted).ml(4.))
                .child(spacer());
        }
        for (kind, title) in [
            (ChartKind::Area, "Area"),
            (ChartKind::Line, "Line"),
            (ChartKind::Bar, "Bars"),
        ] {
            let chart = self.chart.clone();
            head = head.child(
                tool(title, t, chart.kind() == kind)
                    .key(format!("desk/plot/{title}"))
                    .on_click(move |_| chart.set_kind(kind)),
            );
        }
        col![head, div().flex_1().clip().child(self.chart.element(ui))]
            .gap(4.)
            .size_full()
            .px(if compact { 8. } else { 18. })
            .pt(if compact { 6. } else { 14. })
            .pb(6.)
            .on_layout(move |r| small.set(r.w < 510. || r.h < 258.))
    }

    fn records(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let grid = self.grid.clone();
        let mut editor = Editor::new(self.filter.clone(), scraps_ui::editor::Mode::SingleLine)
            .placeholder("Filter records");
        editor.props = Props::new()
            .set("size", 12.5)
            .set("padding_x", 10.)
            .set("radius", 7.);
        let small = ui.signal("desk/records-small", ui.size.x < 390.);
        let narrow = small.get();
        let search = editor
            .element()
            .key("desk/filter")
            .label("Filter records")
            .w(if narrow { 118. } else { 158. })
            .shrink(0.)
            .h(29.)
            .on_change(move |_, c| {
                if let Change::Text(s) = c {
                    grid.set_filter(s)
                }
            });
        let selected = self.grid.clone();
        let header = row![
            search,
            if narrow {
                spacer()
            } else {
                text(self.updates.get())
                    .text_size(12.)
                    .text_color(t.fg_muted)
                    .ellipsis()
                    .flex_1()
            },
            tool("Copy", t, false)
                .disabled(self.grid.selected().is_none())
                .key("desk/copy")
                .tooltip("Copy selected rows", 0.3)
                .on_click(move |ctx| ctx.copy(selected.selected_tsv()))
        ]
        .px(11.)
        .on_layout(move |r| small.set(r.w < 390.))
        .gap(7.)
        .items_center()
        .shrink(0.)
        .h(46.);
        col![header, div().flex_1().clip().child(self.grid.element(ui))].size_full()
    }

    fn flow(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let graph = self.graph.clone();
        let size = self.graph_size.clone();

        let add = self.graph.clone();
        let current = self.graph_count.clone();
        let id = current.get() + 1;
        let fit = tool("Fit", t, false)
            .key("desk/fit")
            .on_click(move |_| graph.fit(size.peek()));
        let insert = tool("Add node", t, true)
            .key("desk/add-node")
            .on_click(move |_| {
                let n = GraphNode::new(
                    format!("step-{id}"),
                    format!("Step {id}"),
                    vec2(300. + (id % 4) as f32 * 20., 265. + (id % 4) as f32 * 18.),
                )
                .inputs(["Input"])
                .outputs(["Output"])
                .color(rgb(0xb086dc));
                if add.add(n).is_ok() {
                    current.set(id);
                }
            });
        let zoom = |name: &str, factor: f32| {
            let graph = self.graph.clone();
            let size = self.graph_size.clone();
            tool(name, t, false)
                .px(8.)
                .label(if factor > 1. { "Zoom in" } else { "Zoom out" })
                .on_click(move |_| graph.zoom_at(size.peek() * 0.5, factor))
        };
        let small = ui.signal("desk/flow-small", ui.size.x < 420.);
        let row = row![
            insert.px(7.),
            fit.px(7.),
            zoom("−", 0.75),
            zoom("+", 1.3333333),
            if small.get() {
                spacer()
            } else {
                text("Connect an output to an input. Scroll to zoom.")
                    .text_size(12.)
                    .text_color(t.fg_muted)
                    .ellipsis()
                    .flex_1()
            }
        ]
        .on_layout(move |r| small.set(r.w < 420.))
        .items_center()
        .gap(5.)
        .h(46.)
        .shrink(0.)
        .px(10.);
        let graph = self.graph.clone();
        let size = self.graph_size.clone();
        col![
            row,
            div()
                .clip()
                .flex_1()
                .on_layout(move |r| {
                    let old = size.peek();
                    size.set(r.extent());
                    if old == Vec2::ZERO && r.w > 1. && r.h > 1. {
                        graph.fit(r.extent());
                    }
                })
                .child(self.graph.element(ui))
        ]
        .size_full()
    }

    fn schedule(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let zoom_in = self.timeline.clone();
        let zoom_out = self.timeline.clone();
        let rewind = self.timeline.clone();
        let time = self.timeline.clone();
        let small = ui.signal("desk/schedule-small", ui.size.x < 390.);
        let tools = row![
            tool("Start", t, false)
                .key("desk/start")
                .on_click(move |_| {
                    rewind.pause();
                    rewind.seek(0.);
                    rewind.pan_by(-rewind.duration())
                }),
            tool("−", t, false)
                .label("Zoom out")
                .on_click(move |_| zoom_out.zoom_at(zoom_out.position(), 0.67)),
            tool("+", t, false)
                .label("Zoom in")
                .on_click(move |_| zoom_in.zoom_at(zoom_in.position(), 1.5)),
            div()
                .w(if small.get() { 64. } else { 92. })
                .h(22.)
                .shrink(0.)
                .paint(move |p| p.canvas.label(
                    vec2(3., 3.),
                    format!("{:05.2} s", time.position()),
                    13.,
                    p.theme.fg
                )),
            if small.get() {
                spacer()
            } else {
                text("Drag clips or trim their edges")
                    .text_size(12.)
                    .text_color(t.fg_muted)
                    .ellipsis()
                    .flex_1()
            }
        ]
        .on_layout(move |r| small.set(r.w < 390.))
        .h(44.)
        .gap(7.)
        .px(10.)
        .shrink(0.)
        .items_center();
        col![
            tools,
            div().flex_1().clip().child(self.timeline.element(ui))
        ]
        .size_full()
    }

    fn notes(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let l = &self.language;
        let options = row()
            .items_center()
            .gap(5.)
            .shrink(0.)
            .scroll_x()
            .h(34.)
            .children(
                [("en", "EN"), ("es", "ES"), ("ar", "العربية")].map(|(code, label)| {
                    let locale = l.clone();
                    tool(label, t, locale.language() == code)
                        .key(format!("desk/language/{code}"))
                        .on_click(move |_| {
                            let _ = locale.set_language(code);
                        })
                }),
            );
        let mut style = TextStyle::new(14.5, t.fg);
        style.line_height = 22.;
        let reading = RichText::new(l.tr("summary"))
            .text_style(style)
            .plain("\n\n")
            .bold(&l.tr("next"))
            .plain("\n")
            .italic(&l.tr("follow"))
            .element()
            .key("desk/reading")
            .shrink(0.);
        let language = l.language();
        let body = col![
            text(l.tr("log"))
                .weight(700)
                .text_size(11.)
                .text_color(t.primary),
            text(l.tr("station")).weight(690).text_size(23.),
            text(l.tr("location")).text_size(13.).text_color(t.fg_muted),
            div()
                .h(128.)
                .my(6.)
                .shrink(0.)
                .rounded(9.)
                .clip()
                .paint(landscape),
            reading,
            text(l.tr("notes")).weight(650).text_size(13.).mt(8.),
            multiline_input(self.journal.clone(), l.tr("placeholder"))
                .key("desk/journal")
                .label(l.tr("notes"))
                .h(82.)
                .shrink(0.)
        ]
        .key("desk/field-notes")
        .role(Role::Group)
        .accessible(move |a| a.node.set_language(language.as_str()))
        .direction(l.direction())
        .gap(7.)
        .shrink(0.);
        col![body, options].p(18.).gap(15.).size_full().scroll_y()
    }

    fn tools(self: &Rc<Self>, ui: &Ui) -> Element {
        let t = ui.theme();
        let panels = PANELS.iter().map(|&(id, title)| {
            let desk = self.clone();
            let zoom = self.clone();
            let floating = self.dock.layout().is_floating(id);
            let action = if floating { "Dock" } else { "Detach" };
            row![
                text(title.to_owned())
                    .weight(540)
                    .text_size(13.)
                    .ellipsis()
                    .flex_1(),
                tool("Focus", t, false)
                    .key(format!("desk/focus/{id}"))
                    .label(format!("Focus {title}"))
                    .on_click(move |ctx| {
                        if floating {
                            desk.show(id);
                        } else {
                            desk.show(id);
                            if let Some(owner) = desk.dock.owner_window()
                                && ctx.window_handle().as_ref() != Some(&owner)
                            {
                                owner.focus();
                            }
                            desk.solo.set(Some(id.to_owned()));
                        }
                    }),
                tool(action, t, false)
                    .key(format!("desk/detach/{id}"))
                    .label(format!("{action} {title}"))
                    .on_click(move |_| {
                        zoom.solo.set(None);
                        let result = if floating {
                            zoom.dock.dock(id)
                        } else {
                            zoom.dock.detach(id)
                        };
                        zoom.report(result, "Panel moved");
                    })
            ]
            .h(36.)
            .items_center()
            .gap(6.)
            .shrink(0.)
        });
        let body = col![text("Panels").weight(650).text_size(18.)]
            .p(15.)
            .gap(8.)
            .size_full()
            .scroll_y()
            .children(panels);
        #[cfg(feature = "services")]
        let body = body.child(self.desktop_tools(ui));
        #[cfg(not(feature="services"))]
        let body=body.child(text("Enable the services Cargo feature for native dialogs, notifications and a tray menu.").text_color(t.fg_muted).text_size(13.).shrink(0.));
        body.child(
            text(self.status.get())
                .text_size(12.5)
                .text_color(t.fg_muted)
                .shrink(0.),
        )
    }
}

/// A procedurally drawn field illustration, rendered by the same canvas as
/// the chart and the graph.
fn landscape(p: &mut PaintCtx<'_>) {
    let c = &mut p.canvas;
    let w = p.bounds.w;
    let h = p.bounds.h;
    c.rect(
        p.bounds,
        0.,
        Brush::linear(rgb(0x6d9fad), rgb(0xffdfb1), 90.),
    );
    c.circle(vec2(w * 0.72, h * 0.31), h * 0.155, rgb(0xffedd0));
    for (j, color) in [0x779799, 0x537e81, 0x285f65, 0x194349]
        .into_iter()
        .enumerate()
    {
        let mut path = Vec::new();
        for i in 0..=78 {
            let x = i as f32 / 78.;
            let f = j as f32;
            let ridge = (x * 8. + f * 1.77).sin() * 0.075
                + (x * 21. + f).cos() * 0.035
                + (x * 41.5 + f * 3.).cos() * 0.013;
            let y = h * (0.42 + 0.139 * f + ridge);
            path.push(vec2(x * w, y));
        }
        path.extend([vec2(w, h), vec2(0., h)]);
        c.polygon(&path, rgb(color));
    }
    for i in 0..23 {
        let f = i as f32;
        let x = if i % 2 == 0 {
            w * (f * 0.013)
        } else {
            w * (1. - f * 0.011)
        };
        let y = h * (0.8 + (f * 5.5).cos() * 0.11);
        let height = h * (0.09 + 0.08 * (1. + (f * 7.3).sin()));
        for layer in [0., 0.2, 0.38] {
            let top = vec2(x, y - height + layer * height);
            let width = height * (0.18 + layer * 0.23);
            c.polygon(
                &[
                    top,
                    top + vec2(-width, height * 0.63),
                    top + vec2(width, height * 0.63),
                ],
                rgb(0x163e47),
            );
        }
    }
    let water = (0..44)
        .map(|i| {
            let f = i as f32 / 43.;
            vec2(
                w * (0.44 + 0.06 * (f * 7.4 + 3.7).sin()),
                h * (1. - 0.17 * f),
            )
        })
        .collect::<Vec<_>>();
    c.polyline(&water, 3., rgb(0x7da8a5));
}
