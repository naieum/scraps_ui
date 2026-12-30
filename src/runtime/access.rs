//! Translate the retained tree to physical coordinates for the OS adapters.
//! Keep a complete snapshot available to custom embedding hosts as well.
use super::*;
use accesskit::{
    Action as A, ActionData as Data, ActionRequest, Node as Semantic, NodeId, Role, TextPosition,
    TextSelection, TreeId, TreeInfo, TreeUpdate,
};
use unicode_segmentation::UnicodeSegmentation;

const RUN: u64 = 1 << 63;
pub(crate) fn id(key: &str) -> NodeId {
    NodeId(element::id(key) & !RUN)
}

fn physical(r: Rect, scale: f32) -> accesskit::Rect {
    accesskit::Rect::new(
        (r.x * scale).into(),
        (r.y * scale).into(),
        (r.right() * scale).into(),
        (r.bottom() * scale).into(),
    )
}

fn role(e: &Element) -> Role {
    if e.modal {
        return Role::Dialog;
    }
    match e.tag.as_str() {
        "checkbox" => Role::CheckBox,
        "switch" => Role::Switch,
        "slider" => Role::Slider,
        "resize_handle" => Role::Splitter,
        "button" => Role::Button,
        "select" => Role::ComboBox,
        "contextmenu" => Role::Menu,
        "multilineinput" | "code_editor" => Role::MultilineTextInput,
        "input" => Role::TextInput,
        "terminal" => Role::Terminal,
        "tab" => Role::Tab,
        "tab_panel" => Role::TabPanel,
        "tab_list" => Role::TabList,
        "image" | "imagecontainer" | "icon" if e.label.is_some() => Role::Image,
        _ if e.clickable => Role::Button,
        _ if e.scroll.is_some() => Role::ScrollView,
        _ if e.text.is_some() => Role::Label,
        _ if e.label.is_some() || e.focusable => Role::Group,
        _ => Role::GenericContainer,
    }
}

fn caption(tree: &Tree, n: &Node) -> String {
    if let Some(t) = &n.e.text
        && !t.value.trim().is_empty()
    {
        return t.value.to_string();
    }
    for &i in &n.children {
        let child = &tree.nodes[i];
        if !child.visible || child.e.focusable {
            continue;
        }
        let label = caption(tree, child);
        if !label.is_empty() {
            return label;
        }
    }
    String::new()
}

impl Runtime {
    /// A full AccessKit snapshot. Call after [Runtime::frame]. Bounds and
    /// scroll offsets are in physical client pixels. Stable keys yield stable
    /// node identities as siblings are reordered.
    pub fn accessibility_tree(&self, title: &str) -> TreeUpdate {
        let root = id("$window");
        let scale = self.ui.scale;
        let mut window = Semantic::new(Role::Window);
        window.set_label(title);
        if let Some(locale) = &self.ui.locale {
            window.set_language(locale.language())
        }
        window.set_bounds(physical(Rect::size(self.ui.size.x, self.ui.size.y), scale));
        let mut nodes = vec![(root, window)];
        let mut info = TreeInfo::new(root);
        info.toolkit_name = Some("scrapsUI".to_owned());
        info.toolkit_version = Some(env!("CARGO_PKG_VERSION").to_owned());
        let mut parent = vec![None; self.tree.nodes.len()];
        let mut focus = root;
        if !parent.is_empty() {
            parent[0] = Some(0);
        }
        for &i in self.tree.order.iter().skip(1) {
            let n = &self.tree.nodes[i];
            if !n.visible {
                continue;
            }
            let Some(p) = (if self.tree.modal == Some(i) {
                Some(0)
            } else if self.tree.modal.is_some() && n.parent == Some(0) {
                None
            } else {
                n.parent.and_then(|j| parent[j])
            }) else {
                continue;
            };
            let e = &n.e;
            let mut node = Semantic::new(role(e));
            let node_id = id(&n.key);
            if let Some(label) = &e.label
                && !label.trim().is_empty()
            {
                node.set_label(label.as_str());
            }
            if let Some((tooltip, _)) = &e.tooltip
                && node.label() != Some(tooltip.as_str())
            {
                node.set_description(tooltip.as_str());
            }
            if let Some(t) = &e.text
                && node.role() == Role::Label
            {
                node.set_value(t.value.as_ref())
            }
            if e.modal {
                node.set_modal()
            }
            if e.visual.clip {
                node.set_clips_children()
            }
            if e.style.direction == taffy::Direction::Rtl {
                node.set_text_direction(accesskit::TextDirection::RightToLeft)
            }
            if e.focusable {
                node.add_action(A::Focus);
                node.add_action(A::Blur)
            }
            if e.clickable || node.role() == Role::Tab {
                node.add_action(A::Click)
            }
            if e.scroll.is_some() {
                let m = &n.mem;
                let pos = m.scroll * scale;
                let max = m.max * scale;
                node.set_scroll_x(pos.x.into());
                node.set_scroll_x_min(0.);
                node.set_scroll_x_max(max.x.into());
                node.set_scroll_y(pos.y.into());
                node.set_scroll_y_min(0.);
                node.set_scroll_y_max(max.y.into());
                if max.y > 0. {
                    node.add_action(A::ScrollUp);
                    node.add_action(A::ScrollDown)
                }
                if max.x > 0. {
                    node.add_action(A::ScrollLeft);
                    node.add_action(A::ScrollRight)
                }
                if max.max_element() > 0. {
                    node.add_action(A::SetScrollOffset)
                }
            }
            let (selection, geometry) = if let Some(describe) = &e.semantics {
                let mut ctx = AccessCtx {
                    state: &n.mem.state,
                    key: &n.key,
                    node: &mut node,
                    selection: None,
                    geometry: None,
                };
                describe(&mut ctx);
                (ctx.selection, ctx.geometry)
            } else {
                (None, None)
            };
            if node.is_hidden() {
                continue;
            }
            if node.role() == Role::GenericContainer
                && !e.focusable
                && e.semantics.is_none()
                && !e.visual.clip
            {
                parent[i] = Some(p);
                continue;
            }
            let action_label = matches!(
                node.role(),
                Role::Button
                    | Role::MenuItem
                    | Role::Tab
                    | Role::Link
                    | Role::ColumnHeader
                    | Role::GridCell
            );
            if action_label && node.label().is_none() {
                let label = caption(&self.tree, n);
                if !label.is_empty() {
                    node.set_label(label)
                }
            }
            if node.role() == Role::Label
                && !e.focusable
                && (node.value().is_none_or(str::is_empty)
                    || matches!(
                        nodes[p].1.role(),
                        Role::Tab
                            | Role::Button
                            | Role::MenuItem
                            | Role::Link
                            | Role::ColumnHeader
                            | Role::GridCell
                    ))
            {
                continue;
            }
            if n.disabled || n.inert {
                if n.disabled {
                    node.set_disabled()
                }
                node.clear_actions();
            } else {
                if e.focusable || node.role() == Role::Label {
                    node.add_action(A::ScrollIntoView)
                }
                if self.focused() == Some(n.key.as_str()) {
                    focus = node_id;
                }
            }
            node.set_author_id(n.key.as_str());
            node.set_bounds(physical(n.screen(), scale));
            nodes[p].1.push_child(node_id);
            let index = nodes.len();
            parent[i] = Some(index);
            nodes.push((node_id, node));
            if let Some(sel) = selection {
                text_runs(&mut nodes, index, n, scale, sel, geometry);
            }
        }
        TreeUpdate {
            nodes,
            tree: Some(info),
            tree_id: TreeId::ROOT,
            focus,
        }
    }

    /// Apply an action from an AccessKit adapter. Stale targets, unsupported
    /// actions and controls blocked by a modal or disabled parent are rejected.
    pub fn accessibility_action(&mut self, request: &ActionRequest) -> bool {
        if request.target_tree != TreeId::ROOT {
            return false;
        }
        let tree = self.accessibility_tree("");
        let Some((_, node)) = tree.nodes.iter().find(|(id, _)| *id == request.target_node) else {
            return false;
        };
        let Some(key) = node.author_id() else {
            return false;
        };
        let Some(i) = self.tree.resolve(key) else {
            return false;
        };
        if !node.supports_action(request.action) || !self.tree.active(i) {
            return false;
        }
        let n = &self.tree.nodes[i];
        let size = n.content.extent();
        let scroll = n.mem.scroll;
        self.paint = true;
        self.input.keyboard = true;
        let action = match (request.action, &request.data) {
            (A::Focus, _) => {
                self.set_focus(Some(i));
                self.ensure_visible(i);
                return true;
            }
            (A::Blur, _) if self.focused() == Some(key) => {
                self.set_focus(None);
                return true;
            }
            (A::Click, _) => {
                if n.e.focusable {
                    self.set_focus(Some(i));
                    self.ensure_visible(i)
                }
                self.dispatch(i, Event::Click, true);
                return true;
            }
            (A::ScrollIntoView, _) => {
                self.ensure_visible(i);
                return true;
            }
            (A::ScrollUp, _) => return self.scroll_to(key, scroll - vec2(0., size.y * 0.85)),
            (A::ScrollDown, _) => return self.scroll_to(key, scroll + vec2(0., size.y * 0.85)),
            (A::ScrollLeft, _) => return self.scroll_to(key, scroll - vec2(size.x * 0.85, 0.)),
            (A::ScrollRight, _) => return self.scroll_to(key, scroll + vec2(size.x * 0.85, 0.)),
            (A::SetScrollOffset, Some(Data::SetScrollOffset(p)))
                if p.x.is_finite() && p.y.is_finite() =>
            {
                return self.scroll_to(key, vec2(p.x as f32, p.y as f32) / self.ui.scale);
            }
            (A::SetTextSelection, Some(Data::SetTextSelection(sel))) => {
                let Some(anchor) = offset(&tree, node, sel.anchor) else {
                    return false;
                };
                let Some(caret) = offset(&tree, node, sel.focus) else {
                    return false;
                };
                self.set_focus(Some(i));
                AccessAction::Select(Selection { anchor, caret })
            }
            (A::SetValue, Some(Data::NumericValue(v)))
                if node.numeric_value().is_some() && v.is_finite() =>
            {
                AccessAction::SetNumber(*v)
            }
            (A::SetValue, Some(Data::Value(v))) if node.numeric_value().is_some() => {
                let Some(number) = v.parse::<f64>().ok().filter(|v| v.is_finite()) else {
                    return false;
                };
                AccessAction::SetNumber(number)
            }
            (A::SetValue, Some(Data::Value(v))) => AccessAction::SetValue(v.to_string()),
            (A::ReplaceSelectedText, Some(Data::Value(v))) => {
                AccessAction::ReplaceSelection(v.to_string())
            }
            (A::Increment, _) => AccessAction::Increment,
            (A::Decrement, _) => AccessAction::Decrement,
            (A::Expand, _) => AccessAction::Expand(true),
            (A::Collapse, _) => AccessAction::Expand(false),
            _ => return false,
        };
        self.dispatch(i, Event::Access(action), true)
    }
}

fn offset(tree: &TreeUpdate, owner: &Semantic, position: TextPosition) -> Option<usize> {
    let mut bytes = 0;
    // Runs are consecutive in a full snapshot. Never let a selection escape
    // the requesting field, even when another text input has the same value.
    let mut it = tree.nodes.iter();
    for &child in owner.children() {
        let (_, run) = it.find(|(id, _)| *id == child)?;
        if run.role() != Role::TextRun {
            continue;
        }
        if child == position.node {
            return Some(
                bytes
                    + run
                        .character_lengths()
                        .get(..position.character_index)?
                        .iter()
                        .map(|n| usize::from(*n))
                        .sum::<usize>(),
            );
        }
        bytes += run.value()?.len();
    }
    None
}

// A text run uses byte lengths for graphemes and u8 indices for word starts.
// Bound each piece to 255 graphemes. A pathological grapheme longer than 255
// bytes is divided only at UTF-8 scalar boundaries.
fn text_runs(
    nodes: &mut Vec<(NodeId, Semantic)>,
    index: usize,
    field: &Node,
    scale: f32,
    selected: Selection,
    geometry: Option<(Rc<text::ShapedText>, Vec2)>,
) {
    let value = nodes[index].1.value().unwrap_or_default().to_owned();
    // A single logical line may produce several visual rows. Anchor runs
    // at grapheme boundaries and use the same row for bounds and hit testing.
    let mut rows = Vec::new();
    if let Some((shaped, _)) = &geometry {
        let mut last = None;
        for line in shaped.buffer.layout_runs() {
            let base = shaped.line_offset(line.line_i);
            let first = if last == Some(line.line_i) {
                base + line
                    .glyphs
                    .iter()
                    .map(|g| g.start)
                    .min()
                    .unwrap_or(line.text.len())
            } else {
                base
            };
            last = Some(line.line_i);
            rows.push((first, line));
        }
    }
    let mut row_starts = rows.iter().map(|(at, _)| *at).skip(1).peekable();
    let mut offsets = vec![0];
    let mut split = vec![];
    let mut start = 0;
    for (at, cluster) in value.grapheme_indices(true) {
        if row_starts.peek().is_some_and(|&byte| byte <= at) {
            while row_starts.peek().is_some_and(|&byte| byte <= at) {
                row_starts.next();
            }
            if start != offsets.len() - 1 {
                split.push((start, offsets.len() - 1));
                start = offsets.len() - 1;
            }
        }
        let end = at + cluster.len();
        while end - *offsets.last().unwrap() > 255 {
            offsets.push(value.floor_char_boundary(*offsets.last().unwrap() + 255));
            if offsets.len() - 1 - start == 255 {
                split.push((start, offsets.len() - 1));
                start = offsets.len() - 1
            }
        }
        offsets.push(end);
        if cluster.ends_with('\n') || offsets.len() - 1 - start == 255 && end != value.len() {
            split.push((start, offsets.len() - 1));
            start = offsets.len() - 1;
        }
    }
    split.push((start, offsets.len() - 1));
    let words = value
        .unicode_word_indices()
        .map(|(at, _)| at)
        .collect::<std::collections::HashSet<_>>();
    let mut positions = [TextPosition {
        node: NodeId(0),
        character_index: 0,
    }; 2];
    let mut preceding: Option<(usize, usize)> = None;
    for (j, (begin, end)) in split.into_iter().enumerate() {
        let bytes = &offsets[begin..=end];
        let run_id = NodeId(element::id(&format!("{}:{j}", field.key)) | RUN);
        let mut run = Semantic::new(Role::TextRun);
        run.set_value(&value[offsets[begin]..offsets[end]]);
        run.set_character_lengths(
            bytes
                .windows(2)
                .map(|pair| (pair[1] - pair[0]) as u8)
                .collect::<Vec<_>>(),
        );
        run.set_word_starts(
            bytes[..end - begin]
                .iter()
                .enumerate()
                .filter_map(|(i, offset)| words.contains(offset).then_some(i as u8))
                .collect::<Vec<_>>(),
        );
        let mut bounds = field.screen();
        let row = rows
            .partition_point(|(at, _)| *at <= bytes[0])
            .saturating_sub(1);
        if let Some((shaped, origin)) = &geometry
            && let Some((_, line)) = rows.get(row)
        {
            let at = shaped.line_offset(line.line_i);
            let rtl = line.rtl;
            run.set_text_direction(if rtl {
                accesskit::TextDirection::RightToLeft
            } else {
                accesskit::TextDirection::LeftToRight
            });
            let x0 = line.glyphs.first().map(|g| g.x).unwrap_or_default();
            let x1 = line.glyphs.last().map(|g| g.x + g.w).unwrap_or(x0 + 1.);
            bounds = Rect::new(x0, line.line_top, (x1 - x0).max(1.), line.line_height)
                .offset(*origin)
                .bounds(field.world);
            if line.glyphs.len() <= 2048 && bytes[0] >= at {
                // Wrapping may leave a trailing space without a glyph. Its
                // logical character is retained with zero width at the edge.
                let first = line.glyphs.iter().map(|g| g.start).min().unwrap_or(0);
                let last = line.glyphs.iter().map(|g| g.end).max().unwrap_or(first);
                let mut coords = Vec::with_capacity(bytes.len());
                for &byte in bytes {
                    let cursor =
                        cosmic_text::Cursor::new(line.line_i, (byte - at).clamp(first, last));
                    let Some(x) = line.cursor_position(&cursor) else {
                        break;
                    };
                    coords.push(if rtl {
                        (x1 - x) * scale
                    } else {
                        (x - x0) * scale
                    });
                }
                if coords.len() == bytes.len() {
                    run.set_character_positions(
                        coords
                            .windows(2)
                            .map(|v| v[0].min(v[1]))
                            .collect::<Vec<_>>(),
                    );
                    run.set_character_widths(
                        coords
                            .windows(2)
                            .map(|v| (v[1] - v[0]).abs())
                            .collect::<Vec<_>>(),
                    );
                }
            }
        }
        // Long lines can need multiple AccessKit nodes even without a
        // line break. Link adjacent pieces so line navigation stays correct.
        if let Some((previous, last)) = preceding
            && !value[..bytes[0]].ends_with('\n')
            && row == last
        {
            nodes[previous].1.set_next_on_line(run_id);
            run.set_previous_on_line(nodes[previous].0);
        }
        preceding = Some((nodes.len(), row));
        run.set_bounds(physical(bounds, scale));
        for (position, offset) in positions.iter_mut().zip([selected.anchor, selected.caret]) {
            if offset >= bytes[0] {
                *position = TextPosition {
                    node: run_id,
                    character_index: bytes.partition_point(|&b| b <= offset).saturating_sub(1),
                };
            }
        }
        nodes[index].1.push_child(run_id);
        nodes.push((run_id, run));
    }
    nodes[index].1.set_text_selection(TextSelection {
        anchor: positions[0],
        focus: positions[1],
    });
}
