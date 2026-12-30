// An iridescent clear coat with two virtual strip lights and a brushed base.
@fragment fn fs_main(in:VSOut) -> @location(0) vec4f {
    let obj=objects[in.object_index];
    let v=normalize(scene.camera_pos.xyz-in.world_pos);
    let n=normalize(in.world_normal);
    let r=reflect(-v,n);
    let roll=0.27*sin(in.world_pos.y*2.1)+r.x;
    let facing=clamp(dot(v,n),0.,1.);
    let edge=pow(1.-facing,2.7);
    let top=normalize(vec3f(.33,1.,.25));
    let light=max(dot(n,top),0.);
    let tone=vec3f(.16,.23,.64);
    let warmth=clamp(.45+.42*r.y+.36*r.z-.23*r.x,0.,1.);
    let iridescent=mix(tone,obj.color.rgb,warmth)+.24*edge*vec3f(.35,.88,.93);
    let band=exp(-abs(r.y+.15*roll-.62)*5.6);
    let window=exp(-abs(roll-.27*r.y+.52)*27.)*smoothstep(-.4,.9,r.z);
    let reflection=pow(max(0.,dot(r,normalize(vec3f(-.52,.5,.54)))),36.);
    let fill=fs_lit(in).rgb;
    let base=iridescent*(.48+.33*light+band*.32)+.26*fill;
    let shine=vec3f(1.,.94,.83)*(.65*reflection+.82*window+.23*band);
    let rim=edge*mix(vec3f(.44,.31,.84),vec3f(.38,.86,.98),clamp(.5+.7*r.x,0.,1.));
    return vec4f(mix(base,fill,.22)+shine*(1.12-obj.params.y)+rim*.76,1.);
}
