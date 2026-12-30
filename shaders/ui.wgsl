// Instanced, analytic UI. Premultiplied sRGB is stored in an unorm target.
struct Instance {
    model: mat4x4f,
    rect: vec4f,
    clip: vec4f,
    radii: vec4f,
    color: vec4f,
    border: vec4f,
    props: vec4f,  // kind, alpha, inside stroke width, quad outset
    details: vec4f,
    uv: vec4f,
    indices: vec4f, // gradient, rounded clip chain, local softness, border gradient
    viewport: vec4f,
}
@group(0) @binding(0) var<storage,read> instances: array<Instance>;
@group(0) @binding(1) var<storage,read> extra: array<vec4f>;
@group(1) @binding(0) var source: texture_2d<f32>;
@group(1) @binding(1) var tex_sampler: sampler;

struct Varying {
    @builtin(position) position: vec4f,
    @location(0) local: vec2f,
    @location(1) @interpolate(linear) screen: vec2f,
    @location(2) @interpolate(flat) id: u32,
}
@vertex fn vs_main(@builtin(vertex_index) v:u32,@builtin(instance_index) id:u32)->Varying {
    let i=instances[id];
    let corner=array<vec2f,6>(vec2f(0,0),vec2f(1,0),vec2f(0,1),vec2f(0,1),vec2f(1,0),vec2f(1,1))[v];
    let p=i.rect.xy-i.props.w+(i.rect.zw+2.*i.props.w)*corner;
    let world=i.model*vec4f(p,0.,1.);
    let s=(world.xy-i.viewport.xy*world.w)/i.viewport.zw;
    var o:Varying;
    o.position=vec4f(2.*s.x-world.w,world.w-2.*s.y,0.,world.w);
    o.local=p;
    o.screen=world.xy/world.w;
    o.id=id;
    return o;
}
fn box_distance(p:vec2f,h:vec2f,radii:vec4f)->f32 {
    let rr=select(radii.xy,radii.wz,p.y>0.);
    let r=clamp(select(rr.x,rr.y,p.x>0.),0.,min(h.x,h.y));
    let q=abs(p)-h+r;
    return length(max(q,vec2f(0.))) + min(max(q.x,q.y),0.) - r;
}
fn segment(p:vec2f,a:vec2f,b:vec2f)->f32 {
    let ab=b-a;
    return length(p-a-ab*clamp(dot(p-a,ab)/max(dot(ab,ab),1e-8),0.,1.));
}
fn polygon(p:vec2f,idx:u32,n:u32)->f32 {
    var d=1e10;
    var sign=1.;
    var a=extra[idx+n-1u].xy;
    for(var j=0u;j<n;j++){
        let b=extra[idx+j].xy;
        d=min(d,segment(p,a,b));
        let side=(p.x-a.x)*(b.y-a.y)-(p.y-a.y)*(b.x-a.x);
        if ((a.y>p.y)!=(b.y>p.y)) && ((side<0.)==(b.y>a.y)) { sign=-sign; }
        a=b;
    }
    return d*sign;
}
fn arc(p:vec2f,r:f32,a:f32,sweep:f32,thick:f32)->f32 {
    let t=sweep*0.5;
    let mid=a+t;
    let u=vec2f(cos(mid),sin(mid));
    let q=vec2f(dot(p,u),abs(dot(p,vec2f(-u.y,u.x))));
    let end=vec2f(cos(abs(t)),sin(abs(t)));
    let cap=length(q-r*end);
    let ring=abs(length(p)-r);
    return select(cap,ring,abs(t)>=3.14159265 || end.x*q.y<=end.y*q.x)-thick*0.5;
}
fn paint(idx:u32,p:vec2f)->vec4f{
    let info=extra[idx];
    let axis=extra[idx+1u];
    let delta=p-axis.xy;
    let t=select(dot(delta,axis.zw),length(delta*axis.zw),info.y>0.);
    let n=u32(info.x);
    var prev=extra[idx+2u];
    var c=extra[idx+3u];
    for(var k=1u;k<n;k++){
        let j=idx+2u+k*2u;
        let stop=extra[j];
        let next=extra[j+1u];
        let f=clamp((t-prev.x)/max(stop.x-prev.x,0.00001),0.,1.);
        c=mix(c,next,f);
        prev=stop;
    }
    return c;
}
fn premul(c:vec4f)->vec4f{return vec4f(c.rgb*c.a,c.a);}
fn coverage(d:f32,pixel:f32)->f32{return clamp(0.5-d/max(pixel,0.00001),0.,1.);}
@fragment fn fs_main(v:Varying)->@location(0) vec4f {
    let i=instances[v.id];
    let xy=v.screen;
    let local=v.local-i.rect.xy;
    let h=i.rect.zw*0.5;
    let p=local-h;
    let kind=u32(i.props.x);
    let pixel=max(length(dpdx(v.local)),length(dpdy(v.local)));
    let screen_pixel=max(length(dpdx(xy)),length(dpdy(xy)));
    if any(xy<i.clip.xy) || any(xy>=i.clip.xy+i.clip.zw) { discard; }
    var alpha=i.props.y;
    var mask=i.indices.y;
    while mask>=0. {
        let j=u32(mask);
        let r=extra[j];
        let q=mat3x3f(extra[j+2u].xyz,extra[j+3u].xyz,extra[j+4u].xyz)*vec3f(xy,1.);
        let pt=q.xy/q.z;
        let p0=pt-r.xy-r.zw*0.5;
        let k=extra[j+3u].w;
        var d=box_distance(p0,r.zw*0.5,extra[j+1u]);
        if k>=3. { d=polygon(pt,j+5u,u32(k)); }
        if k<0. { d=(length(p0*2./r.zw)-1.)*0.5*min(r.z,r.w); }
        alpha*=coverage(d,screen_pixel);
        mask=extra[j+2u].w;
    }
    var fill=i.color;
    if i.indices.x>=0. {fill=paint(u32(i.indices.x),v.local);}
    if kind==11u {
        let dist=box_distance(p,h,i.radii);
        let phi=atan2(p.y/max(h.y,0.01),p.x/max(h.x,0.01))-i.details.x;
        let f=fract(phi/6.283185307+0.5)-0.5;
        let span=0.5*i.uv.x;
        let spread=max(span*i.details.w,0.0001);
        let weight=1.-smoothstep(span-spread,span,abs(f));
        let light=mix(fill,i.border,clamp(0.5+f/i.uv.x,0.,1.));
        let band=coverage(abs(dist+0.5*i.props.z)-0.5*i.props.z,pixel);
        let glow=i.details.z*exp(-2.*abs(dist)/max(i.details.y,0.0001));
        return premul(light)*(clamp(band+glow,0.,1.)*weight*alpha);
    }
    if kind>=5u && kind!=7u {
        let uv=i.uv.xy+(local/i.rect.zw)*i.uv.zw;
        let px=textureSampleLevel(source,tex_sampler,uv,0.);
        if kind==6u {return premul(fill)*(px.a*alpha);}
        if kind==8u {return px*alpha;}
        let d=box_distance(p,h,i.radii);
        alpha*=coverage(d,pixel);
        if kind==9u {return premul(px)*alpha;}
        if kind==10u {return premul(fill)*(px.a*alpha);}
        return px*alpha;
    }
    var d=0.;
    switch kind {
        case 1u: {
            let k=length(p/h);
            d=k*(k-1.)/max(length(p/(h*h)),0.000001);
            if k<0.00001{d=-min(h.x,h.y);}
        }
        case 2u: {d=segment(v.local,i.details.xy,i.details.zw)-i.props.z*0.5;}
        case 3u: {d=polygon(v.local,u32(i.details.x),u32(i.details.y));}
        case 4u: {d=arc(p,h.x-0.5*i.details.z,i.details.x,i.details.y,i.details.z);}
        case 7u: {
            let sd=box_distance(p,h,i.radii);
            let blur=max(i.details.x*0.5,pixel*0.5);
            let f=0.5-0.5*sign(sd)*(1.-exp(-abs(sd/blur)*(0.75+abs(sd/blur)*0.32)));
            return premul(fill)*(f*alpha);
        }
        default: {d=box_distance(p,h,i.radii);}
    }
    let aa=max(pixel,i.indices.z);
    let outer=coverage(d,aa);
    if i.props.z>0. && kind!=2u {
        let inner=coverage(d+i.props.z,aa);
        var stroke=i.border;
        if i.indices.w>=0. {stroke=paint(u32(i.indices.w),v.local);}
        return (premul(fill)*inner+premul(stroke)*(outer-inner))*alpha;
    }
    return premul(fill)*(outer*alpha);
}
