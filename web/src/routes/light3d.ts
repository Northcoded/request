// How the store is lit. Fluorescent tubes, a few coloured lamps, and racks that throw soft shadows, worked out for
// every pixel by one small shader that everything in the room shares.
import { PERSON_PAINT, PERSON_VERTEX } from './person3d';
import { Color, DoubleSide, ShaderMaterial, Vector2, Vector3, Vector4, type Texture } from 'three';

const f=(n:number)=>n.toFixed(4);
export const HIGH=3.3, WIDE=10.4, DEEP=26, STANDS=26;
/** The two double racks: how far from the middle, how deep, how tall, and from where to where. */
export const RACK={x:1.56,half:.34,top:2.46,from:-9.95,to:5.2};
/** x, z, how bright, and half its length. */
export const TUBES:[number,number,number,number][]=[[0,3.2,1.15,.72],[0,-.6,1,.72],[0,-4.4,1,.72],[0,-8.2,.95,.72],[0,-11.6,.8,.72],[-3.4,1.6,.85,.72],[-3.4,-4.6,.8,.72],[3.4,1.6,.85,.72],[3.4,-4.6,.8,.72],[-2.7,8.4,1.05,.72],[2.9,8.8,1.1,.72],[0,11.2,.7,.72]];

const N=TUBES.length;
/** The same for every surface, so changing one changes them all. */
export const shared={
  tubes:{value:TUBES.map(t=>new Vector4(...t))},
  lamps:{value:[new Vector3(-1.1,2.75,5.9),new Vector3(1.1,2.75,5.9),new Vector3(4.9,2.4,11.2),new Vector3(-1.56,1.9,7.7)]},
  inks:{value:[new Color(),new Color(),new Color('#5a7dff').multiplyScalar(.5),new Color('#ffb24d').multiplyScalar(.6)]},
  tubeInk:{value:new Color('#dfeeff')},
  ambient:{value:new Color('#5a6480')},
  night:{value:new Color('#04050b')},
  /** What stands on the floor: left, right, back, front. */
  stands:{value:Array.from({length:STANDS},()=>new Vector4(99,99,99,99))},
};
const VERTEX=`
#ifdef PERSON
varying vec3 vRest;varying float vPart;attribute vec4 joint;uniform mat4 bones[17];
#endif
varying vec3 vP,vN,vC;varying vec2 vMap,vBox;varying float vShade;
#ifdef CELL
attribute vec2 cell;uniform vec2 cellSize;
#endif
#ifdef SHADE
attribute float shade;
#endif
void main(){
  vec4 p=vec4(position,1.);vec3 n=normal;
  #ifdef USE_INSTANCING
  p=instanceMatrix*p;n=mat3(instanceMatrix)*n;
  #endif
  #ifdef PERSON
${PERSON_VERTEX}
  #endif
  p=modelMatrix*p;n=mat3(modelMatrix)*n;
  vP=p.xyz;vN=n;vBox=uv;vMap=uv;vC=vec3(1.);vShade=1.;
  #ifdef CELL
  vMap=cell+uv*cellSize;
  #endif
  #ifdef USE_COLOR
  vC*=color;
  #endif
  #ifdef USE_INSTANCING_COLOR
  vC*=instanceColor;
  #endif
  #ifdef SHADE
  vShade=shade;
  #endif
  gl_Position=projectionMatrix*viewMatrix*p;
}`;
const FRAGMENT=`
varying vec3 vP,vN,vC;varying vec2 vMap,vBox;varying float vShade;
uniform vec4 tubes[${N}];uniform vec3 lamps[4],inks[4],tubeInk,ambient,night,tint;uniform float gloss,rough,power;
#ifdef PICTURE
uniform sampler2D picture;uniform vec2 repeat;
#endif
#ifdef MIRROR
uniform sampler2D mirror;uniform vec2 screen;uniform float wet;
#endif
// What gets past a rack, softer the higher it passes.
float past(vec3 p,vec3 l){
  float s=1.;
  for(int k=0;k<2;k++){
    float x=k==0?-${f(RACK.x)}:${f(RACK.x)}, d=l.x-p.x;
    if(abs(d)<.001)continue;
    float a=(x-p.x)/d;
    if(a<.02||a>.98)continue;
    vec3 q=mix(p,l,a);
    float along=smoothstep(${f(RACK.from-.15)},${f(RACK.from+.15)},q.z)*(1.-smoothstep(${f(RACK.to-.15)},${f(RACK.to+.15)},q.z));
    s*=1.-along*(1.-smoothstep(${f(RACK.top-.3)},${f(RACK.top+.4)},q.y));
  }
  return s;
}
#ifdef PERSON
varying vec3 vRest;varying float vPart;
#endif
float grain(vec2 p){return fract(sin(dot(p,vec2(12.9898,78.233)))*43758.5453);}
float fog(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(grain(i),grain(i+vec2(1,0)),f.x),mix(grain(i+vec2(0,1)),grain(i+vec2(1,1)),f.x),f.y);}
#ifdef MIRROR
uniform vec4 stands[${STANDS}];
#endif
#ifdef PERSON
${PERSON_PAINT}
#endif
void main(){
  vec3 base=vC*tint;float glossy=gloss,coarse=rough,wrap=.16,rim=0.;
  #ifdef PICTURE
  base*=texture2D(picture,vMap*repeat).rgb;
  #endif
  vec3 col;
  #ifdef LIT
  col=base*power;
  #else
  vec3 n=normalize(vN),v=normalize(cameraPosition-vP),r=reflect(-v,n);
  float shade=vShade;
  #ifdef PLASTER
  // Rolled paint, scuffed low down.
  {vec2 w=abs(n.x)>.5?vP.zy:vP.xy;float low=smoothstep(.9,.1,vP.y);base*=.93+.1*fog(w*3.)+.05*fog(w*90.);base*=1.-.3*low*fog(w*vec2(7.,2.5))*fog(w*31.);}
  #endif
  #ifdef WOOD
  {vec2 w=abs(n.y)>.5?vP.zx:vP.zy;float ring=fog(vec2(w.x*1.6,w.y*26.+3.*fog(w*vec2(2.,5.))));base*=.62+.62*ring+.16*fog(w*vec2(9.,260.));shade*=1.-.5*(1.-smoothstep(0.,.006,abs(fract(w.x/.8)-.5)*.8));}
  #endif
  #ifdef MIRROR
  // Things sit on the floor, not over it.
  for(int k=0;k<${STANDS};k++){vec4 s=stands[k];vec2 d=max(max(vec2(s.x,s.z)-vP.xz,vP.xz-vec2(s.y,s.w)),0.);shade*=1.-.62*exp(-length(d)*7.5);}
  #endif
  // Corners of the room get less of everything.
  {vec3 gap=vec3(${f(WIDE/2)}-abs(vP.x),min(vP.y,${f(HIGH)}-vP.y),${f(DEEP/2)}-abs(vP.z));vec3 dim=.34*exp(-max(gap,0.)*3.6)*(1.-abs(n));shade*=(1.-dim.x)*(1.-dim.y)*(1.-dim.z);}
  #ifdef PERSON
  paint(base,n,shade,glossy,coarse,wrap,rim);
  #endif
  #ifdef COVER
  // The board above throws a line of shadow over the top, and the neighbours dim the edges.
  shade*=(1.-.62*smoothstep(.72,1.02,vBox.y))*(.72+.28*smoothstep(0.,.1,min(vBox.x,1.-vBox.x)))*(.82+.18*smoothstep(0.,.08,vBox.y));
  #endif
  bool over=n.y<-.5&&vP.y>${f(HIGH-.12)};
  vec3 sum=ambient*(.72+.28*n.y)*1.15;
  #ifdef PERSON
  // The floor throws some light back up.
  sum+=tubeInk*.13*(.5-.5*n.y);
  #endif
  float hit=0.;
  float up=r.y>.02?(${f(HIGH-.06)}-vP.y)/r.y:0.;vec2 q=vP.xz+r.xz*up;float blur=.03+coarse*up;
  for(int i=0;i<${N};i++){
    vec4 t=tubes[i];
    vec3 l=vec3(t.x,${f(HIGH-.08)},clamp(vP.z,t.y-t.w,t.y+t.w)),d=l-vP;
    float r2=dot(d,d);
    if(r2<70.){
      vec3 dir=d*inversesqrt(r2);
      float e=t.z*max(0.,dot(n,dir)*(1.-wrap)+wrap)*max(dir.y,0.)/(r2+.5);
      // The ceiling is lit by the tube that hangs under it.
      if(over)e=t.z*.1*exp(-.85*length(d.xz));
      if(e>.003)sum+=tubeInk*e*(over?1.:past(vP,l))*7.4;
    }
    if(up>0.){vec2 a=max(abs(q-t.xy)-vec2(.1,t.w),0.);hit+=t.z*(1.-smoothstep(0.,blur,length(a)))/(1.+blur*blur*26.);}
  }
  for(int i=0;i<4;i++){
    vec3 d=lamps[i]-vP;float r2=dot(d,d);
    if(r2<49.){vec3 dir=d*inversesqrt(r2);sum+=inks[i]*(max(0.,dot(n,dir)*.75+.25)/(r2+.6))*(over?.55:2.3);}
  }
  col=base*sum*shade;
  float bend=pow(1.-max(dot(n,v),0.),5.),shine=(.045+.955*bend)*glossy;
  col+=rim*bend*ambient*base*2.4;
  #ifdef MIRROR
  // Old vinyl: clean enough to see the shelves in, never quite flat.
  vec2 at=gl_FragCoord.xy/screen,wave=(vec2(grain(floor(vP.xz*2.5)),grain(floor(vP.zx*2.5)+7.))-.5)*.006;
  vec3 seen=texture2D(mirror,at+wave,1.6).rgb*.6+texture2D(mirror,at+wave,3.6).rgb*.4;
  col=mix(col,seen,clamp((.16+.8*bend)*wet,0.,.9));
  #else
  col+=tubeInk*min(hit,1.6)*shine*2.4*shade;
  #endif
  #endif
  float far=length(cameraPosition-vP);
  col=mix(night,col,exp(-pow(far*.052,1.7)));
  gl_FragColor=vec4(col,1.);
  #include <tonemapping_fragment>
  #include <colorspace_fragment>
}`;
type Matter = {color?:string|Color;map?:Texture;gloss?:number;rough?:number;/** Shines by itself. */lit?:number;paint?:boolean;shade?:boolean;cell?:[number,number];cover?:boolean;person?:boolean;/** What it is made of, for a closer look. */of?:'plaster'|'wood';repeat?:[number,number];mirror?:boolean};
export function matter(o:Matter={}){
  return new ShaderMaterial({
    vertexShader:VERTEX,fragmentShader:FRAGMENT,vertexColors:!!o.paint,side:DoubleSide,
    defines:{...(o.map?{PICTURE:1}:{}),...(o.lit?{LIT:1}:{}),...(o.shade?{SHADE:1}:{}),...(o.cell?{CELL:1}:{}),...(o.cover?{COVER:1}:{}),...(o.person?{PERSON:1}:{}),...(o.of==='plaster'?{PLASTER:1}:o.of==='wood'?{WOOD:1}:{}),...(o.mirror?{MIRROR:1}:{})},
    uniforms:{...shared,tint:{value:new Color(o.color??'#fff')},gloss:{value:o.gloss??.4},rough:{value:o.rough??.09},power:{value:o.lit??1},
      ...(o.map?{picture:{value:o.map},repeat:{value:new Vector2(...(o.repeat??[1,1]))}}:{}),...(o.cell?{cellSize:{value:new Vector2(...o.cell)}}:{}),
      ...(o.mirror?{mirror:{value:null},screen:{value:new Vector2(1,1)},wet:{value:.5}}:{})},
  });
}
