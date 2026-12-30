@group(0) @binding(3) var memory: texture_2d<f32>;
@fragment fn simulate(v: Varyings) -> @location(0) vec4f {
    let prev=textureLoad(memory,vec2i(0),0);
    let dt=u.timing.y;
    let thrust=min(3.,prev.x*exp(-dt*2.)+u.event.z*u.params[6].w);
    return vec4f(thrust,fract(prev.y+dt*(thrust*.42+.04*u.params[5].y)),0.,1.);
}
@fragment fn fs_main(v: Varyings) -> @location(0) vec4f {
    let a=u.params[5];
    let b=u.params[6];
    let c=u.params[7];
    let t=u.time*a.x;
    let state=textureLoad(memory,vec2i(0),0);
    let d=(v.uv-u.pointer_smooth.xy)*aspect();
    var p=(v.uv-b.yz)*aspect();
    p-=d*(.027/(.045+dot(d,d)))*u.pointer_smooth.z*c.x;
    p=rotate(p,.025*t+radians(c.w));
    let arm=sin(atan2(p.y,p.x+.000001)*2.+8.*length(p)+.09*t);
    let nebula=noise(p*5.+arm*.2)*(.55+.44*arm)*exp(-2.*length(p));
    var col=vec3f(.019,.022,.068)+u.params[0].rgb*nebula*.34;
    let layers=u32(b.x);
    for(var i=0u;i<layers;i+=1u){
        let z=fract(f32(i)/b.x+state.y);
        let scale=(5.+21.*(1.-z))*a.w;
        let q=p*scale+f32(i)*31.;
        let id=floor(q);
        let seed=hash(id);
        let diff=fract(q)-.22-.56*vec2f(hash(id+1.),hash(id+2.));
        let size=.006+.02*seed*seed;
        let dist=length(diff)/size;
        let color=mix(u.params[0].rgb,u.params[1].rgb,.5+.5*sin(seed*73.+radians(c.z)));
        let shine=exp(-dist*1.34)+a.z*exp(-dist*.21);
        let twinkle=1.+.38*sin(t*3.+seed*167.)*c.y;
        let falloff=sin(z*3.14159)*twinkle*(1.+state.x);
        col+=mix(color,vec3f(1.),.42)*shine*falloff*1.7;
    }
    return vec4f(col,1.);
}
