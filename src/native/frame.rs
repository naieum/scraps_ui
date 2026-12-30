use super::*;

/// All borrowed plugin storage is consumed or copied before this guard drops.
struct Lease<'a> {
    instance: &'a Instance,
    frame: bamboo_native_frame,
}
impl Drop for Lease<'_> {
    fn drop(&mut self) {
        // SAFETY: a successful paint hands the host exactly one frame.
        if let Some(release) = self.instance.api.release_frame {
            unsafe { release(self.instance.raw, self.frame.frame_id) };
        }
    }
}
impl Instance {
    pub(super) fn fallback_to_pixels(&self) -> bool {
        if self.mode.get() != Mode::SharedTexture
            || self.info.modes & BAMBOO_NATIVE_MODE_PIXELS == 0
        {
            return false;
        }
        self.mode.set(Mode::Pixels);
        let mut request = self.request.get();
        request.requested_mode = BAMBOO_NATIVE_MODE_PIXELS;
        request.frame_sequence = request.frame_sequence.wrapping_add(1);
        self.request.set(request);
        self.notice.notify(true);
        true
    }
    fn acquire(&self) -> Result<Lease<'_>> {
        let mut raw = bamboo_native_frame {
            struct_size: size::<bamboo_native_frame>(),
            api_version: VERSION,
            ..Default::default()
        };
        let mut error: ErrorBuf = [0; 512];
        let paint = self.api.paint.unwrap();
        check(
            unsafe {
                paint(
                    self.raw,
                    &self.request.get(),
                    &mut raw,
                    error.as_mut_ptr(),
                    error.len(),
                )
            },
            &error,
        )?;
        let lease = Lease {
            instance: self,
            frame: raw,
        };
        ensure!(
            raw.struct_size >= size::<bamboo_native_frame>() && raw.api_version == VERSION,
            "bad plugin frame ABI"
        );
        ensure!(
            raw.kind == 0 || raw.kind == self.mode.get() as u32,
            "unexpected frame type"
        );
        Ok(lease)
    }
    pub(super) fn draw(self: &Rc<Self>, c: &mut PaintCtx<'_>) -> Result<()> {
        self.notice.wake.get();
        if !self.visible.get() {
            return Ok(());
        }
        let generation = self.notice.generation.load(Ordering::Acquire);
        let mut hz = self.hz.get();
        if hz == 0. && self.info.flags & BAMBOO_NATIVE_PLUGIN_FLAG_ANIMATED != 0 {
            hz = 60.;
        }
        let paused = self.paused.get();
        let previous = self.request.get();
        let animated = !paused && hz > 0.;
        if animated {
            c.animate(hz as f32);
        }
        let [width, height] = c
            .bounds
            .extent()
            .round()
            .max(Vec2::ONE)
            .as_uvec2()
            .to_array();
        let [pw, ph] = (c.bounds.extent() * c.scale)
            .round()
            .max(Vec2::ONE)
            .as_uvec2()
            .to_array();
        ensure!(
            width.max(height).max(pw).max(ph) <= BAMBOO_NATIVE_MAX_SURFACE_DIMENSION,
            "oversized plugin surface"
        );
        let dims = (width, height, c.scale);
        let resize = self.dimensions.get() != dims;
        if resize {
            if let Some(f) = self.api.resize {
                check(unsafe { f(self.raw, width, height, c.scale) }, &[])?;
            }
            self.dimensions.set(dims);
        }
        let now = c.age as f64;
        let update = previous.frame_sequence == 0
            || resize
            || previous.invalidation_generation != generation
            || animated && (now - previous.time_seconds + 1e-6) * hz >= 1.;
        if update {
            self.request.set(bamboo_native_frame_request {
                struct_size: size::<bamboo_native_frame_request>(),
                api_version: VERSION,
                width,
                height,
                pixel_width: pw,
                pixel_height: ph,
                scale: c.scale,
                visible: 1,
                focused: u32::from(c.interaction.focused),
                paused: u32::from(paused),
                requested_mode: self.mode.get() as u32,
                invalidation_generation: generation,
                frame_sequence: previous.frame_sequence + 1,
                time_seconds: now,
            });
        }
        if self.mode.get() == Mode::GpuCommands
            || self.mode.get() == Mode::SharedTexture && self.import.borrow().is_none()
        {
            c.canvas.surface(c.id(), c.bounds, self.clone(), [0.; 4]);
        } else {
            if update {
                let lease = self.acquire()?;
                let f = &lease.frame;
                let mut out = Canvas::new();
                match f.kind {
                    BAMBOO_NATIVE_MODE_PIXELS => {
                        // SAFETY: frame memory belongs to this lease, validated against ABI limits.
                        let image = unsafe { pixels(f) }?;
                        out.image(c.bounds, &image, Fit::Stretch, 0.);
                    }
                    BAMBOO_NATIVE_MODE_PRIMITIVES => unsafe { primitives(f, &mut out) }?,
                    BAMBOO_NATIVE_MODE_SHARED_TEXTURE => {
                        let desc = &f.shared_texture;
                        validate_shared(&self.info, desc)?;
                        let importer = self
                            .import
                            .borrow()
                            .clone()
                            .context("set an importer for this shared texture kind")?;
                        let image = match importer(desc) {
                            Ok(image) => image,
                            Err(_) if self.fallback_to_pixels() => {
                                drop(lease);
                                return self.draw(c);
                            }
                            Err(error) => return Err(error),
                        };
                        ensure!(
                            [image.width(), image.height()] == [desc.width, desc.height],
                            "imported image size mismatch"
                        );
                        out.image(c.bounds, &image, Fit::Stretch, 0.);
                    }
                    BAMBOO_NATIVE_MODE_NONE => {}
                    _ => bail!("unknown plugin frame kind"),
                }
                if f.kind != BAMBOO_NATIVE_MODE_NONE {
                    self.cache.replace(Some(out));
                }
                self.failure.take();
            }
            if let Some(out) = self.cache.borrow().as_ref() {
                c.canvas.append(out);
            }
        }
        Ok(())
    }
}
impl GpuSurface for Instance {
    fn revision(&self) -> Option<u64> {
        Some(self.request.get().frame_sequence)
    }
    fn premultiplied(&self) -> bool {
        self.premul.get()
    }
    fn render(&self, frame: &mut SurfaceFrame<'_>) -> Result<()> {
        let lease = self.acquire()?;
        if lease.frame.kind == BAMBOO_NATIVE_MODE_NONE {
            return Ok(());
        }
        if self.mode.get() == Mode::SharedTexture {
            let desc = &lease.frame.shared_texture;
            let outcome = validate_shared(&self.info, desc).and_then(|_| {
                if let Some(importer) = self.gpu_import.borrow().as_ref() {
                    let texture = importer(frame.gpu, desc)?;
                    shared::sample(frame.gpu, desc, frame.target, texture, None)
                } else {
                    // SAFETY: the producer must honor the lease until release_frame.
                    unsafe { shared::copy_to(frame.gpu, desc, frame.target) }
                }
            });
            match outcome {
                Ok(()) => {
                    self.failure.take();
                    self.premul.set(desc.premultiplied != 0);
                    return Ok(());
                }
                Err(error) => {
                    self.failure.replace(Some(error.to_string()));
                    if !self.fallback_to_pixels() {
                        return Err(error);
                    }
                    // Do not ask the producer for another frame until its slot is free.
                    drop(lease);
                    let fallback = self.acquire()?;
                    if fallback.frame.kind == BAMBOO_NATIVE_MODE_NONE {
                        return Ok(());
                    }
                    return self.upload_pixels(frame, &fallback.frame);
                }
            }
        }
        if self.mode.get() == Mode::Pixels {
            return self.upload_pixels(frame, &lease.frame);
        }
        self.premul.set(lease.frame.premultiplied != 0);
        let mut state = self.bridge.borrow_mut();
        if state.as_ref().is_none_or(|b| !b.same_device(frame.gpu)) {
            *state = Some(gpu::Bridge::new(frame.gpu));
        }
        let bridge = state.as_mut().unwrap();
        let command = bridge.start(
            frame,
            lease.frame.frame_id,
            self.request.get().invalidation_generation,
        );
        let mut error: ErrorBuf = [0; 512];
        let f = self.api.render_gpu.context("missing render_gpu")?;
        check(
            unsafe { f(self.raw, &command, error.as_mut_ptr(), error.len()) },
            &error,
        )?;
        bridge.encode(frame)?;
        self.failure.take();
        Ok(())
    }
}
fn validate_shared(info: &Metadata, d: &bamboo_native_shared_texture_desc) -> Result<()> {
    shared::validate(d)?;
    ensure!(
        info.texture_kinds & (1 << d.kind) != 0,
        "texture kind was not declared by the producer"
    );
    ensure!(
        d.fence.kind == 0 || info.fence_kinds & (1 << d.fence.kind) != 0,
        "fence kind was not declared by the producer"
    );
    Ok(())
}
impl Instance {
    fn upload_pixels(&self, frame: &SurfaceFrame<'_>, raw: &bamboo_native_frame) -> Result<()> {
        // SAFETY: the active frame guard retains the pixel storage for this copy.
        let image = unsafe { pixels(raw) }?;
        let src = frame.gpu.upload(&image)?;
        let d = shared::Descriptor {
            width: src.width,
            height: src.height,
            ..Default::default()
        };
        self.premul.set(true);
        shared::sample(frame.gpu, &d, frame.target, src.texture, None)
    }
}
pub(super) unsafe fn pixels(f: &bamboo_native_frame) -> Result<Image> {
    let (w, h) = (f.pixel_width, f.pixel_height);
    ensure!(
        w > 0 && h > 0 && w.max(h) <= BAMBOO_NATIVE_MAX_SURFACE_DIMENSION,
        "bad pixel frame size"
    );
    ensure!(
        f.pixel_format <= 2 && !f.pixels.is_null(),
        "invalid native pixels"
    );
    let row = (if f.pixel_format == 2 { 8 } else { 4 }) * w;
    let pitch = f.bytes_per_row;
    ensure!(
        pitch >= row && u64::from(pitch) * u64::from(h) <= 256 * 1024 * 1024,
        "invalid frame stride or byte count"
    );
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        // SAFETY: valid frame buffer is guaranteed by the plugin. Skip row padding.
        let src =
            unsafe { std::slice::from_raw_parts(f.pixels.add((y * pitch) as usize), row as usize) };
        if f.pixel_format == BAMBOO_NATIVE_PIXEL_RGBA16_FLOAT {
            data.extend(src.as_chunks::<2>().0.iter().map(|c| {
                (half::f16::from_ne_bytes([c[0], c[1]])
                    .to_f32()
                    .clamp(0., 1.)
                    * 255.)
                    .round() as u8
            }));
        } else {
            data.extend_from_slice(src);
        }
    }
    if f.pixel_format == BAMBOO_NATIVE_PIXEL_BGRA8_UNORM {
        for c in data.as_chunks_mut::<4>().0 {
            c.swap(0, 2);
        }
    }
    if f.premultiplied != 0 {
        Image::premultiplied(w, h, data)
    } else {
        Image::rgba(w, h, data)
    }
}

fn color(c: bamboo_native_color) -> Color {
    Color([c.r, c.g, c.b, c.a].map(|n| if n.is_finite() { n.clamp(0., 1.) } else { 0. }))
}
unsafe fn primitives(f: &bamboo_native_frame, out: &mut Canvas) -> Result<()> {
    if f.primitive_count == 0 {
        return Ok(());
    }
    ensure!(
        f.primitive_count <= BAMBOO_NATIVE_MAX_PRIMITIVES && !f.primitives.is_null(),
        "bad primitive list"
    );
    // SAFETY: the frame lease keeps the validated pointer array alive.
    let items = unsafe { std::slice::from_raw_parts(f.primitives, f.primitive_count as usize) };
    let mut budget = 16 * 1024 * 1024usize;
    for p in items {
        ensure!(
            p.struct_size >= size::<bamboo_native_primitive>(),
            "short primitive"
        );
        ensure!(
            [
                p.x,
                p.y,
                p.w,
                p.h,
                p.radius,
                p.cx,
                p.cy,
                p.rx,
                p.ry,
                p.x0,
                p.y0,
                p.x1,
                p.y1,
                p.stroke_width,
                p.opacity,
                p.font_size,
                p.clip_x,
                p.clip_y,
                p.clip_w,
                p.clip_h
            ]
            .iter()
            .all(|v| v.is_finite()),
            "invalid primitive geometry"
        );
        let fill = if p.has_fill != 0 {
            color(p.fill)
        } else {
            Color::TRANSPARENT
        };
        let stroke = if p.has_stroke != 0 {
            color(p.stroke)
        } else {
            Color::TRANSPARENT
        };
        let w = if p.has_stroke == 0 {
            0.
        } else {
            p.stroke_width.max(0.)
        };
        out.save();
        out.opacity(p.opacity);
        if p.has_clip != 0 {
            out.clip(Rect::new(p.clip_x, p.clip_y, p.clip_w, p.clip_h));
        }
        match p.kind {
            BAMBOO_NATIVE_PRIMITIVE_RECT | BAMBOO_NATIVE_PRIMITIVE_ROUND_RECT => {
                let r = if p.kind == BAMBOO_NATIVE_PRIMITIVE_RECT {
                    0.
                } else {
                    p.radius
                };
                out.box_style(Rect::new(p.x, p.y, p.w, p.h), [r; 4], fill, stroke, w);
            }
            BAMBOO_NATIVE_PRIMITIVE_ELLIPSE => out.shape(
                Rect::new(p.cx - p.rx, p.cy - p.ry, 2. * p.rx, 2. * p.ry),
                Shape::Ellipse,
                fill,
                stroke,
                w,
            ),
            BAMBOO_NATIVE_PRIMITIVE_LINE => out.line(vec2(p.x0, p.y0), vec2(p.x1, p.y1), w, stroke),
            BAMBOO_NATIVE_PRIMITIVE_POLYGON | BAMBOO_NATIVE_PRIMITIVE_POLYLINE => {
                ensure!(
                    p.point_count >= 2
                        && p.point_count <= BAMBOO_NATIVE_MAX_POINTS_PER_PRIMITIVE
                        && !p.points.is_null(),
                    "invalid point list"
                );
                budget = budget
                    .checked_sub(8 * p.point_count as usize)
                    .context("primitive frame too large")?;
                let raw = unsafe { std::slice::from_raw_parts(p.points, p.point_count as usize) };
                let mut points = raw.iter().map(|pt| vec2(pt.x, pt.y)).collect::<Vec<_>>();
                ensure!(points.iter().all(|p| p.is_finite()), "invalid point");
                if p.has_fill != 0 && points.len() > 2 {
                    out.polygon(&points, fill);
                }
                if p.closed != 0 || p.kind == BAMBOO_NATIVE_PRIMITIVE_POLYGON {
                    points.push(points[0]);
                }
                if w > 0. {
                    out.polyline(&points, w, stroke);
                }
            }
            BAMBOO_NATIVE_PRIMITIVE_TEXT => {
                if p.text_length != 0 {
                    ensure!(
                        p.text_length <= BAMBOO_NATIVE_MAX_TEXT_BYTES && !p.text.is_null(),
                        "invalid primitive text"
                    );
                    budget = budget
                        .checked_sub(p.text_length as usize)
                        .context("primitive frame too large")?;
                    let bytes = unsafe {
                        std::slice::from_raw_parts(p.text.cast(), p.text_length as usize)
                    };
                    let label = std::str::from_utf8(bytes)?;
                    let mut style = TextStyle::new(p.font_size.clamp(1., 1024.), fill);
                    style.align = match p.text_align {
                        1 => TextAlign::Center,
                        2 => TextAlign::Right,
                        _ => TextAlign::Left,
                    };
                    if p.bold != 0 {
                        style.weight = 700;
                    }
                    let rect = Rect::new(
                        p.x,
                        p.y,
                        if p.w > 0. { p.w } else { f32::from(u16::MAX) },
                        if p.h > 0. { p.h } else { style.height() },
                    );
                    out.text(rect, Text::styled(label, style), fill);
                }
            }
            _ => bail!("unsupported primitive {}", p.kind),
        }
        out.restore();
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_before_copying() -> Result<()> {
        let src = [0, 80, 230, 255, 0, 0, 0, 0, 0, 255, 0, 128];
        let mut f = bamboo_native_frame {
            pixels: src.as_ptr(),
            pixel_height: 2,
            pixel_width: 1,
            pixel_format: 1,
            bytes_per_row: 8,
            ..Default::default()
        };
        assert_eq!(
            unsafe { pixels(&f) }?.pixels(),
            [230, 80, 0, 255, 0, 128, 0, 128]
        );
        f.bytes_per_row = 1;
        assert!(unsafe { pixels(&f) }.is_err());
        f.pixel_width = u32::MAX;
        assert!(unsafe { pixels(&f) }.is_err());
        f.primitive_count = u32::MAX;
        assert!(unsafe { primitives(&f, &mut Canvas::new()) }.is_err());
        Ok(())
    }
}
