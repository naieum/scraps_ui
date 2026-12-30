use anyhow::{Result, ensure};
use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3, vec2, vec3};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}
impl Vertex {
    pub fn new(p: Vec3, n: Vec3, uv: Vec2) -> Self {
        Self {
            position: p.to_array(),
            normal: n.to_array(),
            uv: uv.to_array(),
        }
    }
}
#[derive(Debug, Default, Clone)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}
impl Mesh {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.vertices.is_empty()
                && !self.indices.is_empty()
                && self.indices.len().is_multiple_of(3),
            "mesh must contain triangles"
        );
        ensure!(
            self.indices
                .iter()
                .all(|&i| (i as usize) < self.vertices.len()),
            "index outside vertex array"
        );
        ensure!(
            self.vertices.iter().all(|v| v
                .position
                .iter()
                .chain(v.normal.iter())
                .chain(v.uv.iter())
                .all(|x| x.is_finite())),
            "non-finite vertex"
        );
        Ok(())
    }
    fn face(&mut self, center: Vec3, u: Vec3, v: Vec3) {
        let offset = self.vertices.len() as u32;
        let normal = u.cross(v).normalize_or_zero();
        for uv in [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y] {
            let p = center + u * (uv.x - 0.5) + v * (uv.y - 0.5);
            self.vertices.push(Vertex::new(p, normal, uv));
        }
        self.indices.extend([0, 1, 2, 0, 2, 3].map(|i| offset + i));
    }
    pub fn quad(width: f32, height: f32) -> Self {
        let mut m = Self::default();
        m.face(Vec3::ZERO, Vec3::X * width, Vec3::Y * height);
        m
    }
    pub fn cube(size: f32) -> Self {
        let mut m = Self::default();
        for (u, v) in [(Vec3::X, Vec3::Y), (Vec3::Z, Vec3::X), (Vec3::Y, Vec3::Z)] {
            for sign in [1., -1.] {
                m.face(
                    u.cross(v) * (size * 0.5 * sign),
                    u * (size * sign),
                    v * size,
                );
            }
        }
        m
    }
    pub fn plane(size: f32, segments: u32) -> Self {
        let mut m = Self::default();
        let n = segments.clamp(1, 512);
        for z in 0..=n {
            for x in 0..=n {
                let uv = vec2(x as f32, z as f32) / n as f32;
                m.vertices.push(Vertex::new(
                    vec3(uv.x - 0.5, 0., uv.y - 0.5) * size,
                    Vec3::Y,
                    uv,
                ));
                if z < n && x < n {
                    let a = z * (n + 1) + x;
                    let b = a + n + 1;
                    m.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
                }
            }
        }
        m
    }
    pub fn sphere(radius: f32, segments: u32, rings: u32) -> Self {
        let (n, k) = (segments.clamp(3, 512), rings.clamp(2, 512));
        let mut m = Self::default();
        for j in 0..=k {
            for i in 0..=n {
                let uv = vec2(i as f32 / n as f32, j as f32 / k as f32);
                let (s, c) = (uv.x * std::f32::consts::TAU).sin_cos();
                let (d, h) = (uv.y * std::f32::consts::PI).sin_cos();
                let normal = vec3(c * d, h, s * d);
                m.vertices.push(Vertex::new(normal * radius, normal, uv));
                if j < k && i < n {
                    let a = j * (n + 1) + i;
                    let b = a + n + 1;
                    if j > 0 {
                        m.indices.extend([a, a + 1, b]);
                    }
                    if j + 1 < k {
                        m.indices.extend([a + 1, b + 1, b]);
                    }
                }
            }
        }
        m
    }
    pub fn grid(size: f32, cells: u32, thickness: f32) -> Self {
        let n = cells.clamp(1, 2048);
        let mut m = Self::default();
        for i in 0..=n {
            let offset = size * (i as f32 / n as f32 - 0.5);
            m.face(Vec3::X * offset, Vec3::Z * size, Vec3::X * thickness);
            m.face(Vec3::Z * offset, Vec3::Z * thickness, Vec3::X * size);
        }
        m
    }
    /// Read Wavefront vertices and faces, including negative indices. Material files are ignored.
    pub fn obj(data: &str) -> Result<Self> {
        let (models, _) = tobj::load_obj_buf(
            &mut std::io::Cursor::new(data.as_bytes()),
            &tobj::GPU_LOAD_OPTIONS,
            |_| Ok(Default::default()),
        )?;
        let mut mesh = Self::default();
        for model in models {
            let m = model.mesh;
            let offset = mesh.vertices.len() as u32;
            let mut normals = vec![Vec3::ZERO; m.positions.len() / 3];
            if m.normals.is_empty() {
                let pos = |i: u32| Vec3::from_slice(&m.positions[i as usize * 3..]);
                for tri in m.indices.as_chunks::<3>().0 {
                    let n = (pos(tri[1]) - pos(tri[0])).cross(pos(tri[2]) - pos(tri[0]));
                    for &i in tri {
                        normals[i as usize] += n;
                    }
                }
            }
            for (i, p) in m.positions.as_chunks::<3>().0.iter().enumerate() {
                let normal = if m.normals.len() >= 3 * i + 3 {
                    Vec3::from_slice(&m.normals[3 * i..])
                } else {
                    normals[i]
                };
                let uv = if m.texcoords.len() >= 2 * i + 2 {
                    Vec2::from_slice(&m.texcoords[2 * i..])
                } else {
                    Vec2::ZERO
                };
                mesh.vertices.push(Vertex::new(
                    Vec3::from_slice(p),
                    normal.try_normalize().unwrap_or(Vec3::Y),
                    uv,
                ));
            }
            mesh.indices.extend(m.indices.iter().map(|i| i + offset));
        }
        mesh.validate()?;
        Ok(mesh)
    }
    pub fn primitive(name: &str) -> Result<Self> {
        Ok(match name {
            "cube" => Self::cube(1.),
            "quad" => Self::quad(1., 1.),
            "sphere" => Self::sphere(1., 40, 24),
            "plane" => Self::plane(2., 1),
            "grid" => Self::grid(2., 8, 0.02),
            _ => anyhow::bail!("unknown mesh {name}"),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_meshes() -> Result<()> {
        for id in ["quad", "cube", "plane", "grid", "sphere"] {
            Mesh::primitive(id)?.validate()?;
        }
        let mesh = Mesh::obj("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf -4 -3 -2 -1\n")?;
        assert_eq!(mesh.indices.len(), 6);
        assert!(mesh.vertices.iter().all(|v| v.normal == [0., 0., 1.]));
        assert!(Mesh::obj("f -99 -1 -2").is_err());
        Ok(())
    }
}
