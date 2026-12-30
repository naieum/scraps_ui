//! Immutable premultiplied RGBA images with stable GPU cache identities.
use anyhow::{Context, Result, ensure};
use image::{AnimationDecoder, ImageDecoder};
use std::{
    io::Cursor,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

const MAX_BYTES: usize = 256 * 1024 * 1024;
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    id: u64,
    width: u32,
    height: u32,
    pixels: Arc<[u8]>,
}
impl Image {
    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
    pub fn premultiplied(width: u32, height: u32, pixels: impl Into<Arc<[u8]>>) -> Result<Self> {
        let pixels = pixels.into();
        let n = u64::from(width) * u64::from(height);
        ensure!(
            n > 0 && n <= MAX_BYTES as u64 / 4 && n * 4 == pixels.len() as u64,
            "invalid RGBA buffer {width} × {height}"
        );
        Ok(Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            width,
            height,
            pixels,
        })
    }
    pub fn rgba(width: u32, height: u32, mut pixels: Vec<u8>) -> Result<Self> {
        premultiply(&mut pixels);
        Self::premultiplied(width, height, pixels)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.starts_with(b"<") || bytes.starts_with(b"\xef\xbb\xbf<") {
            return Self::svg(bytes, None);
        }
        let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
        reader.limits(limits());
        let rgba = reader.decode()?.into_rgba8();
        Self::rgba(rgba.width(), rgba.height(), rgba.into_raw())
    }
    /// Encode a conventional straight-alpha PNG.
    pub fn png(&self) -> Result<Vec<u8>> {
        use image::ImageEncoder;
        let mut pixels = self.pixels.to_vec();
        unpremultiply(&mut pixels);
        let mut png = vec![];
        image::codecs::png::PngEncoder::new(&mut png).write_image(
            &pixels,
            self.width,
            self.height,
            image::ExtendedColorType::Rgba8,
        )?;
        Ok(png)
    }
    /// Lanczos3 sampling in premultiplied space keeps transparent edges clean.
    pub fn resized(&self, width: u32, height: u32) -> Result<Self> {
        if (width, height) == (self.width, self.height) {
            return Ok(self.clone());
        }
        ensure!(
            width > 0 && height > 0 && u64::from(width) * u64::from(height) <= MAX_BYTES as u64 / 4,
            "invalid resize dimensions"
        );
        let image = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(
            self.width,
            self.height,
            self.pixels.as_ref(),
        )
        .unwrap();
        let mut out =
            image::imageops::resize(&image, width, height, image::imageops::FilterType::Lanczos3);
        for p in out.pixels_mut() {
            let a = p[3];
            for v in &mut p.0[..3] {
                *v = (*v).min(a);
            }
        }
        Self::premultiplied(width, height, out.into_raw())
    }
    /// Decode a local path, bundled `icon:name`, inline SVG, or base64
    /// image data URL. This function never performs network requests.
    pub fn source(src: &str) -> Result<Self> {
        use base64::Engine;
        if let Some(name) = src.strip_prefix("icon:") {
            return Self::icon(name, 64);
        }
        if let Some(rest) = src.strip_prefix("data:image/") {
            let (_, encoded) = rest
                .split_once(";base64,")
                .context("expected a base64 image")?;
            ensure!(encoded.len() <= MAX_BYTES, "data URL exceeds image budget");
            return Self::decode(&base64::engine::general_purpose::STANDARD.decode(encoded)?);
        }
        if src.trim_start().starts_with('<') {
            return Self::svg(src.as_bytes(), None);
        }
        Self::load(src)
    }
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        Self::decode(&std::fs::read(path)?)
    }
    pub fn svg(bytes: &[u8], size: Option<(u32, u32)>) -> Result<Self> {
        let tree = resvg::usvg::Tree::from_data(bytes, &Default::default(), &Default::default())?;
        let original = tree.size();
        let (w, h) = size.unwrap_or((
            original.width().ceil() as u32,
            original.height().ceil() as u32,
        ));
        ensure!(
            w > 0 && h > 0 && u64::from(w) * u64::from(h) <= MAX_BYTES as u64 / 4,
            "invalid SVG dimensions"
        );
        let mut pix = resvg::tiny_skia::Pixmap::new(w, h).context("invalid pixmap")?;
        let m = resvg::tiny_skia::Transform::from_scale(
            w as f32 / original.width(),
            h as f32 / original.height(),
        );
        resvg::render(&tree, m, &mut pix.as_mut());
        Self::premultiplied(w, h, pix.take())
    }
    pub fn icon(name: &str, size: u32) -> Result<Self> {
        let data: &[u8] = match name {
            "home" => include_bytes!("../assets/icons/home.svg"),
            "heart" => include_bytes!("../assets/icons/heart.svg"),
            "check" => include_bytes!("../assets/icons/check.svg"),
            "search" => include_bytes!("../assets/icons/search.svg"),
            "settings" => include_bytes!("../assets/icons/settings.svg"),
            "user" => include_bytes!("../assets/icons/user.svg"),
            _ => anyhow::bail!("unknown icon {name}"),
        };
        Self::svg(data, Some((size, size)))
    }
}
fn limits() -> image::Limits {
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(MAX_BYTES as u64);
    lim.max_image_width = Some(16384);
    lim.max_image_height = Some(16384);
    lim
}
pub(crate) fn premultiply(pixels: &mut [u8]) {
    for px in pixels.as_chunks_mut::<4>().0 {
        let a = px[3] as u16;
        for c in &mut px[..3] {
            *c = ((*c as u16 * a + 127) / 255) as u8;
        }
    }
}
pub fn unpremultiply(pixels: &mut [u8]) {
    for px in pixels.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        for c in &mut px[..3] {
            *c = (*c as u32 * 255 + a / 2)
                .checked_div(a)
                .unwrap_or(0)
                .min(255) as u8;
        }
    }
}

#[derive(Clone, Debug)]
pub struct Animation {
    frames: Arc<[(Duration, Image)]>,
    duration: Duration,
}
impl Animation {
    pub fn gif(bytes: &[u8]) -> Result<Self> {
        let mut gif = image::codecs::gif::GifDecoder::new(Cursor::new(bytes))?;
        gif.set_limits(limits())?;
        let mut frames = vec![];
        let mut duration = Duration::ZERO;
        let mut total = 0;
        for frame in gif.into_frames() {
            let frame = frame?;
            let (n, d) = frame.delay().numer_denom_ms();
            duration += Duration::from_secs_f64((n as f64 / d.max(1) as f64 / 1000.).max(0.01));
            let buf = frame.into_buffer();
            total += buf.len();
            ensure!(
                total <= MAX_BYTES && frames.len() < 4096,
                "decoded GIF exceeds frame budget"
            );
            frames.push((
                duration,
                Image::rgba(buf.width(), buf.height(), buf.into_raw())?,
            ));
        }
        ensure!(!frames.is_empty(), "empty GIF");
        Ok(Self {
            frames: frames.into(),
            duration,
        })
    }
    pub fn duration(&self) -> Duration {
        self.duration
    }
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }
    pub fn next_delay(&self, time: Duration) -> Duration {
        let at = time.as_nanos() % self.duration.as_nanos();
        let end = self.frames[self.frames.partition_point(|(end, _)| end.as_nanos() <= at)].0;
        Duration::from_nanos((end.as_nanos() - at) as u64)
    }
    pub fn frame(&self, time: Duration) -> &Image {
        let at = time.as_nanos() % self.duration.as_nanos();
        &self.frames[self.frames.partition_point(|(end, _)| end.as_nanos() <= at)].1
    }
}
#[test]
fn image_and_svg_checks() {
    assert!(Image::rgba(10, 2, vec![0; 79]).is_err());
    assert_eq!(
        Image::rgba(1, 1, vec![200, 30, 0, 128]).unwrap().pixels(),
        [100, 15, 0, 128]
    );
    assert!(
        Image::icon("heart", 32)
            .unwrap()
            .pixels()
            .iter()
            .any(|v| *v > 0)
    );
}
