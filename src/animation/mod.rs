//! Deterministic animation playback for both BamboUI JSON schemas. A clip is
//! immutable and shareable. Each mounted element owns its own playback cursor.
pub mod css;
mod easing;
mod player;
mod timing;
use crate::prelude::*;
use anyhow::{Context, Result, bail, ensure};
pub use easing::{Curve, Easing, Jump, Side};
pub use player::{AnimationEvent, Control, Driver, Playback, Transition};
use serde_json::Value as Json;
use std::{
    collections::BTreeMap,
    sync::{Arc, LazyLock, Mutex},
};
pub use timing::{Composition, Direction, FillMode, Moment, Phase, Timeline, Timing};
pub const PRESETS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/animations.rs"));

#[derive(Clone, Debug)]
struct Point<T> {
    at: f32,
    value: T,
    ease: Option<Easing>,
}
#[derive(Clone, Debug)]
struct Track<T>(Vec<Point<T>>);
impl<T> Default for Track<T> {
    fn default() -> Self {
        Self(vec![])
    }
}
impl<T> Track<T> {
    fn insert(&mut self, at: f32, value: T, ease: Option<Easing>) {
        let index = self.0.partition_point(|p| p.at < at);
        let point = Point { at, value, ease };
        if index < self.0.len() && self.0[index].at == at {
            self.0[index] = point;
        } else {
            self.0.insert(index, point);
        }
    }
    fn segment(&self, phase: f32, css: bool, ease: &Easing) -> (&T, &T, f32) {
        let index = self.0.partition_point(|p| p.at <= phase);
        let a = &self.0[index.saturating_sub(1)];
        let b = &self.0[index.min(self.0.len() - 1)];
        if a.at == b.at {
            return (&a.value, &b.value, 0.);
        }
        let easing = if css {
            a.ease.as_ref()
        } else {
            b.ease.as_ref()
        }
        .unwrap_or(ease);
        (
            &a.value,
            &b.value,
            easing.sample((phase - a.at) / (b.at - a.at)),
        )
    }
}
impl Track<f32> {
    fn value(&self, t: f32) -> f32 {
        let (a, b, t) = self.segment(t, false, &Easing::Linear);
        a + (b - a) * t
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Trigger {
    Enter,
    Exit,
    Hover,
    Press,
    Click,
    Toggle,
    State,
    Loop,
    #[default]
    Manual,
}
#[derive(Clone, Debug)]
enum Data {
    Legacy {
        channels: BTreeMap<String, Track<f32>>,
        direct: bool,
    },
    Css(BTreeMap<String, Track<css::Value>>),
}
#[derive(Clone, Debug)]
pub struct Clip {
    pub id: String,
    pub description: String,
    pub inspiration: String,
    pub target: String,
    pub role: String,
    pub scope: String,
    pub trigger: Trigger,
    pub timing: Timing,
    pub paint_hz: f32,
    pub tick_rate: f32,
    pub can_loop: bool,
    data: Data,
}
#[derive(Clone, Debug)]
pub struct Sample {
    pub progress: f32,
    pub offset: Vec2,
    pub scale: f32,
    pub opacity: f32,
    pub properties: BTreeMap<String, css::Value>,
    pub composition: Composition,
}
impl Sample {
    pub fn apply(&self, e: &mut Element, geometry: css::Geometry) {
        use glam::{Mat4, vec3};
        if self.offset != Vec2::ZERO || self.scale != 1. {
            e.visual.transform *= Mat4::from_translation(self.offset.extend(0.))
                * Mat4::from_scale(vec3(self.scale, self.scale, 1.));
        }
        if self.opacity != 1. {
            e.visual.opacity = Some(e.visual.opacity.unwrap_or(1.) * self.opacity.clamp(0., 1.));
        }
        for (key, value) in &self.properties {
            value.apply(key, e, geometry, self.composition);
        }
    }
}
fn number(v: &Json) -> Result<f32> {
    let n = v.as_f64().context("expected numeric keyframe")? as f32;
    ensure!(n.is_finite(), "nonfinite keyframe");
    Ok(n)
}
fn legacy(json: &Json, hz: f32) -> Result<(Data, Timing)> {
    let mut channels: BTreeMap<String, Track<f32>> = BTreeMap::new();
    let mut end = 0f32;
    if let Some(keys) = json["keys"].as_array() {
        for item in keys {
            let at = number(&item["at"])?;
            ensure!(at >= 0., "negative keyframe time");
            end = end.max(at);
            let ease = item["ease"]
                .as_str()
                .map(|s| s.parse::<Easing>().unwrap_or_default());
            for (name, val) in item["values"]
                .as_object()
                .context("expected keyframe values")?
            {
                channels
                    .entry(name.clone())
                    .or_default()
                    .insert(at, number(val)?, ease.clone());
            }
        }
    } else if let Some(data) = json["channels"].as_object() {
        for (name, track) in data {
            let frames = track["frames"]
                .as_array()
                .context("missing channel frames")?;
            ensure!(!frames.is_empty(), "empty channel {name}");
            for (index, v) in frames.iter().enumerate() {
                let at = index as f32 * 1000. / hz;
                end = end.max(at);
                channels
                    .entry(name.clone())
                    .or_default()
                    .insert(at, number(v)?, None);
            }
        }
    }
    ensure!(!channels.is_empty(), "clip has no channels");
    for channel in channels.values_mut() {
        for point in &mut channel.0 {
            point.at /= end.max(f32::EPSILON);
        }
    }
    let duration = if json["duration_ms"].is_null() {
        end
    } else {
        number(&json["duration_ms"])?
    };
    ensure!(duration > 0., "invalid clip duration");
    let timing = Timing {
        duration_ms: duration,
        fill: FillMode::Both,
        ..Default::default()
    };
    Ok((
        Data::Legacy {
            channels,
            direct: json["direct"].as_bool().unwrap_or(false),
        },
        timing,
    ))
}
fn css_data(json: &Json) -> Result<(Data, Timing)> {
    let timing = Timing::parse(&json["animation"])?;
    let mut tracks: BTreeMap<String, Track<css::Value>> = BTreeMap::new();
    for (selector, props) in json["keyframes"]
        .as_object()
        .context("expected keyframes")?
    {
        let data = props.as_object().context("expected property map")?;
        let ease = data
            .get("animation-timing-function")
            .and_then(Json::as_str)
            .map(str::parse::<Easing>)
            .transpose()?;
        for offset in selector.split(',').map(str::trim) {
            let at = match offset {
                "from" => 0.,
                "to" => 1.,
                s => easing::percentage(s)?,
            };
            ensure!((0.0..=1.).contains(&at), "invalid keyframe offset");
            for (key, value) in data {
                if key == "animation-timing-function" {
                    continue;
                }
                let token = value
                    .as_str()
                    .map_or_else(|| value.to_string(), String::from);
                let name = key.replace('_', "-");
                let val = css::Value::parse(&name, &token)
                    .with_context(|| format!("invalid {name} in {selector}"))?;
                tracks
                    .entry(name)
                    .or_default()
                    .insert(at, val, ease.clone());
            }
        }
    }
    ensure!(!tracks.is_empty(), "empty CSS keyframes");
    Ok((Data::Css(tracks), timing))
}
impl Clip {
    pub fn parse(s: &str) -> Result<Self> {
        let json: Json = serde_json::from_str(s)?;
        let val = |k: &str| json[k].as_str().unwrap_or_default().to_owned();
        let id = val("id");
        ensure!(!id.is_empty(), "missing clip id");
        let trigger = match json["trigger"].as_str().unwrap_or("manual") {
            "manual" => Trigger::Manual,
            "enter" => Trigger::Enter,
            "exit" => Trigger::Exit,
            "hover" => Trigger::Hover,
            "press" => Trigger::Press,
            "click" => Trigger::Click,
            "toggle" => Trigger::Toggle,
            "loop" => Trigger::Loop,
            "state" => Trigger::State,
            _ => bail!("unknown trigger"),
        };
        let tick_rate = json["tick_rate"].as_f64().unwrap_or(60.) as f32;
        let paint_hz = json["paint_hz"].as_f64().unwrap_or(tick_rate as f64) as f32;
        ensure!(
            tick_rate > 0. && tick_rate.is_finite() && paint_hz >= 0. && paint_hz.is_finite(),
            "invalid clip frequency"
        );
        let (data, timing) = match json["schema"].as_u64() {
            Some(1) => legacy(&json, tick_rate)?,
            Some(2) => css_data(&json)?,
            _ => bail!("unsupported animation schema"),
        };
        let can_loop = json["loop"].as_bool().unwrap_or(false) || timing.iterations.is_infinite();
        Ok(Self {
            id,
            trigger,
            timing,
            tick_rate,
            paint_hz,
            can_loop,
            data,
            description: val("description"),
            inspiration: val("inspiration"),
            target: val("target"),
            role: val("role"),
            scope: val("scope"),
        })
    }
    pub fn named(id: &str) -> Result<Arc<Self>> {
        static CACHE: LazyLock<Mutex<BTreeMap<String, Arc<Clip>>>> =
            LazyLock::new(Default::default);
        if let Some(clip) = CACHE.lock().unwrap().get(id) {
            return Ok(clip.clone());
        }
        let (_, source) = PRESETS
            .iter()
            .find(|(key, _)| *key == id)
            .with_context(|| format!("unknown animation {id}"))?;
        let clip = Arc::new(Self::parse(source).with_context(|| format!("animation {id}"))?);
        CACHE.lock().unwrap().insert(id.to_owned(), clip.clone());
        Ok(clip)
    }
    pub fn is_css(&self) -> bool {
        matches!(self.data, Data::Css(_))
    }
    pub fn channel(&self, name: &str, phase: f32) -> Option<f32> {
        if let Data::Legacy { channels, .. } = &self.data {
            channels.get(name).map(|track| track.value(phase))
        } else {
            None
        }
    }
    pub fn sample(&self, phase: f32) -> Sample {
        self.sample_with(phase, &self.timing)
    }
    fn sample_with(&self, phase: f32, timing: &Timing) -> Sample {
        let phase = phase.clamp(0., 1.);
        let mut result = Sample {
            progress: phase,
            offset: Vec2::ZERO,
            opacity: 1.,
            scale: 1.,
            properties: BTreeMap::new(),
            composition: timing.composition,
        };
        match &self.data {
            Data::Legacy { channels, direct } => {
                let read =
                    |name: &str, t, default| channels.get(name).map_or(default, |c| c.value(t));
                let progress = read("t", phase, phase);
                let (at, amount) = if *direct { (phase, 1.) } else { (1., progress) };
                result.progress = progress;
                result.scale = 1. + (read("scale", at, 1.) - 1.) * amount;
                result.offset = vec2(read("offset_x", at, 0.), read("offset_y", at, 0.)) * amount;
                result.opacity = read("opacity", if *direct { phase } else { progress }, 1.);
            }
            Data::Css(tracks) => {
                for (name, track) in tracks {
                    let (a, b, t) = track.segment(phase, true, &timing.easing);
                    let value = if !timing.interpolate_size
                        && [a, b]
                            .iter()
                            .any(|v| matches!(v,css::Value::Length(l) if l.intrinsic!=0.))
                    {
                        if t < 0.5 { a.clone() } else { b.clone() }
                    } else {
                        a.interpolate(b, t)
                    };
                    result.properties.insert(name.clone(), value);
                }
            }
        }
        result
    }
    pub fn at(&self, elapsed_ms: f32) -> Option<Sample> {
        let m = self
            .timing
            .at(if self.timing.paused { 0. } else { elapsed_ms });
        m.applies.then(|| self.sample(m.progress))
    }
}
