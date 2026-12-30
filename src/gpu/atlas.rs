use super::*;
use crate::TextSystem;
use anyhow::{Result, ensure};
use cosmic_text::{CacheKey, SwashContent};
use std::collections::HashMap;

const PAGE: u32 = 1024;
#[derive(Clone, Copy)]
pub(super) struct Glyph {
    pub page: usize,
    pub rect: crate::Rect,
    pub left: i32,
    pub top: i32,
    pub color: bool,
}
pub(super) struct Atlas {
    map: HashMap<(u64, CacheKey), Option<Glyph>>,
    options: RendererOptions,
    #[cfg(feature = "baked-atlas")]
    uploaded: bool,
    pub baked_hits: u32,
    pub pages: Vec<Target>,
    x: u32,
    y: u32,
    row: u32,
    pub misses: u32,
}
impl Atlas {
    pub fn new(gpu: &Gpu, options: RendererOptions) -> Result<Self> {
        let y = 1;
        #[cfg(feature = "baked-atlas")]
        let y = if options.baked_atlas {
            baked::height() + 1
        } else {
            y
        };
        Ok(Self {
            map: HashMap::new(),
            pages: vec![gpu.target(PAGE, PAGE)?],
            x: 1,
            y,
            row: 0,
            misses: 0,
            options,
            baked_hits: 0,
            #[cfg(feature = "baked-atlas")]
            uploaded: false,
        })
    }
    pub fn begin(&mut self, gpu: &Gpu) -> Result<()> {
        // Never recycle a page referenced by commands from the same frame.
        if self.pages.len() > self.options.max_atlas_pages
            || self.map.len() > self.options.max_cached_glyphs
        {
            *self = Self::new(gpu, self.options)?;
        }
        self.baked_hits = 0;
        self.misses = 0;
        Ok(())
    }
    pub fn get(&mut self, gpu: &Gpu, sys: &mut TextSystem, key: CacheKey) -> Result<Option<Glyph>> {
        #[cfg(feature = "baked-atlas")]
        if self.options.baked_atlas
            && key.font_id == sys.inter
            && let Some(hit) = baked::lookup(key)
        {
            if !self.uploaded {
                baked::upload(gpu, &self.pages[0])?;
                self.uploaded = true;
            }
            self.baked_hits += 1;
            return Ok(hit);
        }
        // fontdb IDs are local to a database. A renderer can serve more than
        // one runtime, including runtimes with different user-provided faces.
        let id = (sys.font_set, key);
        if let Some(g) = self.map.get(&id) {
            return Ok(*g);
        }
        self.misses += 1;
        let Some(bitmap) = sys.rasterize(key) else {
            self.map.insert(id, None);
            return Ok(None);
        };
        let p = bitmap.placement;
        let (w, h) = (p.width, p.height);
        if w == 0 || h == 0 {
            self.map.insert(id, None);
            return Ok(None);
        }
        ensure!(
            w + 2 <= PAGE && h + 2 <= PAGE,
            "glyph {w} × {h} exceeds atlas page"
        );
        if self.x + w + 1 > PAGE {
            self.x = 1;
            self.y += self.row + 2;
            self.row = 0;
        }
        if self.y + h + 1 > PAGE {
            self.pages.push(gpu.target(PAGE, PAGE)?);
            self.row = 0;
            self.x = 1;
            self.y = 1;
        }
        let color = bitmap.content == SwashContent::Color;
        let bytes = match bitmap.content {
            SwashContent::Mask => bitmap.data.iter().flat_map(|&c| [c, c, c, c]).collect(),
            SwashContent::Color => bitmap.data,
            SwashContent::SubpixelMask => bitmap
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|c| [c[0].max(c[1]).max(c[2]); 4])
                .collect(),
        };
        let page = self.pages.len() - 1;
        gpu.write_rgba(&self.pages[page], self.x, self.y, w, h, &bytes)?;
        let g = Glyph {
            page,
            rect: crate::Rect::new(self.x as f32, self.y as f32, w as f32, h as f32),
            left: p.left,
            top: p.top,
            color,
        };
        self.x += w + 2;
        self.row = self.row.max(h);
        self.map.insert(id, Some(g));
        Ok(Some(g))
    }
}

#[cfg(feature = "baked-atlas")]
mod baked {
    use super::*;
    use cosmic_text::SubpixelBin;
    use std::sync::LazyLock;

    // Maintained by examples/bake_atlas.rs. Only the trusted build artifact
    // is decoded. Zero fraction, unmodified Inter, at integral pixel sizes.
    const FILE: &[u8] = include_bytes!("../../assets/fonts/inter.atlas");
    fn number(i: usize) -> u32 {
        u32::from_le_bytes(FILE[i..i + 4].try_into().unwrap())
    }
    pub fn height() -> u32 {
        number(12)
    }
    fn end() -> usize {
        16 + number(8) as usize * 18
    }
    type Entry = (u16, u16, u16);
    static INDEX: LazyLock<HashMap<Entry, Option<Glyph>>> = LazyLock::new(|| {
        assert_eq!(&FILE[..8], b"BUIA0001");
        assert!(height() < PAGE);
        assert_eq!(FILE.len() - end(), (PAGE * height()) as usize);
        FILE[16..end()]
            .as_chunks::<18>()
            .0
            .iter()
            .map(|item| {
                let word = |i: usize| u16::from_le_bytes([item[2 * i], item[2 * i + 1]]);
                let key = (word(0), word(1), word(2));
                let rect = crate::Rect::new(
                    word(3) as f32,
                    word(4) as f32,
                    word(5) as f32,
                    word(6) as f32,
                );
                let g = Glyph {
                    page: 0,
                    rect,
                    left: word(7) as i16 as i32,
                    top: word(8) as i16 as i32,
                    color: false,
                };
                (key, (!rect.is_empty()).then_some(g))
            })
            .collect()
    });
    pub(super) fn lookup(key: CacheKey) -> Option<Option<Glyph>> {
        if key.x_bin != SubpixelBin::Zero || key.y_bin != SubpixelBin::Zero || !key.flags.is_empty()
        {
            return None;
        }
        let size = f32::from_bits(key.font_size_bits);
        if size.fract() != 0. {
            return None;
        }
        INDEX
            .get(&(key.glyph_id, key.font_weight.0, size as u16))
            .copied()
    }
    pub(super) fn upload(gpu: &Gpu, t: &Target) -> Result<()> {
        let pixels = &FILE[end()..];
        let mut rgba = vec![0; pixels.len() * 4];
        for (dst, &a) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
            dst.fill(a);
        }
        gpu.write_rgba(t, 0, 0, PAGE, height(), &rgba)
    }
}
