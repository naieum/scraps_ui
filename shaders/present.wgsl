@group(0) @binding(0) var src:texture_2d<f32>;
@group(0) @binding(1) var smp:sampler;
struct Varying {@builtin(position) pos:vec4f, @location(0) uv:vec2f}
@vertex fn vs_main(@builtin(vertex_index) id:u32)->Varying{
    let uv=array<vec2f,3>(vec2f(0.,0.),vec2f(2.,0.),vec2f(0.,2.))[id];
    return Varying(vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.),uv);
}
@fragment fn fs_main(v:Varying)->@location(0) vec4f {return textureSample(src,smp,v.uv);}
@fragment fn fs_srgb(v:Varying)->@location(0) vec4f {
    let px=textureSample(src,smp,v.uv);
    return vec4f(select(pow((px.rgb+0.055)/1.055,vec3f(2.4)),px.rgb/12.92,px.rgb<=vec3f(0.04045)),px.a);
}
// Hardware blending on sRGB attachments is linear. Decode the unassociated
// color first, then premultiply in linear space for the over operation.
@fragment fn fs_overlay_srgb(v:Varying)->@location(0) vec4f {
    let px=textureSample(src,smp,v.uv);
    let rgb=clamp(px.rgb/max(px.a,1e-7),vec3f(0.),vec3f(1.));
    let linear=select(pow((rgb+0.055)/1.055,vec3f(2.4)),rgb/12.92,rgb<=vec3f(0.04045));
    return vec4f(linear*px.a,px.a);
}
