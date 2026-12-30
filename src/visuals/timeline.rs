use crate::{Result, prelude::*};
use anyhow::{Context, ensure};
use serde::{Deserialize, Serialize};
use std::{cell::Cell, collections::HashSet, rc::Rc};

const RULER: f32 = 36.;
const HEIGHT: f32 = 48.;

/// Times in this module are seconds. Clips may overlap within a track.
/// Later clips are drawn above earlier clips.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineClip {
    pub id: String,
    pub label: String,
    pub start: f64,
    pub duration: f64,
    pub color: Color,
}
impl TimelineClip {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        start: f64,
        duration: f64,
        color: Color,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            start,
            duration,
            color,
        }
    }
    pub fn end(&self) -> f64 {
        self.start + self.duration
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineTrack {
    pub label: String,
    pub clips: Vec<TimelineClip>,
}
impl TimelineTrack {
    pub fn new(label: impl Into<String>, clips: impl IntoIterator<Item = TimelineClip>) -> Self {
        Self {
            label: label.into(),
            clips: clips.into_iter().collect(),
        }
    }
}
fn validate(duration: f64, tracks: &[TimelineTrack]) -> Result<()> {
    ensure!(
        (0.001..=1e8).contains(&duration),
        "invalid timeline duration"
    );
    let mut ids = HashSet::new();
    for clip in tracks.iter().flat_map(|t| &t.clips) {
        ensure!(
            !clip.id.trim().is_empty() && ids.insert(&clip.id),
            "empty or duplicate clip key"
        );
        validate_time(duration, clip.start, clip.duration)?;
    }
    Ok(())
}
fn validate_time(duration: f64, start: f64, len: f64) -> Result<()> {
    ensure!(
        start >= 0.
            && len > 0.
            && start + len <= duration + duration * 1e-12
            && start + len > start,
        "clip outside timeline"
    );
    Ok(())
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct View {
    start: f64,
    len: f64,
}
impl View {
    fn x(self, time: f64) -> f32 {
        ((time - self.start) / self.len) as f32
    }
    fn time(self, fraction: f32) -> f64 {
        self.start + self.len * fraction as f64
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Handle {
    Left,
    Right,
    Body,
}
#[derive(Clone, PartialEq)]
enum Gesture {
    Scrub,
    Clip {
        track: usize,
        clip: TimelineClip,
        handle: Handle,
    },
}

struct Model {
    key: String,
    duration: f64,
    tracks: Signal<Vec<TimelineTrack>>,
    selected: Signal<Option<String>>,
    playhead: Signal<f64>,
    playing: Signal<bool>,
    repeat: Signal<bool>,
    snap: Signal<f64>,
    last: Cell<Option<f64>>,
    view: Signal<View>,
}
/// An editable multi-track timeline with scrubbing, trimming and playback.
/// The playhead is a clock for your app. Rendering media is up to the app.
#[derive(Clone)]
pub struct Timeline(Rc<Model>);
impl Timeline {
    pub fn new(
        key: impl Into<String>,
        duration: f64,
        tracks: impl IntoIterator<Item = TimelineTrack>,
    ) -> Result<Self> {
        let tracks = tracks.into_iter().collect::<Vec<_>>();
        validate(duration, &tracks)?;
        Ok(Self(Rc::new(Model {
            key: key.into(),
            duration,
            tracks: Signal::new(tracks),
            selected: Signal::default(),
            playhead: Signal::default(),
            playing: Signal::default(),
            repeat: Signal::default(),
            snap: Signal::new(0.1f64.min(duration)),
            last: Cell::default(),
            view: Signal::new(View {
                start: 0.,
                len: duration,
            }),
        })))
    }
    pub fn duration(&self) -> f64 {
        self.0.duration
    }
    pub fn tracks(&self) -> Vec<TimelineTrack> {
        self.0.tracks.get()
    }
    pub fn selected(&self) -> Option<String> {
        self.0.selected.get()
    }
    pub fn position(&self) -> f64 {
        self.0.playhead.get()
    }
    pub fn is_playing(&self) -> bool {
        self.0.playing.get()
    }
    pub fn set_looping(&self, enabled: bool) {
        self.0.repeat.set(enabled)
    }
    pub fn set_snap(&self, seconds: f64) -> Result<()> {
        ensure!(
            (0.0..=self.duration()).contains(&seconds),
            "invalid snap interval"
        );
        self.0.snap.set(seconds);
        Ok(())
    }
    pub fn replace_tracks(&self, tracks: Vec<TimelineTrack>) -> Result<()> {
        validate(self.duration(), &tracks)?;
        self.0.tracks.set(tracks);
        if self.selected().is_some_and(|key| self.clip(&key).is_none()) {
            self.0.selected.set(None)
        }
        Ok(())
    }
    pub fn clip(&self, id: &str) -> Option<(usize, TimelineClip)> {
        self.0.tracks.with(|tracks| {
            tracks
                .iter()
                .enumerate()
                .find_map(|(i, t)| t.clips.iter().find(|c| c.id == id).map(|c| (i, c.clone())))
        })
    }
    pub fn place(&self, id: &str, track: usize, start: f64, duration: f64) -> Result<()> {
        validate_time(self.duration(), start, duration)?;
        self.0.tracks.update(|tracks| {
            ensure!(track < tracks.len(), "unknown track");
            let (from, index) = locate(tracks, id)?;
            let c = &mut tracks[from].clips[index];
            c.start = start;
            c.duration = duration;
            if from != track {
                let clip = tracks[from].clips.remove(index);
                tracks[track].clips.push(clip);
            }
            Ok(())
        })
    }
    pub fn remove(&self, id: &str) -> Result<()> {
        self.0.tracks.update(|tracks| -> Result<()> {
            let (track, i) = locate(tracks, id)?;
            tracks[track].clips.remove(i);
            Ok(())
        })?;
        if self.selected().as_deref() == Some(id) {
            self.0.selected.set(None)
        }
        Ok(())
    }
    pub fn seek(&self, seconds: f64) {
        if seconds.is_finite() {
            self.0.playhead.set(seconds.clamp(0., self.duration()));
            self.0.last.set(None)
        }
    }
    pub fn play(&self) {
        if self.position() >= self.duration() {
            self.seek(0.)
        }
        self.0.last.set(None);
        self.0.playing.set(true);
    }
    pub fn pause(&self) {
        self.0.last.set(None);
        self.0.playing.set(false)
    }
    pub fn toggle(&self) {
        if self.is_playing() {
            self.pause()
        } else {
            self.play()
        }
    }
    /// Advance the playhead by a nonnegative delta. Mounted timelines do
    /// this automatically from the runtime clock during playback.
    pub fn advance(&self, delta: f64) {
        if !delta.is_finite() || delta <= 0. {
            return;
        }
        let end = self.duration();
        let next = self.0.playhead.peek() + delta;
        if next >= end && self.0.repeat.peek() {
            self.0.playhead.set(next.rem_euclid(end))
        } else {
            self.0.playhead.set(next.min(end));
            if next >= end {
                self.pause()
            }
        }
    }
    pub fn zoom_at(&self, seconds: f64, factor: f64) {
        if !seconds.is_finite() || !factor.is_finite() || factor <= 0. {
            return;
        }
        let old = self.0.view.peek();
        let center = seconds.clamp(old.start, old.start + old.len);
        let len = (old.len / factor).clamp(self.duration() / 1000., self.duration());
        let start =
            (center - (center - old.start) * len / old.len).clamp(0., self.duration() - len);
        self.0.view.set(View { start, len });
    }
    pub fn pan_by(&self, seconds: f64) {
        if !seconds.is_finite() {
            return;
        }
        let View { start, len } = self.0.view.peek();
        self.0.view.set(View {
            start: (start + seconds).clamp(0., self.duration() - len),
            len,
        });
    }
    pub fn visible_range(&self) -> std::ops::Range<f64> {
        let v = self.0.view.get();
        v.start..(v.start + v.len)
    }
    fn snap(&self, time: f64) -> f64 {
        let step = self.0.snap.peek();
        if step > 0. {
            (time / step).round() * step
        } else {
            time
        }
    }
    fn step(&self) -> f64 {
        let step = self.0.snap.peek();
        if step > 0. {
            step
        } else {
            self.duration() / 1000.
        }
    }
    pub fn clip_key(&self, id: &str) -> String {
        format!("{}/clip/{id}", self.0.key)
    }

    pub fn element(&self, ui: &Ui) -> Element {
        let t = ui.theme();
        let v = self.0.view.get();
        let control = self.clone();
        let clock = self.clone();
        let handle = self.clone();
        let grid = self.clone();
        let info = self.clone();
        let play = button(if self.is_playing() { "Pause" } else { "Play" })
            .key(format!("{}/play", self.0.key))
            .h(27.)
            .px(4.)
            .full_width()
            .on_click(move |_| control.toggle());
        let mut names = col![div().h(RULER).px(6.).center().child(play)]
            .w(if ui.size.x < 360. { 76. } else { 107. })
            .shrink(0.);
        let mut lane = div()
            .key(&self.0.key)
            .flex_1()
            .clip()
            .focusable()
            .role(Role::Slider)
            .label("Playhead in seconds")
            .cursor(Cursor::Crosshair)
            .accessible(move |a| {
                a.node.set_min_numeric_value(0.);
                a.node.set_max_numeric_value(info.duration());
                a.node.set_numeric_value(info.position());
                a.node.set_numeric_value_step(info.step());
                a.node.add_action(accesskit::Action::Increment);
                a.node.add_action(accesskit::Action::Decrement);
                a.node.add_action(accesskit::Action::SetValue);
            })
            .on_event(move |ctx, e| handle.event(ctx, e))
            .paint(move |p| grid.draw_grid(p, v))
            .paint_above(move |p| clock.draw_cursor(p, v));
        let tracks = self.0.tracks.get();
        let height = RULER + tracks.len() as f32 * HEIGHT;
        for (index, track) in tracks.iter().enumerate() {
            names = names.child(
                row![
                    text(track.label.clone())
                        .ellipsis()
                        .weight(550)
                        .text_size(12.)
                        .flex_1()
                ]
                .h(HEIGHT)
                .shrink(0.)
                .px(10.)
                .items_center()
                .bg(t.surface),
            );
            for clip in &track.clips {
                lane = lane.child(self.block(index, clip, v, t));
            }
        }
        col![
            row![names, lane]
                .h(height)
                .min_h(pct(100.))
                .shrink(0.)
                .full_width()
        ]
        .direction(Direction::Ltr)
        .size_full()
        .scroll_y()
        .bg(t.surface_alt)
        .tag("timeline")
    }
    fn block(&self, track: usize, clip: &TimelineClip, v: View, t: Theme) -> Element {
        let id = clip.id.clone();
        let active = self.selected().as_deref() == Some(&id);
        let color = clip.color;
        let timeline = self.clone();
        let adjust = self.clone();
        let begin = clip.start;
        let step = self.step();
        let end = self.duration() - clip.duration;
        row![
            text(clip.label.clone())
                .text_size(12.)
                .weight(600)
                .ellipsis()
                .flex_1()
        ]
        .items_center()
        .px(9.)
        .clip()
        .absolute()
        .top(RULER + track as f32 * HEIGHT + 6.)
        .left(pct(v.x(begin) * 100.))
        .w(pct((clip.duration / v.len) as f32 * 100.))
        .h(HEIGHT - 12.)
        .key(self.clip_key(&id))
        .z_index(i32::from(active))
        .focusable()
        .rounded(6.)
        .border(
            if active { 2. } else { 1. },
            if active { t.fg } else { color },
        )
        .bg(t.surface.mix(color, if active { 0.5 } else { 0.28 }))
        .cursor(Cursor::Grab)
        .role(Role::Slider)
        .label(format!(
            "{}, track {}, {:.2} seconds",
            clip.label,
            track + 1,
            clip.duration
        ))
        .accessible(move |a| {
            a.node.set_numeric_value(begin);
            a.node.set_numeric_value_step(step);
            a.node.set_min_numeric_value(0.);
            a.node.set_max_numeric_value(end.max(0.));
            a.node.add_action(accesskit::Action::Increment);
            a.node.add_action(accesskit::Action::Decrement);
            a.node.add_action(accesskit::Action::SetValue);
        })
        .on_event(move |ctx, e| {
            match e {
                Event::Focus => {
                    timeline.0.selected.set(Some(id.clone()));
                }
                Event::Access(
                    AccessAction::Increment | AccessAction::Decrement | AccessAction::SetNumber(_),
                ) => {
                    if let Some((row, c)) = adjust.clip(&id) {
                        let time = match e {
                            Event::Access(AccessAction::SetNumber(t)) => *t,
                            Event::Access(AccessAction::Increment) => c.start + step,
                            _ => c.start - step,
                        };
                        let _ = adjust.place(&id, row, time.clamp(0., end.max(0.)), c.duration);
                    }
                }
                _ => return,
            }
            ctx.stop()
        })
        .paint_above(move |p| {
            if p.bounds.w > 15. {
                for x in [4., p.bounds.w - 4.] {
                    p.canvas
                        .line(vec2(x, 10.), vec2(x, p.bounds.h - 10.), 1.5, color);
                }
            }
        })
    }

    fn event(&self, ctx: &mut EventCtx<'_>, e: &Event) {
        let held = ctx.state.signal::<Option<Gesture>>("gesture", None);
        let v = self.0.view.peek();
        let width = ctx.rect.w.max(1.);
        let point = ctx.local;
        let here = v.time(point.x / width);
        let step = self.step() * if ctx.modifiers.shift { 10. } else { 1. };
        match e {
            Event::Down(Button::Primary) => {
                let index = ((point.y - RULER) / HEIGHT).floor() as isize;
                let hit = self.0.tracks.with(|tracks| {
                    let track = tracks.get(usize::try_from(index).ok()?)?;
                    let selected = self.selected();
                    let clip = track
                        .clips
                        .iter()
                        .rev()
                        .filter(|c| {
                            let y = (point.y - RULER) % HEIGHT;
                            (6.0..=HEIGHT - 6.).contains(&y) && c.start <= here && here <= c.end()
                        })
                        .max_by_key(|c| selected.as_deref() == Some(&c.id))?;
                    let x = v.x(clip.start) * width;
                    let w = (clip.duration / v.len) as f32 * width;
                    let edge = (w * 0.22).min(8.);
                    let handle = if point.x < x + edge {
                        Handle::Left
                    } else if point.x > x + w - edge {
                        Handle::Right
                    } else {
                        Handle::Body
                    };
                    Some((clip.clone(), handle))
                });
                self.pause();
                if let Some((clip, handle)) = hit {
                    self.0.selected.set(Some(clip.id.clone()));
                    held.set(Some(Gesture::Clip {
                        track: index as usize,
                        clip,
                        handle,
                    }));
                } else {
                    self.0.selected.set(None);
                    self.seek(here);
                    held.set(Some(Gesture::Scrub));
                }
            }
            Event::Drag { total, .. } => match held.peek() {
                Some(Gesture::Scrub) => self.seek(here),
                Some(Gesture::Clip {
                    track,
                    clip,
                    handle,
                }) => {
                    let count = self.0.tracks.with(Vec::len);
                    if count == 0 {
                        return;
                    }
                    let delta = total.x as f64 * v.len / width as f64;
                    let min = self.step().min(clip.duration);
                    let end = clip.end().min(self.duration());
                    let (row, start, len) = match handle {
                        Handle::Body => {
                            let row = track
                                .saturating_add_signed((total.y / HEIGHT).round() as isize)
                                .min(count - 1);
                            (
                                row,
                                self.snap(clip.start + delta)
                                    .clamp(0., (self.duration() - clip.duration).max(0.)),
                                clip.duration,
                            )
                        }
                        Handle::Left => {
                            let start =
                                self.snap(clip.start + delta).clamp(0., (end - min).max(0.));
                            (track, start, end - start)
                        }
                        Handle::Right => {
                            let stop = self
                                .snap(end + delta)
                                .clamp((clip.start + min).min(self.duration()), self.duration());
                            (track, clip.start, stop - clip.start)
                        }
                    };
                    let _ = self.place(&clip.id, row, start, len);
                }
                None => return,
            },
            Event::Cancel | Event::KeyDown(Key::Escape) => {
                if let Some(Gesture::Clip { track, clip, .. }) = held.replace(None) {
                    let _ = self.place(&clip.id, track, clip.start, clip.duration);
                }
                self.0.selected.set(None);
            }
            Event::Up(Button::Primary) | Event::DragEnd => held.set(None),
            Event::KeyDown(Key::Space) => self.toggle(),
            Event::KeyDown(Key::Home) => {
                self.seek(0.);
                self.pan_by(-self.duration());
            }
            Event::KeyDown(Key::End) => {
                self.seek(self.duration());
                self.pan_by(self.duration());
            }
            Event::KeyDown(Key::Backspace | Key::Delete) => {
                if let Some(id) = self.selected() {
                    let _ = self.remove(&id);
                }
            }
            Event::KeyDown(k @ (Key::Left | Key::Right | Key::Up | Key::Down))
                if ctx.modifiers.alt =>
            {
                if let Some(id) = self.selected()
                    && let Some((row, c)) = self.clip(&id)
                {
                    let (row, time) = match k {
                        Key::Up => (row.saturating_sub(1), c.start),
                        Key::Down => (row + 1, c.start),
                        Key::Left => (row, c.start - step),
                        _ => (row, c.start + step),
                    };
                    let _ = self.place(
                        &id,
                        row,
                        time.clamp(0., (self.duration() - c.duration).max(0.)),
                        c.duration,
                    );
                }
            }
            Event::KeyDown(Key::Left) | Event::Access(AccessAction::Decrement) => {
                self.seek(self.position() - step)
            }
            Event::KeyDown(Key::Right) | Event::Access(AccessAction::Increment) => {
                self.seek(self.position() + step)
            }
            Event::Access(AccessAction::SetNumber(n)) => self.seek(*n),
            Event::KeyDown(Key::Char(c)) if c == "+" || c == "=" => {
                self.zoom_at(self.position(), 1.5)
            }
            Event::KeyDown(Key::Char(c)) if c == "-" => self.zoom_at(self.position(), 1. / 1.5),
            Event::Wheel(delta) if ctx.modifiers.command() => {
                self.zoom_at(here, (-delta.y as f64 * 0.006).exp())
            }
            Event::Wheel(delta) if ctx.modifiers.shift || delta.x.abs() > delta.y.abs() => {
                self.pan_by(
                    if delta.x.abs() > delta.y.abs() {
                        delta.x
                    } else {
                        delta.y
                    } as f64
                        * v.len
                        / width as f64,
                );
            }
            _ => return,
        }
        ctx.change(self.position() as f32);
        ctx.stop()
    }

    fn draw_grid(&self, p: &mut PaintCtx<'_>, v: View) {
        let w = p.bounds.w;
        let h = p.bounds.h;
        if w <= 1. || h <= 1. {
            return;
        }
        let t = p.theme;
        let c = &mut p.canvas;
        c.rect(Rect::new(0., 0., w, RULER), 0., t.surface);
        for i in 0..self.0.tracks.with(Vec::len) {
            let y = RULER + i as f32 * HEIGHT;
            if i % 2 == 0 {
                c.rect(Rect::new(0., y, w, HEIGHT), 0., t.bg);
            }
            c.line(vec2(0., y), vec2(w, y), 1., t.border);
        }
        let step = super::chart::nice(v.len * 75. / w as f64);
        let start = (v.start / step).ceil();
        for i in 0..=(w / 40.).ceil() as usize + 1 {
            let time = (start + i as f64) * step;
            let x = v.x(time) * w;
            if x > w {
                break;
            }
            c.line(vec2(x, 25.), vec2(x, h), 1., t.border);
            c.label(
                vec2(x + 4., 6.),
                format!("{}s", super::chart::number(time)),
                11.,
                t.fg_muted,
            );
        }
    }
    fn draw_cursor(&self, p: &mut PaintCtx<'_>, v: View) {
        let time = if self.is_playing() {
            if let Some(previous) = self.0.last.replace(Some(p.time)) {
                self.advance(p.time - previous)
            }
            p.animate(60.);
            self.0.playhead.peek()
        } else {
            self.position()
        };
        let w = p.bounds.w;
        let x = v.x(time) * w;
        if x >= 0. && x <= w {
            let color = p.theme.primary;
            p.canvas.line(vec2(x, 23.), vec2(x, p.bounds.h), 2., color);
            p.canvas.polygon(
                &[
                    vec2(x - 6., 19.),
                    vec2(x + 6., 19.),
                    vec2(x + 6., 26.),
                    vec2(x, 32.),
                    vec2(x - 6., 26.),
                ],
                color,
            );
        }
    }
}
fn locate(tracks: &[TimelineTrack], id: &str) -> Result<(usize, usize)> {
    tracks
        .iter()
        .enumerate()
        .find_map(|(row, t)| {
            t.clips
                .iter()
                .position(|c| c.id == id)
                .map(|index| (row, index))
        })
        .context("unknown clip")
}
