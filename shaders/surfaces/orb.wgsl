@group(0) @binding(3) var memory: texture_2d<f32>;
// x and y are displacement and momentum of a breathing sphere.
@fragment fn simulate(v: Varyings) -> @location(0) vec4f {
    let old=textureLoad(memory,vec2i(0),0);
    let dt=min(.05,u.timing.y);
    let energy=old.y-48.*dt*old.x+u.event.z*2.3*u.params[6].w;
    let speed=energy*exp(-4.4*dt);
    return vec4f(old.x+speed*dt,speed,mix(old.z,u.pointer_smooth.z,dt*8.),1.);
}
@fragment fn fs_main(v: Varyings) -> @location(0) vec4f {
    let m=textureLoad(memory,vec2i(0),0);
    let a=u.params[5];
    let b=u.params[6];
    let t=u.time*a.x;
    let off=(u.pointer_smooth.xy-.5)*m.z;
    let p=((v.uv-.5)*aspect()-.13*off)*2.64/a.y;
    let angle=atan2(p.y,p.x+.000001)+t*.72;
    let wave=.052*sin(angle*3.+t*1.7)+.029*cos(angle*6.-t);
    let r=length(p)-wave*b.x-.2*m.x;
    let d=abs(r-.94);
    let arc=pow(.5+.5*cos(2.*angle+.5*sin(t)),3.);
    let palette=mix(u.params[0].rgb,u.params[1].rgb,.5+.5*cos(angle));
    let edge=exp(-d*24.)*(.48+.8*arc);
    let shell=exp(-d*5.)*.72+exp(-d*54.)*.62;
    let bulge=sqrt(max(0.,1.-r*r));
    let lens=vec2f(p.x,p.y-.48*bulge);
    let glint=pow(max(0.,1.-length(lens+vec2f(.34,.28)-off*.4)),8.);
    let surface_tint=u.params[2].rgb*(.06+bulge*.5);
    let halo=(.21*a.w)*exp(-d*3.)*(.6+m.x);
    var color=surface_tint+palette*(shell*(.36+arc*.44)+halo)*a.z;
    color+=vec3f(.82,.92,1.)*(glint*.7+edge*.7)*b.y;
    color+=palette*b.z*exp(-abs(r-.72-wave-.1*arc)*36.)*.43;
    return vec4f(color,1.);
}
