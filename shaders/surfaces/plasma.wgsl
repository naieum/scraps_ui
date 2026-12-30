// A turbulent field traced with several families of contour lines.
@fragment fn fs_main(v: Varyings) -> @location(0) vec4f {
    let a=u.params[5];
    let b=u.params[6];
    let m=u.pointer_smooth;
    let t=u.time*a.x*.52;
    var pos=(v.uv-.5)*aspect()*a.y*2.1;
    pos-=.65*m.z*(m.xy-.5);
    pos=rotate(pos,a.z*(length(pos)*.72+sin(t)*.25));
    for(var k=1.;k<=4.;k+=1.){
        pos+=vec2f(sin(pos.y*k*2.+t),cos(pos.x*k-t))*.33*a.w/k;
    }
    let z=sin(pos.x*3.+t)-cos(pos.y*3.-t)+.4*cos(6.*pos.x+3.*pos.y);
    let width=.02+.11*b.x;
    let band=exp(-abs(z)/width);
    let filaments=pow(.5+.5*cos(z*15.),8.)*.22;
    let tint=mix(u.params[0].rgb,u.params[1].rgb,.5+.5*sin(pos.x+pos.y-t));
    var col=tint*(.14+.3*exp(-abs(z))+(band*.62+filaments)*b.y);
    col+=vec3f(.36)*b.y*band*band+(hash(v.position.xy)-.5)*b.z;
    return vec4f(col,1.);
}
