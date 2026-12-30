@group(0) @binding(3) var ripples: texture_2d<f32>;
// Shift a small FIFO on each impulse, keeping the previous wavefronts alive.
@fragment fn simulate(v: Varyings) -> @location(0) vec4f {
    let j=i32(v.position.x);
    let dt=u.timing.y;
    let alarm=fract(u.timing.x/u.params[6].x)<dt/u.params[6].x;
    let automatic=(alarm || u.timing.x==0.) && u.params[6].z>0.;
    let contact=u.event.z*u.params[6].w;
    let impulse=contact>0. || (u.event.w==5. && u.drag.z>0.);
    var src=j;
    if(impulse||automatic){
        if(j==0){
            let at=select(vec2f(.5),u.event.xy,impulse);
            return vec4f(at,0.,select(.7,max(.27,contact),impulse));
        }
        src-=1;
    }
    let old=textureLoad(ripples,vec2i(src,0),0);
    return vec4f(old.xy,min(12.,old.z+dt*u.params[6].y*u.params[7].w),old.w);
}
@fragment fn fs_main(v: Varyings) -> @location(0) vec4f {
    let a=u.params[5];let c=u.params[7];
    var q=(v.uv-.5)*u.rect_size;
    q/=1.+c.y*(v.uv.y-.5)*2.;
    var h=0.;
    var offset=vec2f(0.);
    for(var i=0;i<12;i+=1){
        let r=textureLoad(ripples,vec2i(i,0),0);
        let d=(v.uv-r.xy)*aspect();
        let l=length(d);
        let x=l-r.z*.42;
        let wave=cos(34.*x)*exp(-42.*x*x-.62*r.z)*r.w;
        h+=abs(wave);
        offset+=wave*d/max(l,.001);
    }
    q+=offset*12.*c.z;
    let dist=abs(fract(q/a.x+.5)-.5)*a.x;
    var sdf=min(dist.x,dist.y)-.5*a.y;
    if(c.x>.5){sdf=length(dist)-a.y*1.6;}
    if(c.x>1.5){sdf=max(min(dist.x,dist.y)-.5*a.y,max(dist.x,dist.y)-a.y*3.);}
    let line=1.-smoothstep(-.62,.62,sdf);
    let fade=1.-a.w*smoothstep(.22,.7,length(v.uv-.5));
    let tint=mix(u.params[2].rgb,u.params[0].rgb,min(1.,h+.3));
    return vec4f(u.params[1].rgb+tint*fade*(line*(.37+.65*h)+(.22*h+.27*exp(-abs(sdf)*.44))*a.z),1.);
}
