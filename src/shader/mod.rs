//! Data-driven shader surfaces. The same uniform block is used for each simulation and display pass.
use crate::{
    gpu::{GpuSurface, SurfaceFrame, uniforms::Uniforms},
    prelude::*,
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    sync::Arc,
};
mod plan;
use plan::Plan;
pub const PRESETS: &[(&str, &str, &str)] = include!(concat!(env!("OUT_DIR"), "/surfaces.rs"));
pub const HEADER: &str = include_str!("../../shaders/surface_header.wgsl");
pub type UniformBlock = [[f32; 4]; 28];
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub vertex: String,
    pub fragment: String,
}
impl Default for Entry {
    fn default() -> Self {
        Self {
            vertex: "vs_main".into(),
            fragment: "fs_main".into(),
        }
    }
}
#[derive(Clone, Debug, Deserialize)]
pub struct Stage {
    pub id: String,
    pub target: String,
    pub entry: Entry,
    #[serde(default)]
    pub blend: String,
    pub clear: Option<bool>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct StateTexture {
    pub name: String,
    #[serde(default)]
    pub format: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub width_scale: Option<f32>,
    pub height_scale: Option<f32>,
    #[serde(default)]
    pub init: String,
    #[serde(default)]
    pub filter: String,
    #[serde(default)]
    pub wrap: String,
}
impl StateTexture {
    fn format(&self) -> wgpu::TextureFormat {
        if self.format == "rgba8" {
            crate::gpu::FORMAT
        } else {
            wgpu::TextureFormat::Rgba16Float
        }
    }
    fn size(&self, base: [u32; 2]) -> [u32; 2] {
        [
            self.width.unwrap_or_else(|| {
                (base[0] as f32 * self.width_scale.unwrap_or(1.))
                    .round()
                    .max(1.) as u32
            }),
            self.height.unwrap_or_else(|| {
                (base[1] as f32 * self.height_scale.unwrap_or(1.))
                    .round()
                    .max(1.) as u32
            }),
        ]
    }
}
#[derive(Default, Clone, Debug, Deserialize)]
pub struct State {
    pub textures: Vec<StateTexture>,
}
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default)]
pub struct Clock {
    pub speed: f32,
    pub offset: f32,
    pub intro_ms: f32,
}
impl Default for Clock {
    fn default() -> Self {
        Self {
            speed: 1.,
            offset: 0.,
            intro_ms: 0.,
        }
    }
}
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Pointer {
    pub interactive: bool,
    pub mode: String,
    pub stiffness: f32,
    pub damping: f32,
    pub substeps: u32,
    pub ease: f32,
    pub enter_ease: f32,
    pub leave_ease: f32,
}
impl Default for Pointer {
    fn default() -> Self {
        Self {
            interactive: false,
            mode: "ease".into(),
            stiffness: 80.,
            damping: 12.,
            substeps: 4,
            ease: 0.16,
            enter_ease: 0.16,
            leave_ease: 0.16,
        }
    }
}
#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub schema: u32,
    #[serde(default)]
    pub alpha_mode: String,
    #[serde(default = "one")]
    pub resolution_scale: f32,
    #[serde(default = "fps")]
    pub paint_hz: f32,
    #[serde(default)]
    pub pointer: Pointer,
    #[serde(default)]
    pub time: Clock,
    #[serde(default)]
    pub entry: Entry,
    #[serde(default)]
    pub uniforms: Uniforms,
    #[serde(default)]
    pub state: State,
    #[serde(default)]
    pub passes: Vec<Stage>,
}
fn one() -> f32 {
    1.
}
fn fps() -> f32 {
    60.
}
fn identifier(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

#[derive(Clone, Debug)]
pub struct Preset {
    pub manifest: Manifest,
    pub wgsl: Arc<str>,
}
impl Preset {
    pub fn named(name: &str) -> Result<Self> {
        let (_, json, body) = PRESETS
            .iter()
            .find(|e| e.0 == name)
            .with_context(|| format!("unknown surface {name}"))?;
        Self::parse(json, format!("{HEADER}\n{body}"))
    }
    pub fn parse(json: &str, source: impl Into<Arc<str>>) -> Result<Self> {
        let m: Manifest = serde_json::from_str(json)?;
        let wgsl = source.into();
        ensure!(
            m.schema == 1 && identifier(&m.id),
            "invalid surface id or schema"
        );
        ensure!(
            (0.125..=4.).contains(&m.resolution_scale) && m.paint_hz >= 0.,
            "invalid surface size or frequency"
        );
        ensure!(
            matches!(
                m.alpha_mode.as_str(),
                "" | "opaque" | "straight" | "premultiplied"
            ),
            "invalid alpha mode"
        );
        ensure!(
            (0.0..=16.).contains(&m.time.speed) && (0.0..=600000.).contains(&m.time.intro_ms),
            "invalid clock"
        );
        ensure!(
            matches!(m.pointer.mode.as_str(), "" | "spring" | "ease")
                && m.pointer.stiffness >= 0.
                && m.pointer.damping >= 0.,
            "invalid pointer dynamics"
        );
        let entry = |e: &Entry| {
            wgsl.contains(&format!("fn {}(", e.vertex))
                && wgsl.contains(&format!("fn {}(", e.fragment))
        };
        ensure!(entry(&m.entry), "missing surface entry");
        m.uniforms.pack::<16>(Theme::default(), &Value::Null)?;
        ensure!(
            m.state.textures.len() <= 4 && m.passes.len() <= 8,
            "too many shader resources"
        );
        let mut names = HashSet::new();
        for t in &m.state.textures {
            ensure!(
                identifier(&t.name) && names.insert(&t.name),
                "invalid or duplicate state texture"
            );
            ensure!(
                matches!(t.format.as_str(), "" | "rgba8" | "rgba16float")
                    && matches!(t.init.as_str(), "" | "zero" | "one"),
                "invalid texture format or initialization"
            );
            ensure!(
                matches!(t.filter.as_str(), "" | "nearest" | "linear")
                    && matches!(t.wrap.as_str(), "" | "clamp" | "repeat" | "mirror"),
                "invalid sampling mode"
            );
            if t.width.is_some() || t.height.is_some() {
                ensure!(
                    t.width_scale.is_none()
                        && t.height_scale.is_none()
                        && (1..=2048).contains(&t.width.unwrap_or(0))
                        && (1..=2048).contains(&t.height.unwrap_or(0)),
                    "invalid fixed state size"
                );
            } else {
                ensure!(
                    [t.width_scale, t.height_scale]
                        .into_iter()
                        .flatten()
                        .all(|s| s > 0. && s <= 4.),
                    "invalid state texture scale"
                );
            }
        }
        let mut stages = HashSet::new();
        for stage in &m.passes {
            ensure!(
                identifier(&stage.id) && stages.insert(&stage.id) && names.contains(&stage.target),
                "invalid pass id or target"
            );
            ensure!(
                entry(&stage.entry)
                    && matches!(
                        stage.blend.as_str(),
                        "" | "none" | "alpha" | "premultiplied" | "additive"
                    ),
                "invalid shader pass"
            );
        }
        Ok(Self { manifest: m, wgsl })
    }
}
struct Dynamics {
    position: Vec2,
    velocity: Vec2,
    target: Vec2,
    inside: bool,
    presence: f32,
    last: f64,
    wall: f64,
    scaled: f64,
    paused: bool,
    click: Option<(Vec2, f64)>,
    clicks: u32,
    event: [f32; 4],
    drag: [f32; 4],
}
impl Default for Dynamics {
    fn default() -> Self {
        Self {
            position: Vec2::splat(0.5),
            target: Vec2::splat(0.5),
            velocity: Vec2::ZERO,
            inside: false,
            presence: 0.,
            last: -1.,
            wall: -1.,
            scaled: 0.,
            paused: false,
            click: None,
            clicks: 0,
            event: [0.; 4],
            drag: [0.; 4],
        }
    }
}
pub struct ShaderSurface {
    pub preset: Preset,
    pub speed: Cell<f32>,
    pub time_offset: Cell<f32>,
    pub time_override: Cell<Option<f32>>,
    pub paused: Cell<bool>,
    pub pointer_follow: Cell<bool>,
    input: RefCell<Option<Image>>,
    data: RefCell<UniformBlock>,
    dynamics: RefCell<Dynamics>,
    plan: RefCell<Option<Plan>>,
    revision: Cell<u64>,
}
impl ShaderSurface {
    pub fn new(preset: Preset) -> Result<Self> {
        let s = Self {
            preset,
            speed: Cell::new(1.),
            time_offset: Cell::new(0.),
            time_override: Cell::new(None),
            paused: Cell::new(false),
            pointer_follow: Cell::new(false),
            input: RefCell::default(),
            data: RefCell::new([[0.; 4]; 28]),
            dynamics: RefCell::default(),
            plan: RefCell::default(),
            revision: Cell::new(1),
        };
        s.set_params(Theme::default(), &Value::Null)?;
        Ok(s)
    }
    pub fn named(id: &str) -> Result<Self> {
        Self::new(Preset::named(id)?)
    }
    pub fn set_params(&self, t: Theme, v: &Value) -> Result<()> {
        let params = self.preset.manifest.uniforms.pack::<16>(t, v)?;
        self.data.borrow_mut()[6..22].copy_from_slice(&params);
        self.invalidate();
        Ok(())
    }
    pub fn set_texture(&self, image: Option<Image>) {
        self.input.replace(image);
        self.reset_state();
    }
    pub fn invalidate(&self) {
        self.revision.set(self.revision.get().wrapping_add(1));
    }
    pub fn reset_state(&self) {
        self.plan.take();
        self.dynamics.replace(Dynamics::default());
        self.invalidate();
    }
    pub fn uniforms(&self) -> UniformBlock {
        *self.data.borrow()
    }
    pub fn event(&self, event: &Event, position: Vec2) {
        if !self.preset.manifest.pointer.interactive && !self.pointer_follow.get() {
            return;
        }
        let mut d = self.dynamics.borrow_mut();
        let p = position.clamp(Vec2::ZERO, Vec2::ONE);
        let kind = match event {
            Event::Click => {
                d.clicks = d.clicks.wrapping_add(1);
                d.click = Some((p, d.last.max(0.)));
                1.
            }
            Event::Down(Button::Primary) => {
                d.drag = [p.x, p.y, 1., 0.];
                2.
            }
            Event::Up(Button::Primary) => {
                d.drag[2] = 0.;
                3.
            }
            Event::Enter | Event::Move => {
                d.inside = true;
                4.
            }
            Event::Drag { .. } => {
                d.drag = [p.x, p.y, 1., d.drag[3] + d.target.distance(p)];
                5.
            }
            Event::Leave | Event::Cancel => {
                d.inside = false;
                d.drag[2] = 0.;
                6.
            }
            _ => return,
        };
        d.target = p;
        d.event = [p.x, p.y, if kind == 1. { 1. } else { 0. }, kind];
        self.invalidate();
    }
    pub fn advance(&self, age: f64, theme: Theme) {
        let mut d = self.dynamics.borrow_mut();
        let cfg = &self.preset.manifest;
        let hz = cfg.paint_hz as f64;
        let paused = self.paused.get() || hz == 0.;
        let wall = if hz > 0. {
            (age.max(0.) * hz).floor() / hz
        } else {
            0.
        };
        let speed = self.speed.get() * cfg.time.speed;
        // Sample absolute time on first use and seeks. Otherwise integrate only
        // active intervals, including when a paused view stops drawing entirely.
        let reset = d.wall < 0. || wall < d.wall;
        let delta = if paused || d.paused || reset {
            0.
        } else {
            wall - d.wall
        };
        let clock = if reset {
            if paused { 0. } else { wall }
        } else {
            d.last + delta
        };
        d.scaled = if reset {
            clock * speed as f64
        } else {
            d.scaled + delta * speed as f64
        };
        d.wall = wall;
        d.paused = paused;
        let time = self
            .time_override
            .get()
            .unwrap_or(d.scaled as f32 + self.time_offset.get() + cfg.time.offset);
        let dt = delta.min(0.1) as f32;
        let mut u = self.data.borrow_mut();
        let colors = [theme.bg.0, theme.surface.0, theme.fg.0, theme.primary.0];
        if d.last == clock
            && d.event[3] == 0.
            && u[24][3] == 0.
            && u[2..6] == colors
            && u[1][0] == time
            && u[27][3] == speed
        {
            return;
        }
        let conf = &cfg.pointer;
        let ease = |v: f32| 1. - (1. - v.clamp(0., 1.)).powf(dt * 60.);
        let presence = if d.inside { 1. } else { 0. };
        d.presence += (presence - d.presence)
            * ease(if d.inside {
                conf.enter_ease
            } else {
                conf.leave_ease
            });
        let target = if d.inside { d.target } else { Vec2::splat(0.5) };
        if conf.mode == "spring" {
            let n = conf.substeps.clamp(1, 32);
            let step = dt / n as f32;
            for _ in 0..n {
                let force = (target - d.position) * conf.stiffness - d.velocity * conf.damping;
                d.velocity += force * step;
                let v = d.velocity;
                d.position += v * step;
            }
        } else {
            let delta = (target - d.position) * ease(conf.ease);
            d.velocity = delta / dt.max(0.001);
            d.position += delta;
        }
        u[1][0] = time;
        u[2..6].copy_from_slice(&colors);
        u[22] = [
            d.position.x,
            d.position.y,
            d.presence,
            if d.inside { 1. } else { 0. },
        ];
        u[23] = [d.velocity.x, d.velocity.y, d.velocity.length(), 0.];
        u[24] = d.event;
        u[25] = d.click.map_or([0., 0., -1., 0.], |(p, t)| {
            [p.x, p.y, (clock - t).max(0.) as f32, d.clicks as f32]
        });
        u[26] = d.drag;
        let intro = if cfg.time.intro_ms <= 0. {
            1.
        } else {
            (clock as f32 * 1000. / cfg.time.intro_ms).clamp(0., 1.)
        };
        u[27] = [clock as f32, dt, intro, speed];
        d.last = clock;
        d.event = [0.; 4];
        self.invalidate();
    }
}
impl GpuSurface for ShaderSurface {
    fn revision(&self) -> Option<u64> {
        Some(self.revision.get())
    }
    fn resolution_scale(&self) -> f32 {
        self.preset.manifest.resolution_scale
    }
    fn premultiplied(&self) -> bool {
        self.preset.manifest.alpha_mode != "straight"
    }
    fn render(&self, frame: &mut SurfaceFrame<'_>) -> Result<()> {
        let size = frame.target.size();
        let scale = frame.scale / self.resolution_scale();
        let mut plan = self.plan.borrow_mut();
        if plan
            .as_ref()
            .is_none_or(|p| p.size != size || p.device != frame.gpu.device)
        {
            *plan = Some(Plan::new(
                frame,
                &self.preset,
                self.input.borrow().as_ref(),
            )?);
        }
        let mut u = self.data.borrow_mut();
        let s = vec2(size[0] as f32, size[1] as f32);
        let logical = s / frame.scale;
        u[0] = [s.x, s.y, logical.x, logical.y];
        u[1][1] = scale;
        let d = self.dynamics.borrow();
        let p = if d.inside {
            d.target * logical
        } else {
            Vec2::splat(-10000.)
        };
        u[1][2] = p.x;
        u[1][3] = p.y;
        plan.as_mut().unwrap().render(frame, &u);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::{Gpu, Target};
    #[test]
    fn presets_and_events() -> Result<()> {
        assert_eq!(PRESETS.len(), 5);
        for (name, _, _) in PRESETS {
            let s = ShaderSurface::named(name)?;
            s.advance(0., Theme::dark());
            s.event(&Event::Click, vec2(0.17, 0.91));
            s.advance(1., Theme::light());
            let data = s.uniforms();
            assert_eq!(data[24], [0.17, 0.91, 1., 1.]);
            assert_eq!(data[25][3], 1.);
            s.advance(1.5, Theme::light());
            assert_eq!(s.uniforms()[24][2], 0.);
            assert!(
                s.set_params(Theme::dark(), &serde_json::json!({"invalid":"token"}))
                    .is_err()
            );
        }
        assert!(Preset::parse(r#"{"schema":1,"id":"../escape"}"#, "").is_err());
        Ok(())
    }
    #[test]
    fn pausing_and_changing_speed_preserve_phase() -> Result<()> {
        let s = ShaderSurface::named("orb")?;
        let sample = |t| {
            s.advance(t, Theme::dark());
            s.uniforms()[1][0]
        };
        assert_eq!(sample(2.), 2.);
        s.paused.set(true);
        assert_eq!(sample(2.1), 2.);
        s.paused.set(false);
        assert_eq!(sample(82.), 2.);
        s.speed.set(0.5);
        assert_eq!(sample(84.), 3.);
        s.time_override.set(Some(12.));
        assert_eq!(sample(84.), 12.);
        s.time_override.set(None);
        assert_eq!(sample(84.), 3.);
        assert_eq!(sample(0.), 0.);
        Ok(())
    }
    fn draw(gpu: &Gpu, target: &Target, s: &ShaderSurface, t: f64) -> Result<Vec<u8>> {
        s.advance(t, Theme::dark());
        let mut encoder = gpu.encoder();
        s.render(&mut SurfaceFrame {
            gpu,
            encoder: &mut encoder,
            target,
            time: t,
            scale: 1.,
        })?;
        gpu.queue.submit([encoder.finish()]);
        target.bytes(gpu)
    }
    #[test]
    #[ignore = "requires a WebGPU adapter"]
    fn draws_every_surface() -> Result<()> {
        let gpu = Gpu::headless()?;
        let target = gpu.target(320, 180)?;
        for (name, _, _) in PRESETS {
            let s = ShaderSurface::named(name)?;
            let first = draw(&gpu, &target, &s, 0.)?;
            s.event(&Event::Click, vec2(0.2, 0.4));
            let second = draw(&gpu, &target, &s, 1.4)?;
            assert!(!(first == second), "{name} is static");
            assert!(second.as_chunks::<4>().0.iter().all(|c| c[3] == 255));
            if let Ok(dir) = std::env::var("SCRAPS_UI_CAPTURE") {
                target.save(&gpu, format!("{dir}/{name}.png"))?;
            }
            s.reset_state();
            assert!(first == draw(&gpu, &target, &s, 0.)?);
        }
        Ok(())
    }
    #[test]
    #[ignore = "requires a WebGPU adapter"]
    fn ping_pong_reads_latest_and_resets_on_resize() -> Result<()> {
        let gpu = Gpu::headless()?;
        let target = gpu.target(8, 4)?;
        let s = ShaderSurface::new(Preset::parse(
            r#"{"schema":1,"id":"increment","state":{"textures":[{"name":"counter","format":"rgba8"}]},"passes":[{"id":"add","target":"counter","entry":{"fragment":"increment"}},{"id":"again","target":"counter","entry":{"fragment":"increment"}}]}"#,
            [
                HEADER,
                r#"
            @group(0) @binding(3) var state: texture_2d<f32>;
            @fragment fn increment(v:Varyings)->@location(0) vec4f {
                return textureLoad(state,vec2i(v.position.xy),0)+vec4f(0.05);
            }
            @fragment fn fs_main(v:Varyings)->@location(0) vec4f{
                return textureLoad(state,vec2i(v.position.xy),0);
            }
            "#,
            ]
            .concat(),
        )?)?;
        assert_eq!(draw(&gpu, &target, &s, 0.)?[0], 26);
        assert_eq!(draw(&gpu, &target, &s, 1.)?[0], 52);
        let bigger = gpu.target(9, 4)?;
        assert_eq!(draw(&gpu, &bigger, &s, 2.)?[0], 26);
        Ok(())
    }
}
