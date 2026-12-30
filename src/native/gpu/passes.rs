use super::*;

pub(super) unsafe extern "C" fn begin(
    p: Host,
    encoder: u64,
    target: u64,
    desc: *const PassDesc,
) -> u64 {
    call(p, 0, |b| {
        ensure!(
            encoder == b.encoder && target == b.target && b.open.is_none() && b.passes.len() < 1024,
            "invalid or nested render pass"
        );
        ensure!(
            !desc.is_null() && unsafe { ptr::read(desc.cast::<u32>()) } >= size::<PassDesc>(),
            "short render pass descriptor"
        );
        let d = unsafe { desc.read() };
        ensure!(
            d.api_version == VERSION && d.color_load <= 2 && d.depth_load <= 2,
            "invalid render pass"
        );
        let id = b.next();
        b.open = Some(id);
        b.passes.push(Pass {
            id,
            desc: d,
            commands: vec![],
        });
        Ok(id)
    })
}
pub(super) unsafe extern "C" fn end(p: Host, pass: u64) {
    call(p, (), |b| {
        ensure!(b.open == Some(pass), "invalid render pass");
        b.open = None;
        Ok(())
    });
}
pub(super) unsafe extern "C" fn set_pipeline(p: Host, pass: u64, id: u64) {
    call(p, (), |b| {
        let Resource::Pipeline(pipe, depth) = b.get(id)? else {
            bail!("expected pipeline")
        };
        b.push(pass, Command::Pipeline(pipe.clone(), *depth))
    });
}
pub(super) unsafe extern "C" fn set_group(p: Host, pass: u64, index: u32, id: u64) {
    call(p, (), |b| {
        let Resource::Group(group, dynamic) = b.get(id)? else {
            bail!("expected bind group")
        };
        b.push(pass, Command::Group(index, group.clone(), *dynamic))
    });
}
pub(super) unsafe extern "C" fn vertex_buffer(p: Host, pass: u64, slot: u32, id: u64, offset: u64) {
    call(p, (), |b| {
        let buf = b.buffer(id)?;
        ensure!(
            offset < buf.size() && buf.usage().contains(w::BufferUsages::VERTEX),
            "invalid vertex buffer"
        );
        b.push(pass, Command::Vertex(slot, buf.clone(), offset))
    });
}
pub(super) unsafe extern "C" fn index_buffer(p: Host, pass: u64, id: u64, offset: u64) {
    call(p, (), |b| {
        let buf = b.buffer(id)?;
        ensure!(
            offset < buf.size()
                && offset.is_multiple_of(4)
                && buf.usage().contains(w::BufferUsages::INDEX),
            "invalid index buffer"
        );
        b.push(pass, Command::Index(buf.clone(), offset))
    });
}
pub(super) unsafe extern "C" fn viewport(
    p: Host,
    pass: u64,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    min: f32,
    max: f32,
) {
    call(p, (), |b| {
        ensure!(
            x >= 0.
                && y >= 0.
                && width >= 0.
                && height >= 0.
                && x + width <= b.dim[0] as f32
                && y + height <= b.dim[1] as f32
                && (0.0..=1.).contains(&min)
                && (min..=1.).contains(&max),
            "invalid viewport"
        );
        b.push(pass, Command::Viewport([x, y, width, height, min, max]))
    });
}
pub(super) unsafe extern "C" fn scissor(
    p: Host,
    pass: u64,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) {
    call(p, (), |b| {
        ensure!(
            x <= b.dim[0] && y <= b.dim[1] && width <= b.dim[0] - x && height <= b.dim[1] - y,
            "invalid scissor"
        );
        b.push(pass, Command::Scissor([x, y, width, height]))
    });
}
fn range(first: u32, count: u32) -> Result<Range<u32>> {
    Ok(first..first.checked_add(count).context("invalid draw range")?)
}
pub(super) unsafe extern "C" fn draw(
    p: Host,
    pass: u64,
    vertices: u32,
    instances: u32,
    first: u32,
    instance: u32,
) {
    call(p, (), |b| {
        b.push(
            pass,
            Command::Draw(range(first, vertices)?, range(instance, instances)?),
        )
    });
}
pub(super) unsafe extern "C" fn draw_indexed(
    p: Host,
    pass: u64,
    indices: u32,
    instances: u32,
    first: u32,
    base: i32,
    instance: u32,
) {
    call(p, (), |b| {
        b.push(
            pass,
            Command::Indexed(range(first, indices)?, base, range(instance, instances)?),
        )
    });
}
impl Bridge {
    pub(in crate::native) fn encode(&mut self, frame: &mut SurfaceFrame<'_>) -> Result<()> {
        ensure!(self.open.is_none(), "native GPU pass left open");
        for pass in self.passes.drain(..) {
            let d = pass.desc;
            let depth = if d.has_depth != 0 {
                let format = pass
                    .commands
                    .iter()
                    .find_map(|cmd| {
                        if let Command::Pipeline(_, format) = cmd {
                            *format
                        } else {
                            None
                        }
                    })
                    .unwrap_or(w::TextureFormat::Depth24Plus);
                if self
                    .depth
                    .as_ref()
                    .is_none_or(|t| t.size() != self.dim || t.format() != format)
                {
                    self.depth = Some(frame.gpu.target_format(self.dim[0], self.dim[1], format)?);
                }
                let load = if d.depth_load == 0 {
                    w::LoadOp::Load
                } else {
                    w::LoadOp::Clear(d.depth_clear.clamp(0., 1.))
                };
                Some(w::RenderPassDepthStencilAttachment {
                    view: &self.depth.as_ref().unwrap().view,
                    depth_ops: Some(w::Operations {
                        load,
                        store: w::StoreOp::Store,
                    }),
                    stencil_ops: None,
                })
            } else {
                None
            };
            let clear = w::Color {
                r: d.clear_r as f64,
                g: d.clear_g as f64,
                b: d.clear_b as f64,
                a: d.clear_a as f64,
            };
            let color = w::RenderPassColorAttachment {
                view: &frame.target.view,
                resolve_target: None,
                depth_slice: None,
                ops: w::Operations {
                    store: w::StoreOp::Store,
                    load: if d.color_load == 0 {
                        w::LoadOp::Load
                    } else {
                        w::LoadOp::Clear(clear)
                    },
                },
            };
            frame.gpu.validated("native plugin draw", || {
                let mut render = frame.encoder.begin_render_pass(&w::RenderPassDescriptor {
                    label: Some("native plugin draw"),
                    color_attachments: &[Some(color)],
                    depth_stencil_attachment: depth,
                    ..Default::default()
                });
                for cmd in pass.commands {
                    match cmd {
                        Command::Pipeline(pipe, _) => render.set_pipeline(&pipe),
                        Command::Group(idx, g, n) => render.set_bind_group(idx, &g, &vec![0; n]),
                        Command::Vertex(slot, buf, offset) => {
                            render.set_vertex_buffer(slot, buf.slice(offset..))
                        }
                        Command::Index(buf, offset) => {
                            render.set_index_buffer(buf.slice(offset..), w::IndexFormat::Uint32)
                        }
                        Command::Viewport([x, y, w, h, min, max]) => {
                            render.set_viewport(x, y, w, h, min, max)
                        }
                        Command::Scissor([x, y, w, h]) => render.set_scissor_rect(x, y, w, h),
                        Command::Draw(verts, instances) => render.draw(verts, instances),
                        Command::Indexed(indices, base, instances) => {
                            render.draw_indexed(indices, base, instances)
                        }
                    }
                }
            })?;
        }
        Ok(())
    }
}
