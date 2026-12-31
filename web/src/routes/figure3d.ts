// People. Ready-made bodies and heads (tools/people.mjs), dressed by the shader, on a skeleton that walks.
import { BoxGeometry, BufferAttribute, BufferGeometry, Color, Group, Matrix4, Mesh, Quaternion, Euler, type ShaderMaterial, Sphere, Vector3, Vector4 } from 'three';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import { matter } from './light3d';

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

// ---- The ready-made parts ----
export type Cast = {bodies:BufferGeometry[];heads:BufferGeometry[]};
export async function cast():Promise<Cast>{
  const r=await fetch('/people.bin');if(!r.ok)throw new Error();
  const b=await r.arrayBuffer(), [bodies,heads]=new Uint32Array(b,0,2), all:BufferGeometry[]=[];
  for(let k=0,at=8;k<bodies+heads;k++){
    const [n,tris]=new Uint32Array(b,at,2), g=new BufferGeometry();at+=8;
    g.setAttribute('position',new BufferAttribute(new Int16Array(b,at,n*4),4));at+=n*8;
    g.setAttribute('normal',new BufferAttribute(new Int8Array(b,at,n*4),4,true));at+=n*4;
    g.setAttribute('joint',new BufferAttribute(new Uint8Array(b,at,n*4),4));at+=n*4;
    g.setIndex(new BufferAttribute(new Uint16Array(b,at,tris),1));at+=tris*2+(tris%2?2:0);
    // Wherever they swing, they are inside this.
    g.boundingSphere=new Sphere(new Vector3(0,.95,0),1.15);
    all.push(g);
  }
  return {bodies:all.slice(0,bodies),heads:all.slice(bodies)};
}

// ---- The skeleton. The same joints as in tools/people.mjs, in the same order ----
const JOINTS:[string,number,number,number,number][]=[['hips',0,.95,0,-1],['spine',0,1.1,.005,0],['chest',0,1.26,.01,1],['neck',0,1.455,.015,2],['head',0,1.55,.008,3],
  ['armL',-.172,1.395,.008,2],['foreL',-.262,1.125,.018,5],['handL',-.338,.885,-.012,6],['armR',.172,1.395,.008,2],['foreR',.262,1.125,.018,8],['handR',.338,.885,-.012,9],
  ['legL',-.088,.9,0,0],['shinL',-.098,.485,-.008,11],['footL',-.102,.085,.012,12],['legR',.088,.9,0,0],['shinR',.098,.485,-.008,14],['footR',.102,.085,.012,15]];
const local=new Matrix4(), quat=new Quaternion(), euler=new Euler(), one=new Vector3(1,1,1), at=new Vector3();

const SKIN=['#d9a07c','#b27a54','#7a4b32','#4d2f22','#e0ad8b','#c48a63'], HAIR=['#17100d','#3a2216','#8d6230','#6b2417','#101014','#7f7a72','#b98f4e'], EYES=['#3b2314','#274a63','#4c5a2e','#2a1a10'];
const TOPS=['#275c60','#7d2723','#2b3f70','#8a6a20','#3b5a35','#5a3269','#5e5b55','#17181f','#a04f2a','#b8b2a4'], WITH=['#c9a04a','#cfc8b8','#a8332c','#3b7f86','#d0713a','#17181f'], LEGS=['#28344c','#1a1b21','#4d463a','#3b4a66','#33363d'];
/** Which heads go with which bodies: the first six and the last are men, the rest women. */
const MEN=[0,1,2,3], WOMEN=[4,5], HIS=[0,1,2,3,4,5,9], HERS=[6,7,8,4];
export type Mood = {/** Walking, and how far along. */going:boolean;step:number;now:number;/** Where to look, in the room. */eyes?:Vector3;carry:boolean;reach:number;still:boolean};
export type Figure = {body:Group;hand:Group;pose:(m:Mood)=>void;ready:(c:Cast)=>void;free:()=>void};

export function figure(id:number,staff=false):Figure{
  const mix=(by:number)=>{let h=(id+1)*374761393+by*668265263;h=(h^h>>>13)*1274126177;return ((h^h>>>16)>>>0)/4294967296}, pick=<T,>(a:T[],by:number)=>a[Math.floor(mix(by)*a.length)];
  const her=mix(1)<.46, build=staff?(her?4:mix(2)<.3?3:0):pick(her?WOMEN:MEN,2), crown=pick(her?HERS:HIS,3), grey=mix(4)<.14;
  const tone=Math.floor(mix(5)*SKIN.length), colours=[SKIN[tone],grey?'#8c8881':pick(HAIR,6),staff?'#c97a1c':pick(TOPS,7),build===5?pick(['#4a2331','#26262e','#3d4a30','#6b5a3f'],8):pick(LEGS,8),pick(['#d8d3c8','#1b1a1e','#5b3a26','#8a2a2a'],9),build===2?pick(['#d8d3c6','#23242b','#8a2f2a'],10):pick(WITH,10),tone===2||tone===3?'#2a1a10':pick(EYES,11)];
  const kind=staff?6:build===2||build===1?mix(12)<.4&&build===1?5:0:Math.floor(mix(12)*6);
  const skin=matter({person:true});
  const bones=JOINTS.map(()=>new Matrix4()), gaze=new Vector3();
  Object.assign(skin.uniforms,{bones:{value:bones},dye:{value:colours.map(c=>new Color(c))},wear:{value:new Vector4(mix(13)*50,kind,her?1:0,her?0:mix(14)<.5?1:.2)},gaze:{value:gaze}});
  const body=new Group(), hand=new Group();body.add(hand);hand.matrixAutoUpdate=false;
  const tall=(her?.945:1)+mix(15)*.055;body.scale.set(tall*(her?.94:1),tall,tall);
  const turnTo={yaw:0,pitch:0}, offset=mix(16)*9;let last=0, blink=2+mix(17)*3;
  const set=(k:number,x:number,y:number,z:number,lift=0)=>{
    const [,jx,jy,jz,up]=JOINTS[k], m=bones[k];
    m.compose(at.set(jx,jy+lift,jz),quat.setFromEuler(euler.set(x,y,z,'YXZ')),one);m.multiply(local.makeTranslation(-jx,-jy,-jz));
    if(up>=0)m.premultiply(bones[up]);
  };
  function pose(m:Mood){
    const t=m.now/1000+offset, dt=Math.min(.1,Math.max(0,t-last));last=t;
    const s=m.step, on=m.going?1:0, a=Math.sin(s), calm=m.still?0:1, breath=Math.sin(t*1.5)*calm, sway=Math.sin(t*.42)*calm*(1-on);
    // Look at whoever is near, first with the eyes, then with the head.
    let wantYaw=Math.sin(t*.31)*.35*(1-on)*calm, wantPitch=Math.sin(t*.23+2)*.1*calm;
    if(m.eyes){
      at.copy(m.eyes);body.worldToLocal(at);const d=Math.hypot(at.x,at.z), y=Math.atan2(-at.x,-at.z);
      if(Math.abs(y)<1.25&&d<4.5){wantYaw=y;wantPitch=Math.atan2(at.y-1.62,d)}
    }
    turnTo.yaw+=(wantYaw-turnTo.yaw)*Math.min(1,dt*4);turnTo.pitch+=(wantPitch-turnTo.pitch)*Math.min(1,dt*4);
    const yaw=Math.max(-1,Math.min(1,turnTo.yaw)), up=Math.max(-.4,Math.min(.4,turnTo.pitch));
    gaze.x=Math.max(-1,Math.min(1,-(wantYaw-yaw*.8)*2.2));gaze.y=Math.max(-1,Math.min(1,(wantPitch-up*.8)*2));
    blink-=dt;if(blink<-.13)blink=2+Math.random()*4;gaze.z=m.still?0:blink<0?1-Math.abs(blink+.065)/.065:0;
    set(0,0,on*a*.09,sway*.028,on*(-.012+.017*Math.cos(s*2))-Math.abs(sway)*.006);
    set(1,-.02-on*.035,-on*a*.06,-sway*.035);set(2,-.01+breath*.007,-on*a*.11+yaw*.1,-sway*.012);
    set(3,.02,yaw*.3,0,-.02);set(4,up*.85,yaw*.52,-sway*.03);
    for(const side of [-1,1]){
      const L=side<0, w=L?a:-a, c=(L?1:-1)*Math.cos(s), k=L?5:8, q=L?11:14;
      // The hand on the other side goes forward with the foot.
      const carry=!L&&m.carry, reach=L?0:m.reach;
      const lift=carry?.42:reach*1.55-w*.3*on+.03*breath, bend=carry?1.25:.2+on*(.28+.16*-w)+reach*.35;
      set(k,lift,side*(carry?.25:0),-side*(.225-.03*reach+.02*on));set(k+1,bend,carry?.35:0,-side*.05);set(k+2,carry?-.12:.05,side*.1,0);
      const thigh=on*(.05+w*.46), knee=-on*(.1+.92*Math.max(0,c)**1.4)-(1-on)*.02;
      set(q,thigh,side*-.04*(1-on),sway*-.028);set(q+1,knee,0,0);set(q+2,-(thigh+knee)*(c>0?.35:.8)-on*.12*Math.max(0,-c)*Math.max(0,-w),0,0);
    }
    hand.matrix.copy(bones[10]).multiply(local.makeTranslation(JOINTS[10][1]-.01,JOINTS[10][2]-.12,JOINTS[10][3]-.03));hand.matrixWorldNeedsUpdate=true;
  }
  return {body,hand,pose,ready(c){for(const g of [c.bodies[build],c.heads[crown]]){const m=new Mesh(g,skin);m.raycast=()=>{};body.add(m)}},free(){skin.dispose()}};
}
/** What a finger hits, since nobody's sleeve is worth aiming at. */
export const outline=()=>new BoxGeometry(.52,1.78,.42).translate(0,.89,0);
