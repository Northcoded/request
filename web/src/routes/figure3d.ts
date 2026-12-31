// People. Each is a few smooth shapes in one mesh, with arms and legs that swing.
import { BoxGeometry, BufferAttribute, type BufferGeometry, CapsuleGeometry, Color, CylinderGeometry, Group, LatheGeometry, Mesh, type ShaderMaterial, SphereGeometry, Vector2 } from 'three';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';

const ink=new Color();
/** One colour for a whole shape, so that shapes can share a mesh. */
export function dyed(g:BufferGeometry,color:string,shade=1){
  const n=g.attributes.position.count, c=new Float32Array(n*3), s=new Float32Array(n).fill(shade);
  ink.set(color);
  for(let k=0;k<n;k++){c[k*3]=ink.r;c[k*3+1]=ink.g;c[k*3+2]=ink.b}
  g.setAttribute('color',new BufferAttribute(c,3));g.setAttribute('shade',new BufferAttribute(s,1));
  return g;
}
export const fused=(all:BufferGeometry[])=>{const g=mergeGeometries(all.map(a=>a.index?a.toNonIndexed():a));for(const a of all)a.dispose();return g};

const SKIN=['#e2b08c','#b57a52','#7d4e33','#523324','#d99d78'], HAIR=['#1f1410','#4d2c18','#a3752f','#7d2a20','#15151b','#8b857c'];
const TOPS=['#2f6f73','#8a2f2a','#34477f','#9b7a2a','#47663a','#6b3f78','#77736b','#23252e','#b5613a'], LEGS=['#26314d','#25252b','#5a4d3c','#38424d'];
export type Figure = {body:Group;legs:Mesh[];arms:Mesh[];geometry:BufferGeometry[]};

export function figure(id:number,skinned:ShaderMaterial,staff=false):Figure{
  const pick=(from:string[],by:number)=>from[(id*by+Math.floor(id/from.length)+7*by)%from.length];
  const skin=pick(SKIN,2), hair=pick(HAIR,5), top=staff?'#e0912c':pick(TOPS,4), leg=pick(LEGS,3), slim=.93+id%5*.035, long=id%3===1, cap=!staff&&id%7===2, hood=!staff&&id%4===3;
  const body=new Group(), geometry:BufferGeometry[]=[];
  const add=(g:BufferGeometry,x=0,y=0,z=0)=>{geometry.push(g);const m=new Mesh(g,skinned);m.position.set(x,y,z);body.add(m);return m};
  const outline=([[0,.83],[.135,.835],[.15,.9],[.145,1],[.16,1.14],[.185,1.28],[.178,1.37],[.12,1.43],[.05,1.46]] as const).map(p=>new Vector2(p[0],p[1]));
  const chest=new LatheGeometry(outline,18);chest.scale(slim,1,.66);
  const parts=[dyed(chest,top),dyed(new CylinderGeometry(.045,.055,.12,10).translate(0,1.48,.004),skin,.8),
    dyed(new SphereGeometry(.105,18,14).scale(.88,1.14,1).translate(0,1.605,0),skin),dyed(new SphereGeometry(.016,8,6).translate(0,1.59,-.108),skin),
    ...[-1,1].map(s=>dyed(new SphereGeometry(.0105,6,6).translate(s*.036,1.622,-.0985),'#0c0a0c')),...[-1,1].map(s=>dyed(new SphereGeometry(.02,6,6).scale(.5,1,1).translate(s*.094,1.6,0),skin)),
    dyed(new SphereGeometry(.113,18,12,0,6.3,0,long?2.15:1.62).scale(.92,1.12,1.02).rotateX(long?.5:.34).translate(0,1.615,.012),hair,.9)];
  if(long)parts.push(dyed(new CapsuleGeometry(.07,.12,4,10).scale(1.02,1,.42).translate(0,1.53,.07),hair,.85));
  if(cap)parts.push(dyed(new SphereGeometry(.118,16,8,0,6.3,0,1.4).scale(.93,1,1.03).translate(0,1.645,.004),'#8a2f2a'),dyed(new BoxGeometry(.13,.012,.09).rotateX(.12).translate(0,1.665,-.15),'#6d231f'));
  if(hood)parts.push(dyed(new SphereGeometry(.1,14,10).scale(1.25,.62,.8).translate(0,1.43,.07),top,.75));
  // A name tag on the staff.
  if(staff)parts.push(dyed(new BoxGeometry(.075,.035,.01).translate(-.075,1.27,-.121),'#f3efe6'),dyed(new BoxGeometry(.012,.4,.012).translate(0,1.2,-.118),'#9a5f16'));
  add(fused(parts));
  const legs=[-1,1].map(s=>add(fused([dyed(new CapsuleGeometry(.072,.62,4,10).scale(slim,1,1).translate(0,-.38,0),leg),dyed(new BoxGeometry(.095,.07,.23).translate(0,-.825,-.04),id%2?'#e6e1d6':'#17151a')]),s*.078*slim,.87,0));
  const arms=[-1,1].map(s=>{const m=add(fused([dyed(new CapsuleGeometry(.047,.22,4,8).translate(0,-.12,0),top),dyed(new CapsuleGeometry(.036,.2,4,8).translate(0,-.36,0),id%2?top:skin),dyed(new SphereGeometry(.043,10,8).scale(.8,1.2,1).translate(0,-.525,0),skin)]),s*.2*slim,1.36,0);m.rotation.z=s*.09;return m});
  body.scale.setScalar(.95+id*37%11*.011);
  return {body,legs,arms,geometry};
}
