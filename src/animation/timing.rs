use super::{
    Easing,
    css::split,
    easing::{num, percentage},
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Normal,
    Reverse,
    Alternate,
    AlternateReverse,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillMode {
    #[default]
    None,
    Forwards,
    Backwards,
    Both,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Composition {
    #[default]
    Replace,
    Add,
    Accumulate,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Timeline {
    #[default]
    Clock,
    ScrollX,
    ScrollY,
    ViewX,
    ViewY,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Before,
    Active,
    After,
}
#[derive(Clone, Debug)]
pub struct Timing {
    pub duration_ms: f32,
    pub delay_ms: f32,
    pub easing: Easing,
    pub iterations: f32,
    pub direction: Direction,
    pub fill: FillMode,
    pub composition: Composition,
    pub timeline: Timeline,
    pub range: [f32; 2],
    pub paused: bool,
    pub interpolate_size: bool,
}
impl Default for Timing {
    fn default() -> Self {
        Self {
            duration_ms: 0.,
            delay_ms: 0.,
            easing: Easing::Linear,
            iterations: 1.,
            direction: Direction::Normal,
            fill: FillMode::None,
            composition: Composition::Replace,
            timeline: Timeline::Clock,
            range: [0., 1.],
            paused: false,
            interpolate_size: false,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub phase: Phase,
    pub progress: f32,
    pub iteration: u64,
    pub applies: bool,
}
pub(super) fn ms(s: &str) -> Result<f32> {
    if let Some(n) = s.strip_suffix("ms") {
        num(n)
    } else if let Some(n) = s.strip_suffix('s') {
        Ok(num(n)? * 1000.)
    } else {
        num(s)
    }
}
fn direction(s: &str) -> Result<Direction> {
    Ok(match s {
        "normal" => Direction::Normal,
        "reverse" => Direction::Reverse,
        "alternate" => Direction::Alternate,
        "alternate-reverse" => Direction::AlternateReverse,
        _ => bail!("bad direction {s}"),
    })
}
fn fill(s: &str) -> Result<FillMode> {
    Ok(match s {
        "none" => FillMode::None,
        "both" => FillMode::Both,
        "forwards" => FillMode::Forwards,
        "backwards" => FillMode::Backwards,
        _ => bail!("bad fill mode {s}"),
    })
}
fn count(s: &str) -> Result<f32> {
    if s == "infinite" {
        Ok(f32::INFINITY)
    } else {
        num(s)
    }
}
impl Timing {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.duration_ms.is_finite()
                && self.duration_ms >= 0.
                && self.delay_ms.is_finite()
                && self.iterations >= 0.
                && self.range[0] < self.range[1],
            "invalid animation timing"
        );
        Ok(())
    }
    pub fn shorthand(s: &str) -> Result<(Self, Option<String>)> {
        let mut timing = Self {
            easing: "ease".parse()?,
            ..Default::default()
        };
        let mut name = None;
        let mut times = 0;
        for token in split(s, ' ')? {
            if token.ends_with('s')
                && let Ok(t) = ms(token)
            {
                match times {
                    0 => timing.duration_ms = t,
                    1 => timing.delay_ms = t,
                    _ => bail!("too many animation times"),
                }
                times += 1;
            } else if let Ok(ease) = token.parse::<Easing>() {
                timing.easing = ease;
            } else if let Ok(dir) = direction(token) {
                timing.direction = dir;
            } else if let Ok(value) = fill(token) {
                timing.fill = value;
            } else if let Ok(n) = count(token) {
                timing.iterations = n;
            } else if matches!(token, "paused" | "running") {
                timing.paused = token == "paused";
            } else {
                ensure!(
                    name.is_none() && !token.contains(['(', ')', ',']),
                    "bad shorthand token {token}"
                );
                name = Some(token.to_string());
            }
        }
        timing.validate()?;
        Ok((timing, name))
    }
    pub fn parse(v: &Value) -> Result<Self> {
        if let Some(s) = v.as_str() {
            return Ok(Self::shorthand(s)?.0);
        }
        let data = v.as_object().context("expected animation timing")?;
        let strval = |name: &str, default: &str| -> String {
            data.get(name)
                .or_else(|| data.get(&name.replace('_', "-")))
                .map_or_else(
                    || default.to_string(),
                    |v| v.as_str().map_or_else(|| v.to_string(), String::from),
                )
        };
        let range = strval("range", "0% 100%");
        let stops = range
            .split_whitespace()
            .filter(|s| s.ends_with('%'))
            .map(percentage)
            .collect::<Result<Vec<_>>>()?;
        ensure!(stops.len() == 2, "expected two timeline offsets");
        let timeline = strval("timeline", "auto");
        let horizontal = timeline
            .split(['(', ')', ' '])
            .any(|v| matches!(v, "x" | "inline"));
        let timeline = match timeline.split('(').next().unwrap() {
            "auto" | "none" => Timeline::Clock,
            "scroll" => {
                if horizontal {
                    Timeline::ScrollX
                } else {
                    Timeline::ScrollY
                }
            }
            "view" => {
                if horizontal {
                    Timeline::ViewX
                } else {
                    Timeline::ViewY
                }
            }
            _ => bail!("invalid animation timeline"),
        };
        let timing = Self {
            duration_ms: ms(&strval("duration_ms", &strval("duration", "0ms")))?,
            delay_ms: ms(&strval("delay_ms", &strval("delay", "0ms")))?,
            easing: strval("timing_function", "ease").parse()?,
            iterations: count(&strval("iteration_count", "1"))?,
            direction: direction(&strval("direction", "normal"))?,
            fill: fill(&strval("fill_mode", "none"))?,
            composition: match strval("composition", "replace").as_str() {
                "replace" => Composition::Replace,
                "add" => Composition::Add,
                "accumulate" => Composition::Accumulate,
                _ => bail!("invalid composition"),
            },
            paused: match strval("play_state", "running").as_str() {
                "paused" => true,
                "running" => false,
                _ => bail!("invalid play state"),
            },
            interpolate_size: matches!(
                strval("interpolate_size", "false").as_str(),
                "true" | "allow-keywords"
            ),
            range: [stops[0], stops[1]],
            timeline,
        };
        timing.validate()?;
        Ok(timing)
    }
    /// Map elapsed milliseconds to directed progress. Each property subsequently
    /// selects its own keyframe segment and applies the segment timing function.
    pub fn at(&self, elapsed_ms: f32) -> Moment {
        let t = elapsed_ms - self.delay_ms;
        let n = self.iterations;
        let active = self.duration_ms > 0. && t < self.duration_ms * n;
        let phase = if t < 0. {
            Phase::Before
        } else if active {
            Phase::Active
        } else {
            Phase::After
        };
        let applies = match phase {
            Phase::Before => matches!(self.fill, FillMode::Backwards | FillMode::Both),
            Phase::Active => true,
            Phase::After => matches!(self.fill, FillMode::Forwards | FillMode::Both),
        };
        let (it, mut p) = match phase {
            Phase::Before => (0, 0.),
            Phase::After if n == 0. => (0, 0.),
            Phase::After if n.is_infinite() => (0, 1.),
            Phase::After if n.fract() == 0. => ((n as u64).saturating_sub(1), 1.),
            Phase::After => (n.floor() as u64, n.fract()),
            Phase::Active => {
                let cycle = t / self.duration_ms;
                (cycle.floor() as u64, cycle.fract())
            }
        };
        let reverse = match self.direction {
            Direction::Normal => false,
            Direction::Reverse => true,
            Direction::Alternate => it % 2 == 1,
            Direction::AlternateReverse => it % 2 == 0,
        };
        if reverse {
            p = 1. - p;
        }
        Moment {
            phase,
            progress: p,
            iteration: it,
            applies,
        }
    }
}
