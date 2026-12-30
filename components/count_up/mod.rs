use crate::prelude::*;
use anyhow::Result;
use std::rc::Rc;
#[derive(Clone)]
pub struct CountUp {
    pub from: f64,
    pub to: f64,
    pub duration: f32,
    pub delay: f32,
    pub enabled: bool,
    pub hover: bool,
    pub replay: bool,
    pub decimals: Option<usize>,
    pub compact: bool,
    pub easing: String,
    pub prefix: String,
    pub suffix: String,
    pub separator: String,
    pub on_start: Option<Rc<dyn Fn()>>,
    pub on_end: Option<Rc<dyn Fn()>>,
}
impl Default for CountUp {
    fn default() -> Self {
        Self {
            from: 0.,
            to: 1000.,
            duration: 2.,
            delay: 0.,
            enabled: true,
            hover: false,
            replay: false,
            decimals: None,
            compact: false,
            easing: "easeOut".into(),
            prefix: String::new(),
            suffix: String::new(),
            separator: String::new(),
            on_start: None,
            on_end: None,
        }
    }
}
impl CountUp {
    pub fn format(&self, mut value: f64) -> String {
        let mut unit = "";
        if self.compact {
            for (k, symbol) in [(1e12, "T"), (1e9, "B"), (1e6, "M"), (1e3, "K")] {
                if value.abs() >= k {
                    value /= k;
                    unit = symbol;
                    break;
                }
            }
        }
        let places = self
            .decimals
            .unwrap_or_else(|| {
                if !unit.is_empty() {
                    1
                } else {
                    [self.from, self.to]
                        .map(|n| n.to_string().split_once('.').map_or(0, |(_, s)| s.len()))
                        .into_iter()
                        .max()
                        .unwrap()
                }
            })
            .min(12);
        let raw = format!("{:.*}", places, value.abs());
        let (whole, rest) = raw.split_once('.').unwrap_or((&raw, ""));
        let mut s = self.prefix.clone();
        if value < 0. {
            s.push('-');
        }
        for (i, ch) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i).is_multiple_of(3) {
                s.push_str(&self.separator);
            }
            s.push(ch);
        }
        if !rest.is_empty() {
            s.push('.');
            s.push_str(rest);
        }
        s.push_str(unit);
        s.push_str(&self.suffix);
        s
    }
    pub fn sample(&self, t: f32) -> f64 {
        let x = t.clamp(0., 1.) as f64;
        if x >= 1. {
            return self.to;
        }
        let amount = match self.easing.as_str() {
            "linear" => x,
            "expo" | "out_expo" => 1. - 2f64.powf(-10. * x),
            "spring" => 1. - (-7. * x).exp() * (12. * x).cos(),
            "ease-in" => x * x,
            "ease-in-out" => x * x * (3. - 2. * x),
            _ => 1. - (1. - x).powi(3),
        };
        self.from + (self.to - self.from) * amount
    }
    pub fn element(self) -> Element {
        let interactive = self.hover || self.replay;
        text(self.format(self.from))
            .tag("count_up")
            .text_size(28.)
            .bold()
            .text_wrap(false)
            .when(interactive, |e| e.on_event(|_, _| {}))
            .motion(move |e, c| {
                let timer = c.state.signal("count", (false, false, 0f32, false));
                let (mut began, mut ended, mut start, was_hovered) = timer.peek();
                if !self.enabled {
                    return;
                }
                if c.interaction.hovered && !was_hovered && (self.replay || self.hover) {
                    start = c.age;
                    began = false;
                    ended = false;
                }
                if self.hover && !c.interaction.hovered {
                    timer.set((false, false, c.age, false));
                    return;
                }
                let elapsed = c.age - start - self.delay;
                if elapsed < 0. {
                    c.repaint_after((-elapsed) as f64);
                } else {
                    if !began && let Some(f) = &self.on_start {
                        f();
                    }
                    began = true;
                    let t = if self.duration <= 0. {
                        1.
                    } else {
                        elapsed / self.duration
                    };
                    if t < 1. {
                        c.animate(60.);
                    } else if !ended {
                        if let Some(f) = &self.on_end {
                            f();
                        }
                        ended = true;
                    }
                    e.text.as_mut().unwrap().value = self.format(self.sample(t)).into();
                }
                timer.set((began, ended, start, c.interaction.hovered));
            })
    }
}
pub fn count_up(from: f64, to: f64) -> Element {
    CountUp {
        from,
        to,
        ..Default::default()
    }
    .element()
}
pub fn build(ui: &Ui, p: &Props) -> Result<Element> {
    let number = |key| p.get(key).and_then(|v| v.as_f64()).unwrap_or_default();
    let (mut from, mut to) = (
        number("from"),
        if p.has("value") {
            number("value")
        } else {
            number("to")
        },
    );
    if p.string("direction") == "down" {
        std::mem::swap(&mut from, &mut to);
    }
    let label = CountUp {
        from,
        to,
        duration: p.number("duration"),
        delay: p.number("delay"),
        enabled: p.boolean("start_when") && p.boolean("auto_play"),
        hover: p.string("trigger") == "hover",
        replay: p.boolean("replay_on_hover"),
        compact: p.string("format") == "compact",
        decimals: (p.number("decimals") >= 0.).then(|| p.number("decimals") as usize),
        easing: p.string("easing").into(),
        prefix: p.string("prefix").into(),
        suffix: p.string("suffix").into(),
        separator: p.string("separator").into(),
        ..Default::default()
    };
    Ok(label
        .element()
        .text_color(p.color("color", ui.theme, ui.theme.fg))
        .text_size(p.number("size"))
        .weight(if p.boolean("bold") { 700 } else { 400 }))
}
#[test]
fn formats_signed_groups_and_compact() {
    let options = CountUp {
        separator: ",".into(),
        prefix: "$".into(),
        decimals: Some(2),
        ..Default::default()
    };
    assert_eq!(options.format(-1234567.8), "$-1,234,567.80");
    assert_eq!(
        CountUp {
            compact: true,
            ..options
        }
        .format(2.1e6),
        "$2.10M"
    );
}
