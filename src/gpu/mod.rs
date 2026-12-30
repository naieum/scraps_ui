//! WebGPU resources and the native compositor. Raw wgpu handles are public for embedding.
pub use wgpu;
mod cache;
pub use cache::{GpuLimits, GpuOptions, PipelineStats};
mod atlas;
mod batch;
mod device;
mod renderer;
pub use device::*;
pub use renderer::*;
pub mod uniforms;

#[cfg(feature = "baked-spirv")]
fn baked_spirv(source: &str) -> Option<&'static [u32]> {
    macro_rules! builtin {
        ($id:literal) => {
            if source == include_str!(concat!("../../shaders/", $id, ".wgsl")) {
                const BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/", $id, ".spv"));
                const DATA: [u32; BYTES.len() / 4] = {
                    let mut data = [0; BYTES.len() / 4];
                    let mut i = 0;
                    while i < data.len() {
                        let k = i * 4;
                        data[i] = u32::from_le_bytes([
                            BYTES[k],
                            BYTES[k + 1],
                            BYTES[k + 2],
                            BYTES[k + 3],
                        ]);
                        i += 1;
                    }
                    data
                };
                return Some(&DATA);
            }
        };
    }
    builtin!("ui");
    builtin!("present");
    builtin!("filters");
    None
}
