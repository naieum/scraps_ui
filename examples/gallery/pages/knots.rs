use super::*;
use glam::{Vec3, vec3};
use scraps_ui::scene3d::{
    Camera, Light, Material, Mesh, SceneObject, SceneSurface, Transform, Vertex,
};
use std::{f32::consts::TAU, sync::Arc};

fn path(t: f32) -> Vec3 {
    vec3(
        (t.sin() + 2. * (2. * t).sin()) * 0.44,
        (2. * (2. * t).cos() - t.cos()) * 0.44,
        -(3. * t).sin() * 0.52,
    )
}
fn knot() -> Mesh {
    const LONG: u32 = 360;
    const RING: u32 = 48;
    let mut mesh = Mesh::default();
    for i in 0..=LONG {
        let u = i as f32 / LONG as f32;
        let t = u * TAU;
        let tangent = (path(t + 0.001) - path(t - 0.001)).normalize();
        let right = tangent.cross(Vec3::Z).normalize();
        let up = right.cross(tangent);
        for j in 0..=RING {
            let v = j as f32 / RING as f32;
            let (s, c) = (v * TAU).sin_cos();
            let n = right * c + up * s;
            let p = path(t) + n * 0.314;
            mesh.vertices.push(Vertex::new(p, n, vec2(u, v)));
            if i < LONG && j < RING {
                let a = i * (RING + 1) + j;
                let b = a + RING + 1;
                mesh.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
            }
        }
    }
    mesh
}
fn model(id: &str) -> SceneObject {
    let mut obj = SceneObject::default();
    match id {
        "Trefoil" => {
            obj.geometry = Some(Arc::new(knot()));
        }
        "Helix" => {
            obj.mesh = "sphere".into();
            for i in 0..208 {
                let phase = i as f32 / 208. * TAU;
                let (s, c) = (phase * 13.).sin_cos();
                for sign in [-1., 1.] {
                    let p = vec3(phase.cos(), phase.sin(), 0.) * (1.2 + sign * s * 0.31)
                        + Vec3::Z * (c * 0.31 * sign);
                    obj.instances.push(Transform {
                        position: p,
                        scale: Vec3::splat(0.075),
                        ..Default::default()
                    });
                }
            }
        }
        "Lattice" => {
            for x in -3i32..=3 {
                for y in -3i32..=3 {
                    for z in -3i32..=3 {
                        if x * x + y * y + z * z > 12 {
                            continue;
                        }
                        obj.instances.push(Transform {
                            position: vec3(x as f32, y as f32, z as f32) * 0.43,
                            scale: Vec3::splat(0.279),
                            rotation: vec3(y as f32 * 0.23, x as f32 * 0.23, 0.),
                        });
                    }
                }
            }
        }
        _ => {
            obj.mesh = "sphere".into();
            obj.scale = Vec3::splat(1.3);
        }
    }
    obj
}
fn slider_row(t: Theme, name: &str, value: Signal<f32>, a: f32, b: f32, step: f32) -> Element {
    let show = value.clone();
    col()
        .gap(4.)
        .child(
            row()
                .items_center()
                .child(label(name, 14., t.fg))
                .child(spacer())
                .child(label("", 13., t.primary).mono().bind(move |e| {
                    e.text.as_mut().unwrap().value = format!("{:.2}", show.get()).into()
                })),
        )
        .child(
            slider(value, a, b, step)
                .key(format!("param/{name}"))
                .label(name)
                .full_width()
                .h(22.),
        )
}
pub fn scene(ui: &Ui) -> Element {
    let t = ui.theme();
    let mesh = ui.signal("mesh", "Trefoil".to_owned());
    let material = ui.signal("material", "Iridescent".to_owned());
    let on = ui.signal("spin", true);
    let zoom = ui.signal("zoom", 1f32);
    let rough = ui.signal("rough", 0.25f32);
    let tone = ui.signal("tone", 24f32);
    let rotation = ui.signal("rotation", vec2(0., -0.16));
    let name = mesh.get();
    let surface = ui
        .state
        .get_or_init(format!("model/{name}"), || {
            let scene = Scene3D {
                camera: Camera {
                    position: vec3(0., 0., 5.16),
                    ..Default::default()
                },
                lights: vec![
                    Light {
                        direction: vec3(-0.35, -1., -0.7),
                        intensity: 1.07,
                        ..Default::default()
                    },
                    Light {
                        kind: "point".into(),
                        position: vec3(1.75, 0.56, -1.58),
                        intensity: 1.45,
                        color: rgb(0x83dcff),
                        ..Default::default()
                    },
                    Light {
                        direction: vec3(0.54, 0.79, 1.),
                        color: rgb(0xdc9aff),
                        intensity: 0.9,
                        ..Default::default()
                    },
                ],
                objects: vec![model(&name)],
                ..Default::default()
            };
            Rc::new(SceneSurface::new(scene))
        })
        .peek();
    let object_count = surface.scene.borrow().objects[0].instances.len().max(1);
    let (run, angle, distance, base, mat, finish) = (
        on.clone(),
        rotation.clone(),
        zoom.clone(),
        tone.clone(),
        rough.clone(),
        material.get(),
    );
    let input = rotation.clone();
    let wheel = zoom.clone();
    let turn = ui.signal("orbit", 0f32);
    let reset_turn = turn.clone();
    let panel = ui.signal("scene/panel", false);
    let small = compact(ui);
    let tiny = ui.size.x < 420. || ui.size.y < 320.;
    let pane = div()
        .tag("scene3d")
        .flex_1()
        .key("viewport3d")
        .clip()
        .rounded(16.)
        .border(1., rgb(0x283345))
        .bg(Brush::radial(rgb(0x283657), rgb(0x080e1c)))
        .cursor(Cursor::Grab)
        .paint(move |c| {
            let r = c.bounds;
            let y = r.h * 0.868;
            c.canvas.ellipse(
                Rect::new(r.w * 0.17, y - r.h * 0.055, r.w * 0.66, r.h * 0.11),
                Brush::radial(rgba(0x050613, 132), Color::TRANSPARENT),
            );
            let pos = angle.get();

            if run.get() && !c.interaction.pressed {
                c.animate(60.);
                turn.update(|a| *a = (*a + c.dt * 0.27) % TAU);
            }
            let mut scene = surface.scene.borrow_mut();
            scene.camera.position.z = 5.16 / distance.get();
            let object = &mut scene.objects[0];
            object.rotation = vec3(pos.y, pos.x + turn.peek(), 0.17);
            let custom = finish == "Iridescent";
            object.material = Material {
                kind: if custom {
                    "custom"
                } else if finish == "Unlit" {
                    "unlit"
                } else {
                    "lit"
                }
                .into(),
                fragment_wgsl: if custom {
                    include_str!("../assets/ceramic.wgsl").into()
                } else {
                    String::new()
                },
                color: Color::hsv(base.get(), 0.58, 0.98),
                roughness: mat.get(),
                metallic: if finish == "Chrome" { 0.68 } else { 0.09 },
                ..Default::default()
            };
            drop(scene);
            surface.invalidate();
            c.canvas.surface(c.id(), r, surface.clone(), [0.; 4]);
        })
        .on_event(move |c, event| match event {
            Event::Drag { delta, .. } => {
                input.update(|p| *p += vec2(delta.x, delta.y) * 0.009);
                c.stop();
            }
            Event::Wheel(d) => {
                wheel.update(|k| *k = (*k - d.y * 0.0025).clamp(0.65, 1.4));
                c.stop();
            }
            _ => {}
        })
        .child(
            col()
                .absolute()
                .left(if tiny { 14. } else { 24. })
                .top(if tiny { 14. } else { 22. })
                .gap(5.)
                .pointer_events(false)
                .child(title(&name, if tiny { 18. } else { 24. }, Color::WHITE))
                .child_if(!tiny, || {
                    label(
                        if object_count > 1 {
                            format!("{object_count} instances")
                        } else if name == "Trefoil" {
                            "34,560 triangles".to_owned()
                        } else {
                            "UV sphere".to_owned()
                        },
                        13.,
                        rgb(0xa6b4d0),
                    )
                }),
        )
        .child_if(small, || {
            let open = panel.clone();
            small_button(t, "sliders", "Scene settings")
                .absolute()
                .top(14.)
                .right(14.)
                .bg(t.surface)
                .key("scene/settings")
                .on_click(move |_| open.set(true))
        })
        .child_if(!tiny, || {
            label("Drag to rotate   ·   Scroll to zoom", 13., rgb(0xa6b4d0))
                .absolute()
                .bottom(23.)
                .left(24.)
                .pointer_events(false)
        });
    let reset = (
        rotation,
        zoom.clone(),
        tone.clone(),
        rough.clone(),
        mesh.clone(),
        material.clone(),
        on.clone(),
    );
    let reset_button = small_button(t, "reset", "Reset view")
        .key("reset3d")
        .on_click(move |_| {
            reset_turn.set(0.);
            reset.0.set(vec2(0., -0.16));
            reset.1.set(1.);
            reset.2.set(24.);
            reset.3.set(0.25);
            reset.4.set("Trefoil".into());
            reset.5.set("Iridescent".into());
            reset.6.set(true);
        });
    let field = |key: &str, title: &str, signal, items: [&str; 4]| {
        col()
            .gap(9.)
            .child(caption(t, title))
            .child(select(signal, items).full_width().key(key))
    };
    let tools = col()
        .shrink(0.)
        .gap(20.)
        .p(if ui.size.x < 320. { 9. } else { 23. })
        .child(
            row()
                .items_center()
                .child_if(small, || {
                    let close = panel.clone();
                    small_button(t, "prev", "Back to scene")
                        .key("scene/back")
                        .mr(8.)
                        .on_click(move |_| close.set(false))
                })
                .child(title(
                    if ui.size.x < 320. {
                        "Settings"
                    } else {
                        "Scene settings"
                    },
                    if ui.size.x < 320. { 15. } else { 19. },
                    t.fg,
                ))
                .child(spacer())
                .child(reset_button),
        )
        .child(field(
            "mesh",
            "Mesh",
            mesh,
            ["Trefoil", "Helix", "Lattice", "Sphere"],
        ))
        .child(field(
            "material",
            "Material",
            material,
            ["Iridescent", "Ceramic", "Chrome", "Unlit"],
        ))
        .child(separator(t))
        .child(slider_row(t, "Hue", tone, 0., 360., 1.))
        .child(slider_row(t, "Roughness", rough, 0., 1., 0.01))
        .child(slider_row(t, "Zoom", zoom, 0.65, 1.4, 0.01))
        .child(separator(t))
        .child(
            row()
                .items_center()
                .child(label("Auto rotate", 14., t.fg))
                .child(spacer())
                .child(switch(on).key("spin")),
        );
    if small {
        return if panel.get() {
            card(t).child(col().scroll_y().flex_1().child(tools))
        } else {
            col().child(pane)
        };
    }
    row().gap(20.).child(pane).child(
        card(t)
            .w(302.)
            .shrink(0.)
            .child(col().scroll_y().flex_1().child(tools)),
    )
}
