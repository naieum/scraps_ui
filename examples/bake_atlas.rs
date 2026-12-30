//! Maintainer utility for rebuilding the bundled, platform-independent Inter
//! coverage map. Consumers use the generated file directly at compile time.
use anyhow::{Result, ensure};
use cosmic_text::{SubpixelBin, SwashContent};
use scraps_ui::{Color, Text, TextStyle, TextSystem};
use std::collections::BTreeSet;

const WIDTH: usize = 1024;
fn main() -> Result<()> {
    let mut system = TextSystem::new(false);
    let mut keys = BTreeSet::new();
    let chars = (32..=126u8).map(char::from).collect::<String>();
    for height in [12, 13, 14, 15, 16, 18, 20, 24, 26, 28, 30, 32] {
        let weights: &[u16] = if height <= 16 {
            &[400, 500, 600, 700]
        } else {
            &[400, 600]
        };
        for &weight in weights {
            let mut style = TextStyle::new(height as f32, Color::WHITE);
            style.weight = weight;
            for ch in chars.chars() {
                let layout = system.layout(&Text::styled(ch.to_string(), style.clone()), None);
                let glyph = &layout.buffer.layout_runs().next().unwrap().glyphs[0];
                let mut key = glyph.physical((0., 0.), 1.).cache_key;
                key.x_bin = SubpixelBin::Zero;
                ensure!(
                    key.flags.is_empty() && key.y_bin == SubpixelBin::Zero,
                    "unexpected shaping flags"
                );
                keys.insert(key);
            }
        }
    }
    let mut items = keys
        .into_iter()
        .map(|k| (k, system.rasterize(k).unwrap()))
        .collect::<Vec<_>>();
    items.sort_by_key(|(_, bitmap)| std::cmp::Reverse(bitmap.placement.height));
    let mut pixels = vec![0u8; WIDTH * WIDTH];
    let mut records = Vec::new();
    let (mut x, mut y, mut h) = (1usize, 1usize, 0usize);
    for (key, bitmap) in &items {
        let b = bitmap.placement;
        let (w, height) = (b.width as usize, b.height as usize);
        ensure!(
            bitmap.content == SwashContent::Mask,
            "only monochrome masks are supported"
        );
        if x + w + 1 > WIDTH {
            x = 1;
            y += h + 2;
            h = 0;
        }
        ensure!(y + height < WIDTH, "atlas full");
        for row in 0..height {
            let base = (y + row) * WIDTH + x;
            pixels[base..base + w].copy_from_slice(&bitmap.data[row * w..row * w + w]);
        }
        // All values are little endian u16 except signed left and top.
        for field in [
            key.glyph_id,
            key.font_weight.0,
            f32::from_bits(key.font_size_bits) as u16,
            x as u16,
            y as u16,
            w as u16,
            height as u16,
            b.left as i16 as u16,
            b.top as i16 as u16,
        ] {
            records.extend(field.to_le_bytes());
        }
        h = h.max(height);
        x += w + 2;
    }
    let height = y + h + 1;
    let mut data = b"BUIA0001".to_vec();
    data.extend((items.len() as u32).to_le_bytes());
    data.extend((height as u32).to_le_bytes());
    data.extend(&records);
    data.extend(&pixels[..WIDTH * height]);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/inter.atlas");
    if std::env::args().any(|s| s == "--check") {
        ensure!(std::fs::read(path)? == data, "baked atlas is stale");
    } else {
        std::fs::write(path, &data)?;
    }
    println!(
        "{} glyph masks, {WIDTH} × {height}, {} bytes",
        items.len(),
        data.len()
    );
    Ok(())
}
