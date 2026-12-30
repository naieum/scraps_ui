// Thin luminous sheets with long vertical streaks and a wandering horizon.
fn palette(t: f32) -> vec3f {
    if (u.params[6].w<1.5){return u.params[0].rgb;}
    let n=clamp(u.params[6].w,2.,5.)-1.;
    let index=clamp(t,0.,.99999)*n;
    let first=u32(floor(index));
    let f=fract(index);
    let k=mix(smoothstep(.16,.84,f),f,u.params[5].w);
    return mix(u.params[first].rgb,u.params[first+1u].rgb,k);
}
@fragment fn fs_main(v: Varyings) -> @location(0) vec4f {
    let t=u.time*u.params[5].x;
    let s=u.params[6];
    var p=(v.uv-.5)*aspect();
    let m=u.pointer_smooth;
    p.y*=1.-2.*u.params[7].y;
    p.x*=u.params[7].x;
    p.y+=.12*m.z*exp(-4.*pow(abs(p.x-(m.x-.5)*aspect().x),2.))*(.5-m.y);
    var light=vec3f(.016,.024,.072)*(1.+p.y);
    for(var i=0.; i<3.;i+=1.){
        if(i>=s.z){break;}
        let x=p.x+i*4.;
        let drift=x*.86+.09*t;
        let wind=noise(vec2f(drift*1.3, i*6.-.16*t))-.5;
        let ridges=noise(vec2f(drift*6.+3.*wind,t*.15))-.5;
        let altitude=.14*sin(2.2*x+i+.4*t)+.21*wind+.04*ridges;
        let y=p.y+(.5-u.params[5].z)-altitude*u.params[5].y+(i-.6)*.17;
        let column=noise(vec2f(drift*64.+wind*8.,1.8*y+t*.2));
        let plume=exp(-abs(y)*mix(5.,28.,smoothstep(-.04,.07,y)));
        let crest=exp(-abs(y)*55.);
        let color=palette(.5+.49*sin(x*2.+.35*t+i+wind));
        light+=(plume*(.35+.31*column+.24*ridges)+.27*crest)*(color+.05)*(s.x+.25)*(.88-i*.12);
    }
    let grain=(hash(v.position.xy)-.5)*.014;
    let tone=light*s.y*(.48+.52*u.timing.z)+grain;
    return vec4f(mix(tone,.76+tone*.42,u.params[7].z),1.);
}
