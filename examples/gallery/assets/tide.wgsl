// A set of pleated translucent ribbons, evaluated in polar coordinates.
@fragment fn fs_main(v:Varyings) -> @location(0) vec4f {
    let a=u.params[0].rgb;
    let b=u.params[1].rgb;
    let c=u.params[2].rgb;
    let data=u.params[3];
    let mode=u.params[4].x;
    let cursor=(u.pointer_smooth.xy-.5)*u.pointer_smooth.z*data.w;
    let t=u.time*.41;
    let wobble=sin(t*.91);
    let p=rotate((v.uv-vec2f(.5,.469))*aspect()-.052*cursor,-.34)*2.78*max(1.,1./aspect().x);
    let r=length(p);
    let phi=atan2(p.y,p.x+.000001);
    let field=vec2f(p.x-.25*p.y,p.y+.15*p.x);
    let night=vec3f(.022,.035,.065);
    var col=night+.084*c*exp(-1.7*length(field+vec2f(-.65,.35)));
    col+=.052*b*exp(-1.5*length(field-vec2f(-.84,.34)));
    let fibers=16.+data.y*72.;
    let wave=sin(phi*(3.+mode)+t*.84);
    let bend=sin(phi*2.-t*.48);
    let seed=phi+.27*sin(3.*phi+.7*t)+.45*data.x*wave;
    let radial=r-.088*bend-.034*wave;
    let warp=dot(cursor,vec2f(cos(phi),sin(phi)))*.4;
    let twist=data.x*2.1;
    let broad=select(.64,.53,mode>1.5);
    // Ordered translucent sheets, each woven from a narrow family of isolines.
    for (var i=0;i<6;i++){
        let f=f32(i)/5.;
        let phase=.69*f32(i)+t*.35;
        let angle=phi+warp+.12*sin(seed*2.+phase)+.10*twist*cos(seed*3.+t);
        let petals=(2.+mode)*angle+t*.47+phase;
        let over=cos(petals+phase*.4);
        let dip=sin(3.*angle-1.4*phase+.6*twist);
        let ridge=broad+.163*sin(petals)+.082*twist*dip+.046*cos(angle*5.-phase)+.035*wobble;
        let thick=.045+.28*(.5+.5*cos(angle*3.-phase+twist))+.06*f;
        let d=radial-ridge;
        let x=d/thick;
        let side=clamp(.5+.5*x,0.,1.);
        let edge=1.-smoothstep(.965,1.,abs(x));
        let veil=.5+.5*cos(3.1415926*clamp(x,-1.,1.));
        let part=angle+.85*f+.35*sin(petals+1.)+1.4*side;
        let cool=.5+.5*cos(part+.6*t);
        let hot=pow(max(0.,cos(part-.94+t*.6)),4.);
        let dye=mix(mix(c,b,cool),a,hot);
        let across=acos(clamp(x,-.99999,.99999))*.31831;
        let thread=fibers*across+3.*sin(petals)+f*12.;
        let aa=clamp(fwidth(thread)*.88,.03,1.);
        let fiber=mix(1.-smoothstep(.05,.13+aa*.46,abs(fract(thread)-.5)),.22,smoothstep(.28,.9,aa));
        let folds=.5+.5*cos(12.*across-3.*phase+dip);
        let shade=.54+.46*sin(petals+.75*twist+1.7*across);
        let silk=(.065+.3*shade)*(.6+.4*folds)+.58*fiber;
        let glint=pow(max(0.,1.-abs(x-.84)),5.)*(.32+.52*shade);
        let rim=exp(-abs(abs(d)-thick)*124.)*(.19+.72*shade);
        let volume=(.12+.36*veil)*edge;
        let alpha=clamp(volume+rim*.3+glint*.25,.0,1.);
        let color=dye*(.27+.47*shade+silk)+vec3f(.94,.99,1.)*(.06*silk+glint*.61);
        col=mix(col,color,alpha)+dye*rim*.53;
        col+=dye*exp(-abs(d)*7.)*.026;
    }
    let grain=hash(v.position.xy)-.5;
    col+=grain*.056*data.z;
    col*=1.-.48*smoothstep(.38,.57,abs(v.uv.y-.45));
    return vec4f(col,1.);
}
