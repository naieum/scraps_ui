//! A repeatable, windowless workload for comparing the retained update paths.
//! cargo run --release --example bench -- --samples 120 [--gpu]
use scraps_ui::{Renderer, Result, TextSystem, prelude::*, serde_json::json, wgpu};
use std::time::{Duration, Instant};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 900;
const CARDS: usize = 25;
const BARS: usize = 32;

#[derive(Clone)]
struct Data {
    tint: Signal<Color>,
    bars: Vec<Signal<f32>>,
}
impl Data {
    fn new() -> Self {
        Self {
            tint: Signal::new(rgb(0x9a8bf6)),
            bars: (0..CARDS * BARS)
                .map(|i| Signal::new(height(i, 0)))
                .collect(),
        }
    }
    fn view(&self) -> Element {
        div()
            .grid_cols(5)
            .grid_rows(5)
            .gap(12.)
            .bg(rgb(0x101114))
            .p(16.)
            .children(
                self.bars
                    .as_chunks::<BARS>()
                    .0
                    .iter()
                    .enumerate()
                    .map(|(card, series)| {
                        col()
                            .key(format!("series-{card}"))
                            .p(10.)
                            .gap(8.)
                            .rounded(10.)
                            .bg(rgb(0x1e1e22))
                            .child(text(format!("Series {:02}", card + 1)).text_size(14.))
                            .child(
                                row()
                                    .flex_1()
                                    .items_end()
                                    .gap(2.)
                                    .children(series.iter().map(|h| {
                                        div()
                                            .flex_1()
                                            .rounded(2.)
                                            .bind_height(h.clone())
                                            .bind_bg(self.tint.clone())
                                    })),
                            )
                    }),
            )
    }
}
fn height(index: usize, step: usize) -> f32 {
    12. + (index.wrapping_mul(37).wrapping_add(step.wrapping_mul(13)) % 84) as f32
}

#[derive(Copy, Clone, Debug)]
enum Case {
    Idle,
    Repaint,
    Tint,
    Single,
    All,
    Rebuild,
}
impl Case {
    fn change(self, frame: usize, rt: &mut Runtime, data: &Data) {
        match self {
            Self::Idle => (),
            Self::Repaint => rt.request_paint(),
            Self::Tint => data.tint.set(if frame % 2 == 1 {
                rgb(0x4acca3)
            } else {
                rgb(0x9a8bf6)
            }),
            Self::Single => data.bars[23].set(height(23, frame)),
            Self::All => {
                for (i, bar) in data.bars.iter().enumerate() {
                    bar.set(height(i, frame));
                }
            }
            Self::Rebuild => rt.request_build(),
        }
    }
}

fn workload(case: Case, samples: usize, mut renderer: Option<&mut Renderer>) -> Result<()> {
    let data = Data::new();
    let captured = data.clone();
    let mut rt = Runtime::with_text(
        Theme::dark(),
        move |_| captured.view(),
        TextSystem::new(false),
    );
    let target = renderer
        .as_ref()
        .map(|r| r.gpu.target(WIDTH, HEIGHT))
        .transpose()?;
    let size = vec2(WIDTH as f32, HEIGHT as f32);
    let mut micros = Vec::with_capacity(samples);
    const WARMUP: usize = 8;
    // Idle frames are faster than one timer tick on some machines.
    let batch = if matches!(case, Case::Idle) { 1024 } else { 1 };
    for i in 0..(WARMUP + samples) {
        let start = Instant::now();
        case.change(i, &mut rt, &data);
        let time = i as f64 / 60.;
        if let (Some(renderer), Some(target)) = (renderer.as_deref_mut(), target.as_ref()) {
            rt.render(renderer, target, 1., time)?;
            // Include GPU completion. This is single-frame latency, not throughput.
            renderer.gpu.device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(30)),
            })?;
        } else {
            for j in 0..batch {
                let now = time + j as f64 / (60. * batch as f64);
                std::hint::black_box(rt.frame(size, 1., now)?);
            }
        }
        if i >= WARMUP {
            micros.push(start.elapsed().as_secs_f64() * 1e6 / batch as f64);
        }
    }
    micros.sort_by(f64::total_cmp);
    let percentile = |p: usize| micros[(samples * p).div_ceil(100) - 1];
    let gpu = renderer.as_ref().map(|r| r.stats);
    println!(
        "{}",
        json!({"case":format!("{case:?}"),"samples":samples,"batch":batch,"p50_us":percentile(50),
        "p95_us":percentile(95),"last_frame":rt.stats,"gpu":gpu})
    );
    Ok(())
}
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let (mut samples, mut gpu) = (120usize, false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--samples" => {
                samples = args
                    .next()
                    .ok_or_else(|| scraps_ui::anyhow::anyhow!("missing sample count"))?
                    .parse()?
            }
            "--gpu" => gpu = true,
            "--help" => {
                println!("bench [--samples 120] [--gpu]");
                return Ok(());
            }
            _ => scraps_ui::anyhow::bail!("unrecognized argument {arg}"),
        }
    }
    scraps_ui::anyhow::ensure!(
        (1..=1_000_000).contains(&samples),
        "samples must be 1..=1000000"
    );
    for case in [
        Case::Idle,
        Case::Repaint,
        Case::Tint,
        Case::Single,
        Case::All,
        Case::Rebuild,
    ] {
        workload(case, samples, None)?;
    }
    if gpu {
        let mut renderer = Renderer::headless()?;
        let info = renderer.gpu.adapter.get_info();
        eprintln!("{} ({:?})", info.name, info.backend);
        workload(Case::All, samples, Some(&mut renderer))?;
    }
    Ok(())
}
