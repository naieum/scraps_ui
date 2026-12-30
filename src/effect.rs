//! Postprocessing effects applied to isolated widgets or their backdrop.
use std::sync::Arc;
#[derive(Debug, Clone)]
pub struct Pass {
    pub wgsl: Arc<str>,
    pub vertex: String,
    pub fragment: String,
}
#[derive(Debug, Clone)]
pub struct Effect {
    pub id: String,
    pub passes: Vec<Pass>,
    pub params: [[f32; 4]; 8],
    pub scale: f32,
}
use crate::{Color, Theme, gpu::uniforms::Uniforms};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Manifest {
    schema: u32,
    id: String,
    resolution_scale: Option<f32>,
    passes: Vec<Stage>,
    #[serde(default)]
    uniforms: Uniforms,
}
#[derive(Deserialize)]
struct Stage {
    shader: String,
    vertex: Option<String>,
    fragment: Option<String>,
}
impl Effect {
    pub fn from_manifest(
        json: &str,
        theme: Theme,
        params: &Value,
        mut resolve: impl FnMut(&str) -> Result<Arc<str>>,
    ) -> Result<Self> {
        let m: Manifest = serde_json::from_str(json)?;
        ensure!(
            m.schema == 1 && !m.passes.is_empty() && m.passes.len() <= 32,
            "invalid post-processing effect"
        );
        let scale = m.resolution_scale.unwrap_or(1.);
        ensure!((0.125..=4.).contains(&scale), "invalid effect resolution");
        let mut passes = vec![];
        for p in m.passes {
            ensure!(
                p.shader.ends_with(".wgsl") && !p.shader.contains(['/', '\\']) && p.shader != "..",
                "invalid shader path"
            );
            let wgsl = resolve(&p.shader)?;
            let vertex = p.vertex.unwrap_or_else(|| "vs_main".into());
            let fragment = p.fragment.unwrap_or_else(|| "fs_main".into());
            ensure!(
                wgsl.contains(&format!("fn {vertex}")) && wgsl.contains(&format!("fn {fragment}")),
                "missing shader entry"
            );
            passes.push(Pass {
                wgsl,
                vertex,
                fragment,
            });
        }
        Ok(Self {
            id: m.id,
            passes,
            scale,
            params: m.uniforms.pack(theme, params)?,
        })
    }
    pub fn load(path: impl AsRef<std::path::Path>, theme: Theme, params: &Value) -> Result<Self> {
        let path = path.as_ref();
        let root = path.parent().context("missing shader directory")?;
        Self::from_manifest(&std::fs::read_to_string(path)?, theme, params, |name| {
            Ok(std::fs::read_to_string(root.join(name))?.into())
        })
    }
    pub fn preset(id: &str, t: Theme, params: &Value) -> Result<Self> {
        let json = match id {
            "crt" => include_str!("../shaders/effects/crt/effect.json"),
            "bloom" => include_str!("../shaders/effects/bloom/effect.json"),
            "dither" => include_str!("../shaders/effects/dither/effect.json"),
            _ => anyhow::bail!("unknown effect {id}"),
        };
        Self::from_manifest(json, t, params, |name| {
            Ok(match name {
                "crt.wgsl" => include_str!("../shaders/effects/crt/crt.wgsl"),
                "dither.wgsl" => include_str!("../shaders/effects/dither/dither.wgsl"),
                "bright.wgsl" => include_str!("../shaders/effects/bloom/bright.wgsl"),
                "blur.wgsl" => include_str!("../shaders/effects/bloom/blur.wgsl"),
                "composite.wgsl" => include_str!("../shaders/effects/bloom/composite.wgsl"),
                _ => anyhow::bail!("unknown built-in pass {name}"),
            }
            .into())
        })
    }
    pub fn named(id: &str) -> Result<Self> {
        Self::preset(id, Theme::default(), &Value::Null)
    }
    fn builtin(id: &str, stages: &[&str], values: &[[f32; 4]]) -> Self {
        let mut params = [[0.; 4]; 8];
        params[..values.len()].copy_from_slice(values);
        static BUILTIN: std::sync::LazyLock<Arc<str>> =
            std::sync::LazyLock::new(|| include_str!("../shaders/filters.wgsl").into());
        let src = BUILTIN.clone();
        let passes = stages
            .iter()
            .map(|name| Pass {
                wgsl: src.clone(),
                vertex: "vs_main".into(),
                fragment: name.to_string(),
            })
            .collect();
        Self {
            id: id.into(),
            passes,
            params,
            scale: 1.,
        }
    }
    pub fn blur(radius: f32) -> Self {
        Self::builtin("blur", &["fs_x", "fs_y"], &[[radius.max(0.), 1., 1., 0.]])
    }
    pub fn color(
        brightness: f32,
        contrast: f32,
        saturation: f32,
        hue_degrees: f32,
        tint: Color,
    ) -> Self {
        Self::builtin(
            "color",
            &["fs_color"],
            &[
                [brightness, contrast, saturation, hue_degrees.to_radians()],
                tint.0,
                [0., 0., 1., 0.],
            ],
        )
    }
    pub fn glass(refraction: f32, magnify: f32, dispersion: f32, tint: Color) -> Self {
        Self::builtin(
            "liquid_glass",
            &["fs_glass"],
            &[
                [refraction, magnify, dispersion, 1.6],
                tint.0,
                [1., -std::f32::consts::FRAC_PI_2, 1., 1.],
                [0., 1., 1., 1.],
                [1., 0., 0., 0.],
            ],
        )
    }
    pub fn glass_style(p: &crate::Props, t: Theme, prefix: &str) -> Self {
        let key = |k: &str| format!("{prefix}{k}");
        let num = |k: &str, d: f32| {
            p.get(&key(k))
                .and_then(|v| v.as_f64())
                .map_or(d, |v| v as f32)
        };
        let tint = p
            .color(&key("tint_color"), t, t.surface)
            .opacity(num("tint", 0.6));
        let mut e = Self::glass(
            num("refraction", 1.),
            num("magnify", 0.),
            num("dispersion", 0.12),
            tint,
        );
        e.params[0][3] = num("bend_curve", 1.6);
        e.params[2] = [
            num("rim", 1.),
            num("light_angle", 270.).to_radians(),
            num("saturation", 1.),
            num("opacity", 1.).clamp(0., 1.),
        ];
        e.params[3] = [
            num("bevel", 0.),
            num("fresnel", 1.),
            num("light", 1.),
            num("mirror", 1.),
        ];
        e.params[4][0] = num("shadow", 1.);
        e.params[5][0] = f32::from(
            p.get(&key("cursor_light"))
                .is_none_or(|v| v.as_bool() == Some(true)),
        );
        e
    }
    pub fn glass_pointer(&mut self, rect: crate::Rect, pointer: crate::Vec2, inside: bool) {
        if self.id == "liquid_glass" && self.params[5][0] > 0. {
            let uv = (pointer - rect.origin()) / rect.extent().max(crate::Vec2::ONE);
            self.params[4][1] = uv.x;
            self.params[4][2] = uv.y;
            self.params[4][3] = f32::from(inside && uv.is_finite());
        }
    }
    pub fn grain(intensity: f32, scale: f32, speed: f32, dither: f32) -> Self {
        Self::builtin("grain", &["fs_grain"], &[[intensity, scale, speed, dither]])
    }
    pub fn beam(from: Color, to: Color, radius: f32) -> Self {
        Self::builtin(
            "border_beam",
            &["fs_beam"],
            &[[1.5, 0.35, 0., 0.35], from.0, to.0, [radius, 8., 0.5, 0.8]],
        )
    }
}
