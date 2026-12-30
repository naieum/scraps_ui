//! Depth-tested 3D scenes rendered into UI textures.
use crate::{
    Color,
    gpu::{GpuSurface, SurfaceFrame},
    rgb,
};
use anyhow::{Context, Result, ensure};
use glam::{EulerRot, Mat4, Quat, Vec3, Vec4, vec4};
use serde::{Deserialize, Deserializer};
use std::{
    cell::{Cell, RefCell},
    sync::Arc,
};
mod mesh;
mod renderer;
pub use mesh::{Mesh, Vertex};
pub use renderer::SceneRenderer;
pub const PRESETS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/scenes.rs"));

fn color<'de, D: Deserializer<'de>>(d: D) -> Result<Color, D::Error> {
    use serde::de::Error;
    String::deserialize(d)?.parse().map_err(D::Error::custom)
}
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Camera {
    pub projection: String,
    pub fov: f32,
    pub ortho_height: f32,
    pub position: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub near: f32,
    pub far: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            projection: "perspective".into(),
            fov: 45.,
            ortho_height: 4.,
            position: Vec3::new(0., 1., 4.),
            target: Vec3::ZERO,
            up: Vec3::Y,
            near: 0.1,
            far: 100.,
        }
    }
}
impl Camera {
    pub fn view_projection(&self, aspect: f32) -> Result<Mat4> {
        ensure!(
            aspect.is_finite() && aspect > 0. && self.near > 0. && self.far > self.near,
            "invalid camera frustum"
        );
        ensure!(
            (self.position - self.target)
                .cross(self.up)
                .length_squared()
                > 1e-10,
            "degenerate camera"
        );
        let back = (self.position - self.target).normalize();
        let right = self.up.cross(back).normalize();
        let up = back.cross(right);
        let axis = |a: Vec3| a.extend(-a.dot(self.position));
        let view = Mat4::from_rows(axis(right), axis(up), axis(back), Vec4::W);
        // Right-handed coordinates, WebGPU depth from zero at the near plane to one at the far plane.
        let z = 1. / (self.near - self.far);
        let projection = match self.projection.as_str() {
            "perspective" => {
                ensure!(self.fov > 0. && self.fov < 180., "invalid field of view");
                let f = 1. / (self.fov.to_radians() * 0.5).tan();
                Mat4::from_rows(
                    Vec4::X * (f / aspect),
                    Vec4::Y * f,
                    vec4(0., 0., self.far * z, self.near * self.far * z),
                    -Vec4::Z,
                )
            }
            "orthographic" | "ortho" => {
                let y = self.ortho_height * 0.5;
                let x = y * aspect;
                ensure!(y > 0., "invalid orthographic height");
                Mat4::from_rows(
                    Vec4::X / x,
                    Vec4::Y / y,
                    vec4(0., 0., z, self.near * z),
                    Vec4::W,
                )
            }
            _ => anyhow::bail!("unknown projection {}", self.projection),
        };
        ensure!((projection * view).is_finite(), "non-finite camera");
        Ok(projection * view)
    }
}
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Light {
    #[serde(rename = "type")]
    pub kind: String,
    pub direction: Vec3,
    pub position: Vec3,
    #[serde(deserialize_with = "color")]
    pub color: Color,
    pub intensity: f32,
    pub range: f32,
}
impl Default for Light {
    fn default() -> Self {
        Self {
            kind: "directional".into(),
            direction: Vec3::new(0.25, -1., -0.5),
            position: Vec3::splat(2.),
            color: Color::WHITE,
            intensity: 1.,
            range: 8.,
        }
    }
}
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Material {
    pub kind: String,
    #[serde(deserialize_with = "color")]
    pub color: Color,
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: f32,
    pub fragment_wgsl: String,
}
impl Default for Material {
    fn default() -> Self {
        Self {
            kind: "lit".into(),
            color: rgb(0xd2dae5),
            metallic: 0.,
            roughness: 0.6,
            emissive: 0.,
            fragment_wgsl: String::new(),
        }
    }
}
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(default)]
pub struct Transform {
    pub position: Vec3,
    pub rotation: Vec3,
    pub scale: Vec3,
}
impl Default for Transform {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: Vec3::ZERO,
            scale: Vec3::ONE,
        }
    }
}
impl Transform {
    pub fn matrix(&self) -> Mat4 {
        let r = self.rotation * std::f32::consts::PI / 180.;
        Mat4::from_scale_rotation_translation(
            self.scale,
            Quat::from_euler(EulerRot::YXZ, r.y, r.x, r.z),
            self.position,
        )
    }
}
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SceneObject {
    pub name: String,
    pub mesh: String,
    #[serde(skip)]
    pub geometry: Option<Arc<Mesh>>,
    pub position: Vec3,
    pub rotation: Vec3,
    pub spin: Vec3,
    pub scale: Vec3,
    pub params: [f32; 4],
    pub material: Material,
    pub instances: Vec<Transform>,
}
impl Default for SceneObject {
    fn default() -> Self {
        Self {
            name: String::new(),
            mesh: "cube".into(),
            geometry: None,
            position: Vec3::ZERO,
            rotation: Vec3::ZERO,
            spin: Vec3::ZERO,
            scale: Vec3::ONE,
            params: [0.; 4],
            material: Material::default(),
            instances: vec![],
        }
    }
}
impl SceneObject {
    pub fn model_matrix(&self, time: f32) -> Mat4 {
        Transform {
            position: self.position,
            rotation: self.rotation + self.spin * time,
            scale: self.scale,
        }
        .matrix()
    }
}
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Scene3D {
    pub id: String,
    pub schema: u32,
    pub resolution_scale: f32,
    pub paint_hz: f32,
    #[serde(deserialize_with = "color")]
    pub background: Color,
    pub camera: Camera,
    pub ambient: Light,
    pub lights: Vec<Light>,
    pub objects: Vec<SceneObject>,
}
impl Default for Scene3D {
    fn default() -> Self {
        Self {
            id: "scene".into(),
            schema: 1,
            resolution_scale: 1.,
            paint_hz: 60.,
            background: Color::TRANSPARENT,
            camera: Camera::default(),
            ambient: Light {
                intensity: 0.2,
                ..Light::default()
            },
            lights: vec![],
            objects: vec![],
        }
    }
}
impl Scene3D {
    pub fn named(id: &str) -> Result<Self> {
        Self::parse(
            PRESETS
                .iter()
                .find(|v| v.0 == id)
                .context("unknown 3D scene")?
                .1,
        )
    }
    pub fn parse(source: &str) -> Result<Self> {
        let scene: Self = serde_json::from_str(source)?;
        scene.validate()?;
        Ok(scene)
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.schema == 1
                && !self.id.is_empty()
                && (0.125..=4.).contains(&self.resolution_scale)
                && self.paint_hz >= 0.,
            "invalid scene metadata"
        );
        self.camera.view_projection(1.)?;
        ensure!(self.lights.len() <= 8, "at most eight lights");
        for light in &self.lights {
            ensure!(
                matches!(light.kind.as_str(), "point" | "directional") && light.intensity >= 0.,
                "invalid light"
            );
            if light.kind == "directional" {
                ensure!(
                    light.direction.length_squared() > 0.,
                    "empty light direction"
                );
            }
        }
        ensure!(
            self.objects
                .iter()
                .map(|o| o.instances.len().max(1))
                .sum::<usize>()
                <= 100000,
            "too many scene instances"
        );
        for o in &self.objects {
            if let Some(geometry) = &o.geometry {
                geometry.validate()?;
            } else {
                ensure!(
                    matches!(
                        o.mesh.as_str(),
                        "cube" | "plane" | "grid" | "quad" | "sphere"
                    ),
                    "unknown mesh {}",
                    o.mesh
                );
            }
            ensure!(
                matches!(o.material.kind.as_str(), "lit" | "unlit" | "custom"),
                "unknown material"
            );
            ensure!(
                o.material.kind != "custom" || o.material.fragment_wgsl.contains("fn fs_main"),
                "custom shader missing fs_main"
            );
            ensure!(
                o.scale.is_finite() && o.scale.abs().min_element() > 1e-8,
                "singular object scale"
            );
        }
        Ok(())
    }
}
pub struct SceneSurface {
    pub scene: RefCell<Scene3D>,
    pub time: Cell<f64>,
    pub renderer: RefCell<SceneRenderer>,
    version: Cell<u64>,
}
impl SceneSurface {
    pub fn new(scene: Scene3D) -> Self {
        Self {
            scene: RefCell::new(scene),
            time: Cell::new(0.),
            renderer: RefCell::new(SceneRenderer::default()),
            version: Cell::new(0),
        }
    }
    pub fn invalidate(&self) {
        self.version.set(self.version.get().wrapping_add(1));
    }
    pub fn set_time(&self, t: f64) {
        if self.time.replace(t) != t {
            self.invalidate();
        }
    }
}
impl GpuSurface for SceneSurface {
    fn render(&self, frame: &mut SurfaceFrame<'_>) -> Result<()> {
        self.renderer
            .borrow_mut()
            .draw(frame, &self.scene.borrow(), self.time.get() as f32)
    }
    fn resolution_scale(&self) -> f32 {
        self.scene.borrow().resolution_scale
    }
    fn revision(&self) -> Option<u64> {
        Some(self.version.get())
    }
}
#[test]
fn scenes_and_projection() {
    for (_, json) in PRESETS {
        Scene3D::parse(json).unwrap();
    }
    let camera = Camera::default();
    let projected = camera
        .view_projection(1.5)
        .unwrap()
        .project_point3(camera.target);
    assert!(projected.truncate().length() < 1e-5 && projected.z > 0. && projected.z < 1.);
    assert!(Scene3D::parse(r#"{"schema":2}"#).is_err());
}
