// Node-local filters. All source and destination pixels use premultiplied alpha.
struct Uniforms {
    size:vec2f, texel:vec2f, time:f32, scale:f32, pad:vec2f, params:array<vec4f,8>,
}
@group(0) @binding(0) var<uniform> u:Uniforms;
@group(0) @binding(1) var src:texture_2d<f32>;
@group(0) @binding(2) var smp:sampler;
@group(0) @binding(3) var original:texture_2d<f32>;
struct Varying { @builtin(position) position:vec4f, @location(0) uv:vec2f }
@vertex fn vs_main(@builtin(vertex_index) id:u32)->Varying{
    let uv=array<vec2f,3>(vec2f(0.,0.),vec2f(2.,0.),vec2f(0.,2.))[id];
    return Varying(vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.),uv);
}
fn sample_color(p:vec2f)->vec4f{return textureSampleLevel(src,smp,p,0.);}
fn blur(p:vec2f,axis:vec2f)->vec4f{
    let r=u.params[0].x*u.scale;
    let dx=axis*u.texel*max(1.,r/7.);
    let sigma=max(r*0.48/max(1.,r/7.),0.001);
    var out=sample_color(p);
    var weight=1.;
    for(var i=1;i<=8;i++){
        let w=exp(-0.5*f32(i*i)/(sigma*sigma));
        let off=dx*f32(i);
        out+=(sample_color(p-off)+sample_color(p+off))*w;
        weight+=2.*w;
    }
    return out/weight;
}
@fragment fn fs_x(v:Varying)->@location(0) vec4f{return blur(v.uv,vec2f(1.,0.));}
@fragment fn fs_y(v:Varying)->@location(0) vec4f{
    let masked=mix(u.params[0].y,u.params[0].z,v.uv.y);
    return mix(textureSampleLevel(original,smp,v.uv,0.),blur(v.uv,vec2f(0.,1.)),masked);
}
fn luma(c:vec3f)->f32{return dot(c,vec3f(0.2126,0.7152,0.0722));}
@fragment fn fs_color(v:Varying)->@location(0) vec4f{
    let px=sample_color(v.uv);
    let options=u.params[0]; // brightness, contrast, saturation, angle
    let tint=u.params[1];
    let misc=u.params[2]; // invert, sepia, opacity
    var c=px.rgb/max(px.a,0.0001);
    c=(c-0.5)*options.y+0.5;
    c=mix(vec3f(luma(c)),c,options.z)*options.x;
    let axis=vec3f(0.57735027);
    let angle=options.w;
    c=c*cos(angle)+cross(axis,c)*sin(angle)+axis*dot(axis,c)*(1.-cos(angle));
    c=mix(c,vec3f(1.)-c,misc.x);
    let sepia=vec3f(dot(c,vec3f(.393,.769,.189)),dot(c,vec3f(.349,.686,.168)),dot(c,vec3f(.272,.534,.131)));
    c=mix(c,sepia,misc.y);
    c=mix(c,tint.rgb,tint.a);
    let a=px.a*misc.z;
    return vec4f(clamp(c,vec3f(0.),vec3f(1.))*a,a);
}
@fragment fn fs_glass(v:Varying)->@location(0) vec4f{
    let p=v.uv*2.-1.;
    let opts=u.params[0]; // refraction, magnification, dispersion, curvature
    let tint=u.params[1];
    let light=u.params[2];
    let power=pow(abs(p),vec2f(max(0.1,opts.w)));
    let edge_opts=u.params[3]; // bevel, fresnel, light strength, reflection
    let pointer=u.params[4];   // shadow, local pointer uv, cursor light
    let normal=p*power*(1.+0.18*edge_opts.x);
    let q=0.5+p*(0.5/(1.+max(-0.9,opts.y)))-normal*opts.x*0.085;
    let d=normal*opts.z*0.038;
    let base=sample_color(q);
    let split=vec3f(sample_color(q+d).r,base.g,sample_color(q-d).b);
    let delta=pointer.yz-v.uv;
    let cursor=pointer.w*exp(-dot(delta,delta)*6.);
    let direction=mix(vec2f(cos(light.y),sin(light.y)),delta/max(length(delta),0.001),cursor);
    let spec=dot(normal,direction);
    let edge=smoothstep(0.55,1.,max(power.x,power.y));
    var rgb=mix(vec3f(luma(split)),split,light.z);
    let fresnel=pow(edge,2.5)*edge_opts.y;
    let reflected=sample_color(1.-clamp(q,vec2f(0.),vec2f(1.))).rgb;
    rgb=mix(rgb,reflected,clamp(edge_opts.w*edge*0.17,0.,0.65));
    rgb=mix(rgb,tint.rgb,tint.a)+light.x*edge*(0.06+0.24*max(0.,spec)*edge_opts.z);
    rgb+=0.08*fresnel+0.09*cursor+0.045*edge_opts.x*edge;
    rgb-=pointer.x*max(0.,-spec)*edge*0.15;
    return vec4f(clamp(rgb,vec3f(0.),vec3f(1.))*light.w,light.w);
}
@fragment fn fs_grain(v:Varying)->@location(0) vec4f{
    let p=u.params[0];let uv=floor(v.uv*u.size/max(0.5,p.y));
    var noise=fract(vec3f(uv,floor(p.z*u.time*24.))*vec3f(0.1031,0.11369,0.13787));
    noise+=dot(noise,noise.yzx+19.19);
    let n=fract((noise.x+noise.y)*noise.z)-0.5;
    let bayer=fract(dot(uv,vec2f(0.5,0.75)))-0.375;
    let px=sample_color(v.uv);
    return vec4f(clamp(px.rgb+px.a*p.x*mix(n,bayer,p.w),vec3f(0.),vec3f(px.a)),px.a);
}
@fragment fn fs_beam(v:Varying)->@location(0) vec4f{
    let px=sample_color(v.uv);
    let cfg=u.params[0];
    let half_size=u.size*0.5;
    let p=(v.uv-0.5)*u.size;
    let r=clamp(u.params[3].x*u.scale,0.,min(half_size.x,half_size.y));
    let q=abs(p)-half_size+r;
    let dist=abs(length(max(q,vec2f(0.)))+min(max(q.x,q.y),0.)-r);
    let angle=atan2(p.y,p.x)-u.time*cfg.y*6.283185-cfg.z;
    let weight=pow(clamp(0.5+0.5*cos(angle),0.,1.),1./max(cfg.w,0.01));
    let band=1.-smoothstep(cfg.x*u.scale-.6,cfg.x*u.scale+.6,dist);
    let glow=exp(-dist/max(0.1,u.params[3].y*u.scale))*u.params[3].z;
    let color=mix(u.params[1],u.params[2],0.5+0.5*sin(angle));
    let a=clamp((band+glow)*color.a*mix(1.,weight,u.params[3].w),0.,1.);
    return vec4f(color.rgb,1.)*a+px*(1.-a);
}
