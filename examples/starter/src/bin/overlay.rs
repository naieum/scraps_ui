//! Plug the counter into a host application's wgpu render loop.
use scraps_ui::{Gpu, Renderer, Result, gpu, prelude::*, wgpu};

fn main() -> Result<()> {
    // Stand in for the app's existing device and destination.
    let host = Gpu::headless()?;
    let target = host.target(680, 420)?;

    // Clone wgpu handles to share the same GPU, without creating a second device.
    let shared = Gpu::from_device(
        host.instance.clone(),
        host.adapter.clone(),
        host.device.clone(),
        host.queue.clone(),
    );
    let mut ui = Embedded::new(
        Runtime::new(Theme::dark(), scraps_ui_starter::view),
        Renderer::new(shared)?,
    )?;

    // Begin the host's frame. This first pass represents your scene.
    let mut encoder = host.encoder();
    {
        let _scene = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(gpu::attachment(&target.view, Some(rgb(0x18303a))))],
            ..Default::default()
        });
    }

    // Add UI to the same encoder and let the host submit the whole frame.
    ui.encode_overlay(&mut encoder, &target.view, target.format(), 0.)?;
    host.queue.submit([encoder.finish()]);

    // Only this sample's screenshot needs a readback.
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "overlay.png".into());
    target.save(&host, path)
}
