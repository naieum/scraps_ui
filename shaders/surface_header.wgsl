struct SurfaceUniforms {
    resolution: vec2f, rect_size: vec2f,
    time: f32, scale: f32, pointer: vec2f,
    colors: array<vec4f,4>, params: array<vec4f,16>,
    pointer_smooth: vec4f, pointer_vel: vec4f, event: vec4f,
    event_state: vec4f, drag: vec4f, timing: vec4f,
}
@group(0) @binding(0) var<uniform> u: SurfaceUniforms;
@group(0) @binding(1) var surface_tex: texture_2d<f32>;
@group(0) @binding(2) var surface_sampler: sampler;
struct Varyings { @builtin(position) position: vec4f, @location(0) uv: vec2f }
@vertex fn vs_main(@builtin(vertex_index) i: u32) -> Varyings {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Varyings(vec4f(uv * vec2f(2., -2.) + vec2f(-1., 1.), 0., 1.), uv);
}

fn rotate(p: vec2f, a: f32) -> vec2f {
    return mat2x2f(cos(a),sin(a),-sin(a),cos(a))*p;
}
fn hash(p: vec2f) -> f32 {
    var q = fract(vec3f(p, p.y)*vec3f(.1127, .1651, .1197));
    q += dot(q,q.zxy+17.12);
    return fract((q.x+q.y)*q.z);
}
fn noise(p: vec2f) -> f32 {
    let q=floor(p);
    let f=smoothstep(vec2f(0.),vec2f(1.),fract(p));
    return mix(mix(hash(q),hash(q+vec2f(1.,0.)),f.x),
               mix(hash(q+vec2f(0.,1.)),hash(q+vec2f(1.)),f.x),f.y);
}
fn aspect() -> vec2f { return u.resolution / u.resolution.y; }

