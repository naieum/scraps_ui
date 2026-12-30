use super::*;
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Transform(pub Vec<Operation>);
#[derive(Debug, Clone, PartialEq)]
pub enum Operation {
    Translate(Length, Length, f32),
    Scale(Vec3),
    Rotate(Vec3, f32),
    Skew(Vec2),
    Perspective(f32),
    Matrix(Mat4),
}
impl Operation {
    fn parse(name: &str, args: &str) -> Result<Self> {
        let args = split(args, if args.contains(',') { ',' } else { ' ' })?;
        let get = |i: usize| args.get(i).copied().context("missing transform argument");
        let zero = Length::default();
        let len = |i| Length::parse(get(i)?);
        let n = |i| num(get(i)?);
        let deg = |i| angle(get(i)?);
        Ok(match name.to_lowercase().as_str() {
            "translate" => {
                Self::Translate(len(0)?, if args.len() > 1 { len(1)? } else { zero }, 0.)
            }
            "translatex" => Self::Translate(len(0)?, zero, 0.),
            "translatey" => Self::Translate(zero, len(0)?, 0.),
            "translatez" => Self::Translate(zero, zero, len(0)?.px),
            "translate3d" => Self::Translate(len(0)?, len(1)?, len(2)?.px),
            "scale" => Self::Scale(vec3(n(0)?, if args.len() > 1 { n(1)? } else { n(0)? }, 1.)),
            "scalex" => Self::Scale(vec3(n(0)?, 1., 1.)),
            "scaley" => Self::Scale(vec3(1., n(0)?, 1.)),
            "scalez" => Self::Scale(vec3(1., 1., n(0)?)),
            "scale3d" => Self::Scale(vec3(n(0)?, n(1)?, n(2)?)),
            "rotate" | "rotatez" => Self::Rotate(Vec3::Z, deg(0)?),
            "rotatex" => Self::Rotate(Vec3::X, deg(0)?),
            "rotatey" => Self::Rotate(Vec3::Y, deg(0)?),
            "rotate3d" => Self::Rotate(
                vec3(n(0)?, n(1)?, n(2)?)
                    .try_normalize()
                    .context("zero rotation axis")?,
                deg(3)?,
            ),
            "skew" => Self::Skew(vec2(deg(0)?, if args.len() > 1 { deg(1)? } else { 0. })),
            "skewx" => Self::Skew(vec2(deg(0)?, 0.)),
            "skewy" => Self::Skew(vec2(0., deg(0)?)),
            "perspective" => {
                let distance = len(0)?.px;
                ensure!(distance > 0., "invalid perspective");
                Self::Perspective(distance.recip())
            }
            "matrix" => Self::Matrix(Mat4::from_cols_array(&[
                n(0)?,
                n(1)?,
                0.,
                0.,
                n(2)?,
                n(3)?,
                0.,
                0.,
                0.,
                0.,
                1.,
                0.,
                n(4)?,
                n(5)?,
                0.,
                1.,
            ])),
            "matrix3d" => {
                let values = args.into_iter().map(num).collect::<Result<Vec<_>>>()?;
                ensure!(values.len() == 16, "matrix3d needs 16 values");
                Self::Matrix(Mat4::from_cols_slice(&values))
            }
            _ => bail!("unsupported transform {name}"),
        })
    }
    pub fn matrix(&self, size: Vec2) -> Mat4 {
        match *self {
            Self::Translate(x, y, z) => {
                Mat4::from_translation(vec3(x.resolve(size.x, 0.), y.resolve(size.y, 0.), z))
            }
            Self::Scale(v) => Mat4::from_scale(v),
            Self::Rotate(axis, a) => Mat4::from_axis_angle(axis, a),
            Self::Skew(a) => {
                let mut m = Mat4::IDENTITY;
                m.y_axis.x = a.x.tan();
                m.x_axis.y = a.y.tan();
                m
            }
            Self::Perspective(p) => {
                let mut m = Mat4::IDENTITY;
                m.z_axis.w = -p;
                m
            }
            Self::Matrix(m) => m,
        }
    }
    fn identity(&self) -> Self {
        match self {
            Self::Translate(..) => Self::Translate(Length::default(), Length::default(), 0.),
            Self::Scale(_) => Self::Scale(Vec3::ONE),
            Self::Rotate(a, _) => Self::Rotate(*a, 0.),
            Self::Skew(_) => Self::Skew(Vec2::ZERO),
            Self::Perspective(_) => Self::Perspective(0.),
            Self::Matrix(_) => Self::Matrix(Mat4::IDENTITY),
        }
    }
    fn mix(&self, b: &Self, t: f32) -> Self {
        match (self, b) {
            (Self::Translate(ax, ay, az), Self::Translate(bx, by, bz)) => {
                Self::Translate(ax.mix(*bx, t), ay.mix(*by, t), mix(*az, *bz, t))
            }
            (Self::Scale(a), Self::Scale(b)) => Self::Scale(a.lerp(*b, t)),
            (Self::Rotate(a, x), Self::Rotate(b, y)) if a == b => Self::Rotate(*a, mix(*x, *y, t)),
            (Self::Skew(a), Self::Skew(b)) => Self::Skew(a.lerp(*b, t)),
            (Self::Perspective(a), Self::Perspective(b)) => Self::Perspective(mix(*a, *b, t)),
            _ => Self::Matrix(self.matrix(Vec2::ZERO) * (1. - t) + b.matrix(Vec2::ZERO) * t),
        }
    }
}
impl Transform {
    pub fn parse(s: &str) -> Result<Self> {
        if s == "none" {
            return Ok(Self::default());
        }
        let mut ops = vec![];
        for item in split(s, ' ')? {
            let (name, body) = function(item)?;
            ops.push(Operation::parse(name, body)?);
        }
        ensure!(!ops.is_empty(), "empty transform");
        Ok(Self(ops))
    }
    pub fn matrix(&self, size: Vec2) -> Mat4 {
        self.0
            .iter()
            .fold(Mat4::IDENTITY, |m, v| m * v.matrix(size))
    }
    pub(super) fn mix(&self, b: &Self, t: f32) -> Self {
        let mut out = vec![];
        for i in 0..self.0.len().max(b.0.len()) {
            let a = self.0.get(i).cloned().unwrap_or_else(|| b.0[i].identity());
            let b = b.0.get(i).cloned().unwrap_or_else(|| a.identity());
            out.push(a.mix(&b, t));
        }
        Self(out)
    }
}
