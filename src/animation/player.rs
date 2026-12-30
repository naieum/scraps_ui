use super::*;
use std::{cell::RefCell, rc::Rc};
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AnimationEvent {
    Start,
    Iteration(u64),
    End,
    Cancel,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub paused: bool,
    pub rate: f32,
    pub seek_ms: Option<f32>,
    pub cancelled: bool,
    pub epoch: u64,
}
impl Default for Control {
    fn default() -> Self {
        Self {
            paused: false,
            rate: 1.,
            seek_ms: None,
            cancelled: false,
            epoch: 0,
        }
    }
}
impl Control {
    pub fn restart(&mut self) {
        self.cancelled = false;
        self.seek_ms = None;
        self.epoch = self.epoch.wrapping_add(1);
    }
    pub fn seek(&mut self, ms: f32) {
        self.seek_ms = Some(ms);
    }
}
#[derive(Clone, Debug)]
pub enum Driver {
    Clock,
    Hover,
    Press,
    Click,
    Toggle(Signal<bool>),
    State(Signal<f32>),
    Manual(Signal<f32>),
}
type Listener = Rc<dyn Fn(AnimationEvent)>;
#[derive(Clone)]
pub struct Playback {
    pub clip: Arc<Clip>,
    pub timing: Timing,
    pub driver: Driver,
    pub control: Signal<Control>,
    pub start_ms: f32,
    pub hz: f32,
    listener: Option<Listener>,
}
#[derive(Default)]
struct Cursor {
    elapsed: f32,
    age: f32,
    started: bool,
    ended: bool,
    iteration: u64,
    epoch: u64,
    seek: Option<f32>,
    click: Option<f32>,
    listener: Option<Listener>,
}
impl Cursor {
    fn emit(&self, event: AnimationEvent) {
        if let Some(f) = &self.listener {
            f(event);
        }
    }
    fn cancel(&mut self) {
        if self.started && !self.ended {
            self.emit(AnimationEvent::Cancel);
        }
        self.started = false;
        self.ended = false;
    }
    fn lifecycle(&mut self, m: Moment) {
        if m.phase == Phase::Before {
            self.started = false;
            self.ended = false;
            return;
        }
        if !self.started {
            self.emit(AnimationEvent::Start);
            self.started = true;
        } else if m.phase == Phase::Active && m.iteration != self.iteration {
            self.emit(AnimationEvent::Iteration(m.iteration));
        }
        if m.phase == Phase::After && !self.ended {
            self.emit(AnimationEvent::End);
        }
        self.ended = m.phase == Phase::After;
        self.iteration = m.iteration;
    }
}
impl Drop for Cursor {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl Playback {
    pub fn new(clip: Arc<Clip>) -> Self {
        let mut timing = clip.timing.clone();
        let driver = match clip.trigger {
            Trigger::Hover => Driver::Hover,
            Trigger::Press => Driver::Press,
            Trigger::Click => Driver::Click,
            _ => Driver::Clock,
        };
        if !clip.is_css() && clip.trigger == Trigger::Loop && clip.can_loop {
            timing.iterations = f32::INFINITY;
        }
        let control = Signal::new(Control {
            paused: timing.paused,
            ..Default::default()
        });
        Self {
            timing,
            hz: clip.paint_hz,
            clip,
            driver,
            control,
            start_ms: 0.,
            listener: None,
        }
    }
    pub fn named(id: &str) -> Result<Self> {
        Ok(Self::new(Clip::named(id)?))
    }
    pub fn driver(mut self, d: Driver) -> Self {
        self.driver = d;
        self
    }
    pub fn delay(mut self, ms: f32) -> Self {
        self.timing.delay_ms = ms;
        self
    }
    pub fn duration(mut self, ms: f32) -> Self {
        self.timing.duration_ms = ms.max(0.);
        self
    }
    pub fn repeat(mut self, iterations: f32) -> Self {
        if self.clip.can_loop || self.clip.is_css() {
            self.timing.iterations = iterations.max(0.);
        }
        self
    }
    pub fn on_event(mut self, listener: impl Fn(AnimationEvent) + 'static) -> Self {
        self.listener = Some(Rc::new(listener));
        self
    }
    fn apply(&self, e: &mut Element, c: &mut MotionCtx<'_>) {
        let value = self.control.get();
        let key = format!("player/{}/{}", c.index, self.clip.id);
        let state = c
            .state
            .get_or_init(key, || {
                Rc::new(RefCell::new(Cursor {
                    elapsed: self.start_ms,
                    listener: self.listener.clone(),
                    ..Default::default()
                }))
            })
            .peek();
        let mut cursor = state.borrow_mut();
        cursor.listener = self.listener.clone();
        let mut dt = ((c.age - cursor.age) * 1000.).max(0.);
        cursor.age = c.age;
        if value.cancelled {
            cursor.cancel();
            return;
        }
        if cursor.epoch != value.epoch {
            cursor.cancel();
            cursor.elapsed = self.start_ms;
            cursor.epoch = value.epoch;
            cursor.seek = None;
            dt = 0.;
        }
        let timing = &self.timing;
        let mut moving = !value.paused && value.rate != 0.;
        let timeline = match timing.timeline {
            Timeline::Clock => None,
            Timeline::ScrollX => Some(c.scroll_progress.x),
            Timeline::ScrollY => Some(c.scroll_progress.y),
            Timeline::ViewX => Some(c.view_progress.x),
            Timeline::ViewY => Some(c.view_progress.y),
        };
        let progress = |v: f32| timing.delay_ms + v.clamp(0., 1.) * timing.duration_ms;
        let mut driven = false;
        let mut direct = None;
        if let Some(p) = timeline {
            let [lo, hi] = timing.range;
            let p = ((p - lo) / (hi - lo)).clamp(0., 1.);
            cursor.elapsed = progress(p);
            moving = false;
            driven = true;
            direct = Some(p);
        } else {
            match &self.driver {
                Driver::Manual(s) => {
                    let p = s.get().clamp(0., 1.);
                    cursor.elapsed = progress(p);
                    moving = false;
                    driven = true;
                    direct = Some(p);
                }
                Driver::Clock => {
                    if moving {
                        cursor.elapsed += dt * value.rate;
                    }
                }
                Driver::Click => {
                    let Some(age) = c.interaction.click_age else {
                        return;
                    };
                    let stamp = c.age - age;
                    if cursor.click.is_none_or(|t| (t - stamp).abs() > 0.0001) {
                        cursor.cancel();
                        cursor.elapsed = self.start_ms + age * 1000.;
                        cursor.click = Some(stamp);
                    } else if moving {
                        cursor.elapsed += dt * value.rate;
                    }
                }
                driver => {
                    let target = match driver {
                        Driver::Hover => f32::from(c.interaction.hovered),
                        Driver::Press => f32::from(c.interaction.pressed),
                        Driver::Toggle(v) => f32::from(v.get()),
                        Driver::State(s) => s.get(),
                        _ => 0.,
                    };
                    let end = if target <= 0. { 0. } else { progress(target) };
                    if moving {
                        let diff = end - cursor.elapsed;
                        let step = dt * value.rate.abs();
                        if diff.abs() <= step || timing.duration_ms == 0. {
                            cursor.elapsed = end;
                            moving = false;
                        } else {
                            cursor.elapsed += step * diff.signum();
                        }
                    }
                    if cursor.elapsed <= 0. && end <= 0. {
                        cursor.started = false;
                        cursor.ended = false;
                        return;
                    }
                    driven = true;
                }
            }
        }
        if !driven && value.seek_ms != cursor.seek {
            if let Some(time) = value.seek_ms {
                cursor.elapsed = time;
            }
            cursor.seek = value.seek_ms;
        }
        let mut m = timing.at(cursor.elapsed);
        if let Some(p) = direct
            && p == 1.
            && timing.iterations.is_infinite()
        {
            m.progress = if timing.direction == Direction::Reverse {
                0.
            } else {
                1.
            };
        }
        cursor.lifecycle(m);
        if moving
            && (driven
                || if value.rate > 0. {
                    m.phase != Phase::After
                } else {
                    m.phase != Phase::Before
                })
        {
            if !driven && m.phase == Phase::Before && value.rate > 0. {
                c.repaint_after(((timing.delay_ms - cursor.elapsed) / (1000. * value.rate)) as f64);
            } else {
                c.animate(self.hz.max(1.));
            }
        }
        if m.applies || driven {
            self.clip
                .sample_with(m.progress, timing)
                .apply(e, css::Geometry::from(&*c));
        }
    }
    pub fn attach(self, e: Element) -> Element {
        let hit = matches!(self.driver, Driver::Hover | Driver::Press | Driver::Click);
        e.when(hit, |e| e.on_event(|_, _| {}))
            .motion(move |e, c| self.apply(e, c))
    }
}
/// Signal-driven transition. A new target restarts from the current interpolated value.
#[derive(Clone)]
pub struct Transition {
    pub property: String,
    pub target: Signal<css::Value>,
    pub timing: Timing,
    pub hz: f32,
}
#[derive(Clone)]
struct TransitionState {
    from: css::Value,
    to: css::Value,
    start: f32,
}
impl Transition {
    pub fn new(property: impl Into<String>, target: Signal<css::Value>, duration_ms: f32) -> Self {
        Self {
            property: property.into(),
            target,
            timing: Timing {
                duration_ms,
                easing: Easing::Bezier([0.25, 0.1, 0.25, 1.]),
                fill: FillMode::Both,
                ..Default::default()
            },
            hz: 60.,
        }
    }
    pub fn attach(self, e: Element) -> Element {
        e.motion(move |e, c| {
            let value = self.target.get();
            let now = c.age * 1000.;
            let memory =
                c.state
                    .get_or_init(format!("transition/{}/{}", c.index, self.property), || {
                        TransitionState {
                            from: value.clone(),
                            to: value.clone(),
                            start: now,
                        }
                    });
            let mut state = memory.peek();
            let moment = self.timing.at(now - state.start);
            let amount = self.timing.easing.sample(moment.progress);
            let current = state.from.interpolate(&state.to, amount);
            if value != state.to {
                state = TransitionState {
                    from: current.clone(),
                    to: value,
                    start: now,
                };
                memory.replace(state.clone());
                c.animate(self.hz);
            } else if state.from != state.to && moment.phase != Phase::After {
                c.animate(self.hz);
            }
            current.apply(
                &self.property,
                e,
                css::Geometry::from(&*c),
                self.timing.composition,
            );
        })
    }
}
impl Element {
    pub fn play(self, playback: Playback) -> Self {
        playback.attach(self)
    }
    pub fn animate(self, id: &str) -> Result<Self> {
        Ok(self.play(Playback::named(id)?))
    }
    pub fn transition(self, transition: Transition) -> Self {
        transition.attach(self)
    }
    pub fn animate_role(self, ui: &Ui, role: &str) -> Result<Self> {
        let id = ui
            .components
            .manifest(&self.tag)
            .and_then(|m| m.animations.get(role))
            .with_context(|| format!("missing {}.{} animation", self.tag, role))?;
        self.animate(id)
    }
}
