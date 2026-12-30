use super::paint::thumb;
use super::*;

#[derive(Default)]
pub(super) struct InputState {
    pub pointer: Vec2,
    pub inside: bool,
    origin: Vec2,
    pub hover: Vec<usize>,
    pub pressed: Option<String>,
    pub focus: Option<String>,
    pub history: Vec<Option<String>>,
    pub restore: Option<Option<String>>,
    pub keyboard: bool,
    key_handled: bool,
    modifiers: Modifiers,
    repeat: bool,
    dragging: bool,
    drop_target: Option<usize>,
    thumb: Option<(String, bool, f32)>,
    last_click: Option<(String, Vec2, f64)>,
    depth: u8,
}
impl InputState {
    pub fn interaction(&self, n: &Node, i: usize, now: f64) -> Interaction {
        let m = &n.mem;
        let focused = self.focus.as_deref() == Some(&n.key);
        let pressed = self.pressed.as_deref() == Some(&n.key);
        Interaction {
            hovered: self.hover.contains(&i),
            pressed,
            focused,
            focus_visible: focused && self.keyboard,
            disabled: n.disabled,
            dragging: self.dragging && pressed,
            drop_target: self.drop_target == Some(i),
            hover: m.hover,
            press: m.press,
            focus: m.focus,
            hover_age: (now - m.hover_since).max(0.) as f32,
            press_age: (now - m.press_since).max(0.) as f32,
            click_age: m.last_click.map(|t| (now - t).max(0.) as f32),
            inside: self.inside,
            pointer: n.local(self.pointer),
            scroll: m.scroll,
            max_scroll: m.max,
        }
    }
}
impl Runtime {
    /// Whether an embedding host should reserve keyboard input for the UI.
    pub fn wants_keyboard_input(&self) -> bool {
        self.tree.modal.is_some() || self.focus_index().is_some()
    }
    /// True over an interactive element, during pointer capture, or in a modal.
    /// Purely decorative elements leave the underlying application interactive.
    pub fn wants_pointer_input(&self) -> bool {
        self.tree.modal.is_some()
            || self.input.pressed.is_some()
            || self.input.thumb.is_some()
            || (self.input.inside && self.tree.hit(self.input.pointer, true).is_some())
    }
    pub fn focused(&self) -> Option<&str> {
        self.input.focus.as_deref()
    }
    fn sync_ime(&mut self) {
        let field = self
            .focus_index()
            .map(|i| &self.tree.nodes[i])
            .filter(|n| n.e.editable && !n.e.ime_disabled);
        self.ime.focus(field.map(|n| n.key.as_str()));
    }
    pub fn poll_ime(&mut self) {
        for _ in 0..256 {
            let Some(input) = self.ime.poll() else {
                return;
            };
            if matches!(
                input,
                Input::Candidates(_)
                    | Input::Preedit(..)
                    | Input::Commit(_)
                    | Input::DeleteSurrounding(..)
            ) {
                self.handle(input);
            }
        }
        self.request_paint();
    }
    pub fn editing(&self) -> bool {
        self.focus_index()
            .is_some_and(|i| self.tree.nodes[i].e.editable)
    }
    pub fn focus(&mut self, key: &str) -> bool {
        let Some(i) = self
            .tree
            .resolve(key)
            .filter(|&i| self.tree.active(i) && self.tree.nodes[i].e.focusable)
        else {
            return false;
        };
        self.set_focus(Some(i));
        true
    }
    pub fn pointer(&self) -> Vec2 {
        self.input.pointer
    }
    pub fn interaction(&self, key: &str) -> Option<Interaction> {
        let i = self.tree.resolve(key)?;
        Some(self.input.interaction(&self.tree.nodes[i], i, self.now))
    }
    /// Align a descendant to the start of each of its scrollable ancestors.
    pub fn reveal(&mut self, key: &str) -> bool {
        let Some(i) = self.tree.resolve(key) else {
            for n in &mut self.tree.nodes {
                if let Some(y) = n.e.virtual_scroll.as_ref().and_then(|v| v.locate(key)) {
                    n.mem.target.y = y.clamp(0., n.mem.max.y);
                    n.mem.scroll.y = n.mem.target.y;
                    self.request_build();
                    return true;
                }
            }
            return false;
        };
        let mut at = self.tree.nodes[i].screen().origin();
        for parent in self.tree.path(i).into_iter().skip(1) {
            let n = &mut self.tree.nodes[parent];
            if n.e.scroll.is_none() {
                continue;
            }
            let delta = n.local(at) - n.content.origin();
            n.mem.target = (n.mem.scroll + delta).clamp(Vec2::ZERO, n.mem.max);
            at -= n.mem.target - n.mem.scroll;
        }
        self.request_paint();
        true
    }
    pub fn cursor(&self) -> Cursor {
        if self.inspect {
            return Cursor::Crosshair;
        }
        if self.input.dragging
            && self
                .input
                .pressed
                .as_deref()
                .and_then(|k| self.tree.resolve(k))
                .is_some_and(|i| self.tree.nodes[i].e.drag.key.is_some())
        {
            return Cursor::Grabbing;
        }
        for &i in &self.input.hover {
            let n = &self.tree.nodes[i];
            if n.disabled {
                return Cursor::NotAllowed;
            }
            if n.e.cursor != Cursor::Default {
                return n.e.cursor;
            }
        }
        Cursor::Default
    }
    fn focus_index(&self) -> Option<usize> {
        self.input
            .focus
            .as_deref()
            .and_then(|k| self.tree.resolve(k))
    }
    pub(super) fn set_focus(&mut self, index: Option<usize>) {
        let key = index.map(|i| self.tree.nodes[i].key.clone());
        if key == self.input.focus {
            return;
        }
        let old = self.focus_index();
        self.input.focus = key;
        self.paint = true;
        self.sync_ime();
        if let Some(i) = old {
            self.dispatch(i, Event::Blur, false);
        }
        if let Some(i) = index {
            self.dispatch(i, Event::Focus, false);
        }
    }
    fn cycle_focus(&mut self, reverse: bool) {
        let mut order = self
            .tree
            .order
            .iter()
            .copied()
            .filter(|&i| self.tree.nodes[i].e.focusable && self.tree.active(i))
            .collect::<Vec<_>>();
        if order.is_empty() {
            self.set_focus(None);
            return;
        }
        if reverse {
            order.reverse();
        }
        let next = order
            .iter()
            .position(|&i| Some(i) == self.focus_index())
            .map_or(0, |i| (i + 1) % order.len());
        let i = order[next];
        self.set_focus(Some(i));
        self.ensure_visible(i);
    }
    pub(super) fn ensure_visible(&mut self, i: usize) {
        let bounds = self.tree.nodes[i].screen();
        for a in self.tree.path(i).into_iter().skip(1) {
            let n = &mut self.tree.nodes[a];
            if n.e.scroll.is_none() {
                continue;
            }
            let r = n.screen();
            let d = (bounds.origin() - r.origin()).min(Vec2::ZERO)
                + (bounds.origin() + bounds.extent() - r.origin() - r.extent()).max(Vec2::ZERO);
            n.mem.target = (n.mem.scroll + d).clamp(Vec2::ZERO, n.mem.max);
        }
    }
    pub(super) fn reconcile_input(&mut self) {
        if self.stats.built {
            self.input.drop_target = None;
        }
        if let Some(restore) = self.input.restore.take() {
            self.set_focus(
                restore
                    .and_then(|k| self.tree.resolve(&k))
                    .filter(|&i| self.tree.active(i)),
            );
        }
        if self.input.focus.is_some()
            && self
                .focus_index()
                .is_none_or(|i| !self.tree.active(i) || !self.tree.nodes[i].e.focusable)
        {
            self.set_focus(None);
        }
        if self
            .input
            .pressed
            .as_deref()
            .is_some_and(|k| self.tree.resolve(k).is_none_or(|i| !self.tree.active(i)))
        {
            self.input.pressed = None;
            self.input.dragging = false;
        }
        if self.stats.built && self.input.focus.is_none() {
            if let Some(i) = self.tree.order.iter().copied().find(|i| {
                self.tree.nodes[*i].e.autofocus
                    && self.tree.active(*i)
                    && self.tree.nodes[*i].mem.born == self.now
            }) {
                self.set_focus(Some(i));
            } else if self.tree.modal.is_some() {
                self.cycle_focus(false);
            }
        }
        self.sync_ime();
        self.update_hover();
        self.update_drop_target();
    }
    // Resolve both the capture and the drop target again when layout changes.
    // Node indices can change during a drag, even without another pointer move.
    fn update_drop_target(&mut self) {
        self.input.drop_target = None;
        if !self.input.dragging || !self.input.inside {
            return;
        }
        let Some(i) = self
            .input
            .pressed
            .as_ref()
            .and_then(|k| self.tree.resolve(k))
        else {
            return;
        };
        let src = &self.tree.nodes[i].e.drag;
        if src.key.is_none() {
            return;
        }
        self.input.drop_target = self.input.hover.iter().copied().find(|&j| {
            i != j
                && !self.tree.nodes[j].disabled
                && self.tree.nodes[j]
                    .e
                    .drag
                    .accepts
                    .as_ref()
                    .is_some_and(|g| g == "*" || g == &src.group)
        });
    }
    fn update_hover(&mut self) {
        let hit = if self.input.inside {
            self.tree.hit(self.input.pointer, true)
        } else {
            None
        };
        let path = hit.map_or_else(Vec::new, |i| self.tree.path(i));
        if path == self.input.hover {
            return;
        }
        let old = std::mem::replace(&mut self.input.hover, path);
        for i in old
            .iter()
            .copied()
            .filter(|&i| i < self.tree.nodes.len())
            .collect::<Vec<_>>()
        {
            if !self.input.hover.contains(&i) {
                self.dispatch(i, Event::Leave, false);
            }
        }
        for i in self.input.hover.clone() {
            if !old.contains(&i) {
                self.tree.nodes[i].mem.hover_since = self.now;
                self.dispatch(i, Event::Enter, false);
            }
        }
        self.paint = true;
    }
    pub(super) fn dispatch(&mut self, start: usize, event: Event, bubble: bool) -> bool {
        if self.input.depth >= 32 {
            return true;
        }
        self.input.depth += 1;
        let mut index = Some(start);
        let mut stopped = false;
        while let Some(i) = index {
            let n = &self.tree.nodes[i];
            if n.disabled || n.inert {
                stopped = true;
                break;
            }
            let mut actions = vec![];
            let mut ctx = EventCtx {
                direction: n.e.style.direction,
                #[cfg(feature = "desktop")]
                desktop_window: self.ui.desktop_window.as_ref(),
                state: &n.mem.state,
                key: &n.key,
                time: self.now,
                bounds: n.screen(),
                rect: n.bounds(),
                content: n.content,
                window: self.ui.size,
                local: n.local(self.input.pointer),
                pointer: self.input.pointer,
                modifiers: self.input.modifiers,
                repeat: self.input.repeat,
                theme: n.e.resolved_theme(self.ui.theme),
                text: &mut self.text,
                interaction: self.input.interaction(n, i, self.now),
                actions: &mut actions,
                stopped: false,
            };
            for h in &n.e.handlers {
                h(&mut ctx, &event);
            }
            stopped = ctx.stopped;
            index = if bubble && !n.e.modal { n.parent } else { None };
            for action in actions {
                match action {
                    Action::Host(request) => self.requests.push(request),
                    Action::Send(key, e) => {
                        if let Some(j) = self.tree.resolve(&key) {
                            self.dispatch(j, e, true);
                        }
                    }
                    Action::Emit(e) => {
                        self.dispatch(i, e, true);
                    }
                    Action::Focus(k) => {
                        if let Some(k) = k {
                            self.focus(&k);
                        } else {
                            self.set_focus(None);
                        }
                    }
                    Action::Paint => self.request_paint(),
                    Action::Build => self.request_build(),
                    Action::Layout => self.request_layout(),
                    Action::Overlay(e, modal) => self.show_overlay(*e, modal),
                    Action::Dismiss => self.dismiss_overlay(),
                    Action::Reveal(k) => {
                        self.reveal(&k);
                    }
                    Action::Scroll(p) => {
                        let n = &mut self.tree.nodes[i];
                        n.mem.target = p.clamp(Vec2::ZERO, n.mem.max);
                        self.paint = true;
                    }
                    Action::Theme(t) => self.set_theme(t),
                }
            }
            if stopped {
                break;
            }
        }
        self.input.depth -= 1;
        stopped
    }
    fn focused_event(&mut self, e: Event) -> bool {
        self.focus_index()
            .is_some_and(|i| self.dispatch(i, e, true))
    }
    fn down(&mut self, b: Button) {
        self.input.keyboard = false;
        let hit = self.input.hover.first().copied();
        if b != Button::Primary {
            if let Some(i) = hit {
                self.dispatch(i, Event::Down(b), true);
                if b == Button::Secondary {
                    self.dispatch(i, Event::ContextMenu, true);
                }
            }
            return;
        }
        if hit.is_none() && !self.overlays.is_empty() {
            self.dismiss_overlay();
            return;
        }
        self.input.origin = self.input.pointer;
        self.input.dragging = false;
        for &i in &self.input.hover {
            let n = &self.tree.nodes[i];
            if n.disabled {
                return;
            }
            for vertical in [true, false] {
                if let Some((_, bar)) = thumb(n, vertical)
                    && bar.inset(-3.).contains(n.local(self.input.pointer))
                {
                    self.input.thumb =
                        Some((n.key.clone(), vertical, n.mem.scroll[usize::from(vertical)]));
                    return;
                }
            }
        }
        let focus = self
            .input
            .hover
            .iter()
            .copied()
            .find(|&i| self.tree.nodes[i].e.focusable);
        self.set_focus(focus);
        if let Some(i) = hit {
            let n = &mut self.tree.nodes[i];
            n.mem.press_since = self.now;
            self.input.pressed = Some(n.key.clone());
            self.dispatch(i, Event::Down(b), true);
        }
    }
    fn up(&mut self, b: Button) {
        if b != Button::Primary {
            if let Some(&i) = self.input.hover.first() {
                self.dispatch(i, Event::Up(b), true);
            }
            return;
        }
        self.input.thumb = None;
        let pressed = self
            .input
            .pressed
            .take()
            .and_then(|k| self.tree.resolve(&k));
        if let Some(i) = pressed {
            self.dispatch(i, Event::Up(b), true);
            if self.input.dragging {
                let source = &self.tree.nodes[i].e.drag;
                if let (Some(key), Some(j)) = (&source.key, self.input.drop_target) {
                    let n = &self.tree.nodes[j];
                    let e = DropEvent {
                        key: key.clone(),
                        group: source.group.clone(),
                        after: n.local(self.input.pointer).y > n.rect.h * 0.5,
                    };
                    self.dispatch(j, Event::Drop(e), true);
                }
                self.dispatch(i, Event::DragEnd, true);
            } else if self.input.hover.contains(&i) {
                self.tree.nodes[i].mem.last_click = Some(self.now);
                let key = self.tree.nodes[i].key.clone();
                let twice = self.input.last_click.as_ref().is_some_and(|(k, p, t)| {
                    *k == key && self.now - t <= 0.40 && p.distance(self.input.pointer) < 5.
                });
                self.dispatch(i, Event::Click, true);
                self.input.last_click = if twice {
                    self.dispatch(i, Event::DoubleClick, true);
                    None
                } else {
                    Some((key, self.input.pointer, self.now))
                };
            }
        }
        self.input.dragging = false;
        self.input.drop_target = None;
    }
    fn pointer_move(&mut self, p: Vec2) {
        if !p.is_finite() {
            return;
        }
        let delta = p - self.input.pointer;
        self.input.pointer = p;
        self.input.inside = true;
        self.update_hover();
        let total = p - self.input.origin;
        if let Some((key, vertical, base)) = &self.input.thumb
            && let Some(i) = self.tree.resolve(key)
        {
            let n = &mut self.tree.nodes[i];
            if let Some((track, bar)) = thumb(n, *vertical) {
                let axis = usize::from(*vertical);
                let d = (track.extent() - bar.extent())[axis].max(1.);
                n.mem.scroll[axis] =
                    (base + total[axis] * n.mem.max[axis] / d).clamp(0., n.mem.max[axis]);
                n.mem.target = n.mem.scroll;
            }
            return;
        }
        if let Some(i) = self
            .input
            .pressed
            .as_deref()
            .and_then(|k| self.tree.resolve(k))
        {
            if total.length() > 3. && !self.input.dragging {
                self.input.dragging = true;
                self.dispatch(i, Event::DragStart, true);
            }
            if self.input.dragging {
                self.update_drop_target();
                self.dispatch(i, Event::Drag { delta, total }, true);
            } else {
                self.dispatch(i, Event::Move, true);
            }
        } else if let Some(&i) = self.input.hover.first() {
            self.dispatch(i, Event::Move, true);
        }
    }
    fn wheel(&mut self, mut delta: Vec2) {
        if !delta.is_finite() {
            return;
        }
        if let Some(&i) = self.input.hover.first()
            && self.dispatch(i, Event::Wheel(delta), true)
        {
            return;
        }
        if self.input.modifiers.shift && delta.x == 0. {
            delta = vec2(delta.y, 0.);
        }
        for &i in &self.input.hover {
            let n = &mut self.tree.nodes[i];
            if n.disabled {
                continue;
            }
            if let Some(o) = &n.e.scroll {
                let m = &mut n.mem;
                if o.axis == Axis::Horizontal && delta.x == 0. {
                    delta = vec2(delta.y, 0.);
                }
                let target = (m.target + delta).clamp(Vec2::ZERO, m.max);
                delta -= target - m.target;
                m.target = target;
                if !o.smooth {
                    m.scroll = m.target;
                }
                if delta.length_squared() < 0.0001 {
                    break;
                }
            }
        }
    }
    /// Whether the last key event triggered a shortcut or was handled by a control.
    pub fn key_handled(&self) -> bool {
        self.input.key_handled
    }
    fn key(&mut self, key: Key, down: bool) -> bool {
        if !down {
            return self.focused_event(Event::KeyUp(key));
        }
        self.input.keyboard = true;
        if key == Key::Escape && self.input.dragging {
            self.cancel_pointer();
            return true;
        }
        for shortcut in &self.shortcuts {
            if self.input.repeat && !shortcut.allow_repeat {
                continue;
            }
            if (shortcut.handler)(
                &key,
                self.input.modifiers,
                self.editing(),
                &mut self.requests,
            ) {
                return true;
            }
        }
        if self.focused_event(Event::KeyDown(key.clone())) {
            return true;
        }
        match key {
            Key::Tab => {
                self.cycle_focus(self.input.modifiers.shift);
                return self.input.focus.is_some();
            }
            Key::Escape if self.input.focus.is_some() || !self.overlays.is_empty() => {
                if self.overlays.is_empty() {
                    self.set_focus(None);
                } else {
                    self.dismiss_overlay();
                }
            }
            Key::Space | Key::Enter if !self.editing() && self.input.focus.is_some() => {
                if let Some(i) = self.focus_index() {
                    self.tree.nodes[i].mem.last_click = Some(self.now);
                    self.dispatch(i, Event::Click, true);
                }
            }
            Key::F(12) => self.inspect = !self.inspect,
            Key::F(11) => self.show_bounds = !self.show_bounds,
            Key::Char(c)
                if self.input.modifiers.command()
                    && c.eq_ignore_ascii_case("v")
                    && self.editing() =>
            {
                self.requests.push(Request::Paste)
            }
            _ => return false,
        }
        true
    }
    /// Release a capture without synthesizing a click, for example on touch cancellation.
    pub fn cancel_pointer(&mut self) {
        self.input.inside = false;
        self.input.dragging = false;
        self.input.thumb = None;
        self.input.drop_target = None;
        if let Some(i) = self
            .input
            .pressed
            .take()
            .and_then(|k| self.tree.resolve(&k))
        {
            self.dispatch(i, Event::Cancel, true);
        }
        self.update_hover();
        self.paint = true;
    }
    /// Pointer and wheel coordinates use logical pixels. Positive wheel deltas scroll down/right.
    pub fn handle(&mut self, event: Input) {
        self.handle_at(event, self.now);
    }
    pub fn handle_at(&mut self, event: Input, seconds: f64) {
        if seconds.is_finite() {
            self.now = seconds;
        }
        self.paint = true;
        if matches!(event, Input::Mouse(Button::Primary, false)) && self.inspector.consume_release {
            self.inspector.consume_release = false;
            return;
        }
        if self.inspect {
            match &event {
                Input::Mouse(b, down) => {
                    if *down && *b == Button::Primary {
                        self.inspector.selected = self.pick(self.input.pointer).map(str::to_owned);
                        self.inspector.consume_release = true;
                        self.inspect = false;
                    }
                    return;
                }
                Input::Pointer(p) => {
                    if p.is_finite() {
                        self.input.pointer = *p;
                        self.input.inside = true;
                    }
                    return;
                }
                Input::Key {
                    key: Key::Escape,
                    down: true,
                    ..
                } => {
                    self.inspect = false;
                    return;
                }
                _ => (),
            }
        }
        match event {
            Input::Pointer(p) => self.pointer_move(p),
            Input::Leave => {
                self.input.inside = false;
                self.input.drop_target = None;
                self.update_hover();
            }
            Input::Mouse(b, down) => {
                if down {
                    self.down(b)
                } else {
                    self.up(b)
                }
            }
            Input::Wheel(d) => self.wheel(d),
            Input::Modifiers(m) => self.input.modifiers = m,
            Input::Key {
                key,
                down,
                repeat,
                modifiers,
            } => {
                self.input.modifiers = modifiers;
                self.input.repeat = repeat;
                self.input.key_handled = if self.ime.key(&key, down, modifiers, repeat) {
                    self.poll_ime();
                    true
                } else {
                    self.key(key, down)
                };
                self.input.repeat = false;
            }
            Input::Text(s) => {
                self.focused_event(Event::Text(s));
            }
            Input::Candidates(candidates) => {
                if self.ime.config.active() && self.ime.focused().is_some() {
                    self.ime.candidates = candidates;
                    self.request_paint();
                }
            }
            Input::Commit(s) => {
                if self.ime.config.active() && self.ime.focused().is_some() {
                    self.ime.candidates = Default::default();
                    self.focused_event(Event::Commit(s));
                }
            }
            Input::DeleteSurrounding(at, count) => {
                if self.ime.focused().is_some() {
                    self.focused_event(Event::DeleteSurrounding(at, count));
                }
            }
            Input::Preedit(s, r) => {
                if self.ime.config.active() && self.ime.focused().is_some() {
                    self.focused_event(Event::Preedit(s, r));
                }
            }
            Input::Paste(s) => {
                self.focused_event(Event::Paste(s));
            }
            Input::Focused(false) => {
                self.input.modifiers = Modifiers::default();
                self.cancel_pointer();
                self.set_focus(None);
            }
            Input::Focused(true) => (),
            Input::Files(files) => {
                if let Some(&i) = self.input.hover.first() {
                    self.dispatch(i, Event::Files(files), true);
                }
            }
        }
    }
    pub fn click(&mut self, p: Vec2) {
        self.handle(Input::Pointer(p));
        self.handle(Input::Mouse(Button::Primary, true));
        self.handle(Input::Mouse(Button::Primary, false));
    }
    pub fn click_key(&mut self, key: &str) -> bool {
        if let Some(r) = self.bounds(key) {
            self.click(r.center());
            true
        } else {
            false
        }
    }
}
