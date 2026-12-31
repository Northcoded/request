// The Video Store as a room. Drawn with three.js and loaded only when someone walks in.
// It knows where things are and how they look. What they mean is up to whoever opens it.
import {
  ACESFilmicToneMapping, AdditiveBlending, BoxGeometry, BufferAttribute, BufferGeometry, CanvasTexture, Color, CylinderGeometry, HalfFloatType, InstancedBufferAttribute, InstancedMesh, LinearMipmapLinearFilter,
  Matrix4, Mesh, MeshBasicMaterial, type Object3D, PerspectiveCamera, PlaneGeometry, Points, PointsMaterial, Quaternion, Raycaster, RepeatWrapping, Scene, SphereGeometry, Group,
  Sprite, SpriteMaterial, SRGBColorSpace, type Texture, Vector2, Vector3, WebGLRenderer, WebGLRenderTarget,
} from 'three';
import { printable } from './shelfWindow';
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import { DEEP, HIGH, matter, RACK, shared, TUBES, WIDE } from './light3d';
import { lens } from './lens3d';
import { cast, dyed, figure, fused, outline, type Cast, type Figure } from './figure3d';

export type Stock = {id:string;title:string;year?:number;poster?:string};
export type Aisle = {name:string;items:Stock[]};
export type Target = {kind:'tape';n:number}|{kind:'aisle';n:number}|{kind:'guest';n:number}|{kind:'bin'}|{kind:'rewinder'}|{kind:'computer'}|{kind:'stand'}|{kind:'frame';n:number};
export type View = {x:number;z:number;yaw:number;pitch:number};
export type Look = {walls:string;carpet:string;sign:string;things:string[]};
/** Where somebody goes: a tape, the counter, the stand, or just somewhere. */
export type Where = {tape:number}|{till:number}|{stand:true}|{x:number;z:number;look?:number};

const EYE=1.6, COLS=12, ROWS=5, STEP=.297, PITCH=.452, BOX:[number,number,number]=[.268,.402,.055], UNIT=COLS*STEP+.1, FLOOR0=.17;
/** Which row fills up first: eye level, then the ones around it. */
const FIRST=[3,2,4,1,0], UNITS=[3.35,-.45,-4.25,-8.05], FACES=2;
const HUES=[330,22,265,190,350,45,155,290,210,8];
const WALLS:Record<string,[string,string]>={midnight:['#465683','#a83a3f'],berry:['#8f3470','#e08a2e'],teal:['#2a8285','#e6b04a'],mustard:['#a87a22','#5b2340'],forest:['#397250','#d9a441'],brick:['#a04331','#e7d3a8']};
const SIGNS:Record<string,[string,string]>={candy:['#ff3f9c','#ffae45'],ice:['#4fb4ff','#e8f4ff'],slime:['#63ff7a','#a06bff'],fire:['#ff3b2e','#ff9a2e']};
/** Shines: how wet the floor looks. */
const WET:Record<string,number>={checker:1,arcade:.06,stars:.06,waves:.08,plain:.05};
const ease=(t:number)=>t<.5?4*t*t*t:1-(-2*t+2)**3/2;

function sheet(w:number,h:number,draw:(c:CanvasRenderingContext2D)=>void){
  const canvas=document.createElement('canvas');
  canvas.width=w;canvas.height=h;draw(canvas.getContext('2d')!);
  const t=new CanvasTexture(canvas);
  t.colorSpace=SRGBColorSpace;t.anisotropy=4;
  return t;
}
/** Words as large as they fit, over a few lines. */
function words(c:CanvasRenderingContext2D,text:string,x:number,y:number,w:number,h:number,ink:string,most=4){
  const all=text.toUpperCase().split(/\s+/).filter(Boolean);
  for(let size=Math.min(h,w*.42);size>7;size-=2){
    c.font=`900 ${size}px Archivo, sans-serif`;
    const lines:string[]=[];
    for(const word of all){
      const last=lines[lines.length-1];
      if(last!==undefined&&c.measureText(last+' '+word).width<=w)lines[lines.length-1]=last+' '+word;else lines.push(word);
    }
    if(size>9&&(lines.length>most||lines.length*size*.92>h||lines.some(l=>c.measureText(l).width>w)))continue;
    c.fillStyle=ink;c.textAlign='left';c.textBaseline='top';
    lines.slice(0,most).forEach((l,n)=>c.fillText(l,x,y+n*size*.92,w));
    return;
  }
}
const seed=(s:string)=>{let n=7;for(const ch of s)n=(n*31+ch.charCodeAt(0))>>>0;return n};
/** A cover for a tape whose picture isn't there, or not yet. */
function printed(c:CanvasRenderingContext2D,i:Stock,x:number,y:number,w:number,h:number){
  const d=seed(i.title), hue=HUES[d%HUES.length];
  c.fillStyle=`hsl(${hue} 62% 20%)`;c.fillRect(x,y,w,h);
  c.fillStyle=`hsl(${(hue+38)%360} 88% 60%)`;
  if(d%3===0)c.fillRect(x,y+h*.62,w,h*.1);
  else if(d%3===1){c.beginPath();c.arc(x+w*.68,y+h*.72,w*.24,0,7);c.fill()}
  else for(let k=0;k<4;k++)c.fillRect(x+w*.1,y+h*(.62+k*.07),w*(.8-k*.17),h*.03);
  words(c,i.title,x+w*.08,y+h*.07,w*.84,h*.48,'#fff6ea');
}
/** The picture, cut to fill the box. */
function pasted(c:CanvasRenderingContext2D,img:HTMLImageElement,x:number,y:number,w:number,h:number){
  const k=Math.max(w/img.width,h/img.height), sw=w/k, sh=h/k;
  c.drawImage(img,(img.width-sw)/2,(img.height-sh)/2,sw,sh,x,y,w,h);
}

type Side = {aisle:number;x:number;z:number;/** Which way it faces, turning from the door. */turn:number;n:[number,number];right:[number,number];wall:boolean};
type Place = {at:Vector3;along:number};
type Slot = {aisle:number;at:Vector3;turn:Quaternion;side:Side;along:number;/** Every copy of it, and the number of the first. */stands:Place[];first:number};
type Guest = Figure&{id:number;path:[number,number][];leaving:boolean;look?:number;bubble?:Sprite;step:number;after?:()=>void;box?:Mesh;blob:Mesh;pace:number;nod:number;reach:number};

/** Little squares, speckles and everything else a floor is made of. */
function flooring(c:CanvasRenderingContext2D,kind:string){
  const S=1024;let n=5;const roll=()=>(n=(n*16807)%2147483647)/2147483647;
  if(kind==='checker'){
    for(let a=0;a<4;a++)for(let b=0;b<4;b++){
      const dark=(a+b)%2, v=roll()*7-3;
      c.fillStyle=dark?`rgb(${26+v},${27+v},${31+v})`:`rgb(${187+v},${180+v},${163+v})`;c.fillRect(a*256,b*256,256,256);
      for(let k=0;k<240;k++){c.fillStyle=dark?`rgba(150,150,160,${roll()*.16})`:`rgba(70,60,45,${roll()*.2})`;const r=1+roll()*3;c.fillRect(a*256+roll()*252,b*256+roll()*252,r,r)}
      c.strokeStyle='#0b0b0db0';c.lineWidth=3;c.strokeRect(a*256,b*256,256,256);
    }
    // Years of shoes.
    for(let k=0;k<46;k++){c.strokeStyle=`rgba(12,10,10,${.04+roll()*.09})`;c.lineWidth=2+roll()*7;c.beginPath();const x=roll()*S,y=roll()*S;c.moveTo(x,y);c.quadraticCurveTo(x+roll()*90-45,y+roll()*90-45,x+roll()*150-75,y+roll()*150-75);c.stroke()}
    return;
  }
  c.fillStyle={arcade:'#1a0d2b',stars:'#0c1030',waves:'#123c47',plain:'#6e1a22'}[kind]??'#6e1a22';c.fillRect(0,0,S,S);
  if(kind==='arcade')for(let k=0;k<150;k++){
    c.save();c.translate(roll()*S,roll()*S);c.rotate(roll()*6.3);c.strokeStyle=c.fillStyle=['#d23c8a','#d8902c','#2f9c96','#6350c4'][k%4];c.lineWidth=7;
    if(k%3===0){c.beginPath();c.moveTo(-20,13);c.lineTo(0,-19);c.lineTo(20,13);c.closePath();c.fill()}
    else if(k%3===1){c.beginPath();for(let q=0;q<5;q++)c.lineTo(-32+q*16,q%2?-10:10);c.stroke()}
    else{c.beginPath();c.arc(0,0,12,0,4.4);c.stroke()}
    c.restore();
  }
  if(kind==='stars')for(let k=0;k<220;k++){const x=roll()*S,y=roll()*S,r=k%9?2+roll()*3:9+roll()*9;c.fillStyle=k%5?'#cfd6ff':'#ffcf6b';c.beginPath();for(let q=0;q<8;q++){const a=q*Math.PI/4,d=q%2?r*.35:r;c.lineTo(x+Math.cos(a)*d,y+Math.sin(a)*d)}c.fill()}
  if(kind==='waves')for(let y=0;y<S;y+=64)for(const [d,ink] of [[0,'#2b8a86'],[22,'#d9793b']] as const){c.strokeStyle=ink;c.lineWidth=11;c.beginPath();for(let x=-20;x<=S+20;x+=8)c.lineTo(x,y+d+Math.sin(x/S*Math.PI*8)*13);c.stroke()}
  // Pile.
  for(let k=0;k<26000;k++){c.fillStyle=roll()<.5?'#ffffff0d':'#0000001f';c.fillRect(roll()*S,roll()*S,2,2)}
}

export function openStore(canvas:HTMLCanvasElement,aisles:Aisle[],on:{tap:(t:Target)=>void;moved?:()=>void},from?:View,still=false,name='Video Store',look0:Partial<Look>={}){
  const gl=new WebGLRenderer({canvas,antialias:false,powerPreference:'high-performance'});
  // Every pixel is worked out in full, so past a point more of them only cost battery.
  let sharp=2;gl.setPixelRatio(Math.min(devicePixelRatio,1.75));
  gl.toneMapping=ACESFilmicToneMapping;gl.toneMappingExposure=1.12;
  const scene=new Scene();scene.background=shared.night.value;
  const film=lens(gl);
  const eye=new PerspectiveCamera(70,1,.05,60);eye.layers.enable(1);
  const trash:{dispose:()=>void}[]=[];
  const keep=<T extends {dispose:()=>void}>(x:T)=>{trash.push(x);return x};
  const put3=(g:BufferGeometry,m:ConstructorParameters<typeof Mesh>[1],x=0,y=0,z=0,turn=0,into:Object3D=scene)=>{const mesh=new Mesh(keep(g),m);mesh.position.set(x,y,z);mesh.rotation.y=turn;into.add(mesh);return mesh};
  const look:Look={walls:'midnight',carpet:'checker',sign:'candy',things:[],...look0};

  // ---- The room ----
  // Everything that never moves goes into a few meshes.
  type Part = [w:number,h:number,d:number,x:number,y:number,z:number,color:string,shade?:number];
  const boxes=(all:Part[])=>fused(all.map(([w,h,d,x,y,z,color,shade])=>dyed(new BoxGeometry(w,h,d).translate(x,y,z),color,shade??1)));
  const dull=keep(matter({paint:true,shade:true,gloss:.35,rough:.4})), glossy=keep(matter({paint:true,shade:true,gloss:1.6,rough:.05}));
  const ceiling=keep(sheet(256,256,c=>{
    let n=3;const roll=()=>(n=(n*16807)%2147483647)/2147483647;
    c.fillStyle='#b9b6ae';c.fillRect(0,0,256,256);for(let k=0;k<1500;k++){c.fillStyle='#00000026';const r=1+roll()*2;c.fillRect(roll()*256,roll()*256,r,r)}
    c.strokeStyle='#77746c';c.lineWidth=7;c.strokeRect(0,0,256,256);
  }));
  ceiling.wrapS=ceiling.wrapT=RepeatWrapping;
  put3(new PlaneGeometry(WIDE,DEEP).rotateX(Math.PI/2),keep(matter({map:ceiling,repeat:[WIDE/.75,DEEP/.75],gloss:0})),0,HIGH);
  const wall=keep(matter({gloss:.16,rough:.5,of:'plaster'})), band=keep(matter({gloss:.5,rough:.2}));
  put3(fused([new PlaneGeometry(DEEP,HIGH).rotateY(Math.PI/2).translate(-WIDE/2,HIGH/2,0),new PlaneGeometry(DEEP,HIGH).rotateY(-Math.PI/2).translate(WIDE/2,HIGH/2,0),new PlaneGeometry(WIDE,HIGH).translate(0,HIGH/2,-DEEP/2)]),wall);
  put3(fused([new BoxGeometry(.03,.16,DEEP).translate(-WIDE/2+.02,2.72,0),new BoxGeometry(.03,.16,DEEP).translate(WIDE/2-.02,2.72,0),new BoxGeometry(WIDE,.16,.03).translate(0,2.72,-DEEP/2+.02)]),band);
  put3(boxes([[.03,.12,DEEP,-WIDE/2+.02,.06,0,'#14121a'],[.03,.12,DEEP,WIDE/2-.02,.06,0,'#14121a'],[WIDE,.12,.03,0,.06,-DEEP/2+.02,'#14121a']]),dull);
  const ground=keep(new WebGLRenderTarget(256,256,{type:HalfFloatType,generateMipmaps:true,minFilter:LinearMipmapLinearFilter}));
  const tiles=keep(sheet(1024,1024,c=>flooring(c,look.carpet)));tiles.wrapS=tiles.wrapT=RepeatWrapping;tiles.anisotropy=8;
  const vinyl=keep(matter({map:tiles,repeat:[WIDE/2.6,DEEP/2.6],mirror:true}));vinyl.uniforms.mirror.value=ground.texture;
  const floor=put3(new PlaneGeometry(WIDE,DEEP).rotateX(-Math.PI/2),vinyl);floor.layers.set(1);
  // The tubes, in their trays.
  const hum=keep(matter({color:'#eef6ff',lit:2.6}));
  put3(fused(TUBES.flatMap(([x,z,,w])=>[-.06,.06].map(s=>new CylinderGeometry(.021,.021,w*2,8).rotateX(Math.PI/2).translate(x+s,HIGH-.085,z)))),hum);
  put3(boxes(TUBES.flatMap(([x,z,,w])=>[[.3,.03,w*2+.1,x,HIGH-.02,z,'#d9d6cc'],[.025,.09,w*2+.1,x-.15,HIGH-.05,z,'#c9c6bc'],[.025,.09,w*2+.1,x+.15,HIGH-.05,z,'#c9c6bc']] as Part[])),dull);

  // The street outside.
  const street=keep(sheet(2048,650,c=>{
    let n=9;const roll=()=>(n=(n*16807)%2147483647)/2147483647, G=430;
    const g=c.createLinearGradient(0,0,0,G);g.addColorStop(0,'#070a1c');g.addColorStop(1,'#2a2440');c.fillStyle=g;c.fillRect(0,0,2048,G);
    // The other side of the road.
    for(let x=0;x<2048;){
      const w=150+roll()*190, h=190+roll()*170, y=G-h;c.fillStyle=`hsl(${225+roll()*40} 24% ${7+roll()*5}%)`;c.fillRect(x,y,w,h);
      for(let a=y+22;a<G-105;a+=38)for(let b=x+16;b<x+w-26;b+=36){const on=roll();c.fillStyle=on<.3?`hsl(${36+roll()*14} 80% ${46+roll()*18}%)`:'#0b0d18';c.fillRect(b,a,17,23)}
      const lit=roll()<.7, hue=[330,190,22,48,140][Math.floor(roll()*5)];
      c.fillStyle=lit?`hsl(${hue} 60% 72%)`:'#10121f';c.fillRect(x+10,G-76,w-20,62);c.fillStyle='#0a0b14';for(let b=x+10;b<x+w-20;b+=48)c.fillRect(b,G-76,5,62);
      if(lit){c.shadowColor=`hsl(${hue} 95% 60%)`;c.shadowBlur=26;c.fillStyle=`hsl(${hue} 95% 66%)`;c.fillRect(x+22,G-101,w-44,15);c.fillRect(x+22,G-101,w-44,15);c.shadowBlur=0}
      x+=w+3;
    }
    // Wet asphalt keeps the lights.
    const r=c.createLinearGradient(0,G,0,650);r.addColorStop(0,'#15162a');r.addColorStop(1,'#07080f');c.fillStyle=r;c.fillRect(0,G,2048,220);
    c.save();c.globalAlpha=.42;c.translate(0,G*2);c.scale(1,-1);c.filter='blur(5px)';c.drawImage(c.canvas,0,G-190,2048,190,0,G-190,2048,190);c.restore();
    c.fillStyle='#8a8790';c.fillRect(0,G+2,2048,6);
    for(const [x,ink] of [[250,'#5a1f26'],[930,'#20384f'],[1540,'#3b3b40']] as const){
      c.fillStyle='#0006';c.beginPath();c.ellipse(x+165,G+66,190,16,0,0,7);c.fill();
      c.fillStyle=ink;c.beginPath();c.moveTo(x,G+56);c.lineTo(x+4,G+14);c.quadraticCurveTo(x+40,G+4,x+78,G);c.quadraticCurveTo(x+112,G-38,x+150,G-40);c.lineTo(x+214,G-38);c.quadraticCurveTo(x+250,G-30,x+276,G+2);c.quadraticCurveTo(x+324,G+8,x+330,G+24);c.lineTo(x+330,G+56);c.fill();
      c.fillStyle='#8fa6c933';c.beginPath();c.moveTo(x+92,G);c.lineTo(x+120,G-30);c.lineTo(x+172,G-31);c.lineTo(x+172,G);c.fill();c.beginPath();c.moveTo(x+180,G);c.lineTo(x+180,G-31);c.lineTo(x+210,G-30);c.lineTo(x+256,G);c.fill();
      c.fillStyle='#08080b';for(const w of [66,262]){c.beginPath();c.arc(x+w,G+54,25,0,7);c.fill()}c.fillStyle='#77787f';for(const w of [66,262]){c.beginPath();c.arc(x+w,G+54,12,0,7);c.fill()}
      c.fillStyle='#ff3a3a';c.fillRect(x+1,G+20,8,12);c.fillStyle='#ffeec2';c.fillRect(x+320,G+20,10,11);
    }
    for(const x of [120,780,1400,1980]){const l=c.createRadialGradient(x,120,0,x,120,190);l.addColorStop(0,'#ffd79a');l.addColorStop(.09,'#ffbf6b99');l.addColorStop(1,'#ffb45c00');c.fillStyle='#14151c';c.fillRect(x-4,120,8,G-80);c.fillStyle=l;c.fillRect(x-190,0,380,320)}
    // Rain on the glass.
    for(let k=0;k<1500;k++){c.fillStyle=`rgba(205,220,255,${.04+roll()*.17})`;const x=roll()*2048,y=roll()*650;c.fillRect(x,y,1+roll()*1.8,2+roll()*12)}
    // What it says on the window, from behind.
    c.save();c.translate(1690,190);c.scale(-1,1);c.font='900 84px Archivo, sans-serif';c.textAlign='center';c.fillStyle='#ffe9c4d9';c.fillText('Open late',0,0);c.font='800 40px Archivo, sans-serif';c.fillText('Noon to midnight',0,54);c.restore();
  }));
  put3(new PlaneGeometry(WIDE,HIGH).rotateY(Math.PI),keep(matter({map:street,lit:.8})),0,HIGH/2,DEEP/2-.02);
  put3(boxes([...[-5.1,-3.4,-1.75,1.75,3.4,5.1].map(x=>[.09,HIGH,.12,x,HIGH/2,DEEP/2-.07,'#24262c'] as Part),[WIDE,.5,.16,0,.25,DEEP/2-.08,'#24262c'],[WIDE,.1,.12,0,2.55,DEEP/2-.07,'#24262c'],
    [.08,2.5,.13,-.98,1.25,DEEP/2-.08,'#5b5e66'],[.08,2.5,.13,.98,1.25,DEEP/2-.08,'#5b5e66'],[.05,2.5,.13,0,1.25,DEEP/2-.08,'#5b5e66'],[1.9,.12,.14,0,1.05,DEEP/2-.1,'#7b7e86'],[1.7,.012,1.1,0,.006,DEEP/2-.75,'#17161a']]),glossy);

  // ---- Lettering ----
  const halo=keep(sheet(128,128,c=>{const g=c.createRadialGradient(64,64,0,64,64,64);g.addColorStop(0,'#fff');g.addColorStop(.25,'#fff6');g.addColorStop(.6,'#fff1');g.addColorStop(1,'#fff0');c.fillStyle=g;c.fillRect(0,0,128,128)}));
  const glow=(x:number,y:number,z:number,w:number,h:number,power:number,color='#cfe2ff')=>{
    const s=new Sprite(keep(new SpriteMaterial({map:halo,color,blending:AdditiveBlending,transparent:true,opacity:power,depthWrite:false})));
    s.position.set(x,y,z);s.scale.set(w,h,1);s.layers.set(1);scene.add(s);return s;
  };
  for(const [x,z,p] of TUBES)glow(x,HIGH-.12,z,2.1,.8,p*.12);
  let paper!:CanvasRenderingContext2D;
  const neon=keep(sheet(1024,256,c=>{paper=c}));
  function bend(){
    const c=paper;c.setTransform(1,0,0,1,0,0);c.clearRect(0,0,1024,256);
    c.font='900 150px Archivo, sans-serif';c.textBaseline='middle';
    // The first half of the name in one gas, the rest in the other.
    const all=name.toUpperCase().split(/\s+/).filter(Boolean), cut=Math.ceil(all.length/2), parts=[all.slice(0,cut).join(' '),all.slice(cut).join(' ')].filter(Boolean);
    const gap=46, wide=parts.map(t=>c.measureText(t).width), fit=Math.min(1,(960-gap*(parts.length-1))/wide.reduce((a,b)=>a+b,0));
    c.translate(512,132);c.scale(fit,Math.max(fit,.62));c.textAlign='left';
    let x=-(wide.reduce((a,b)=>a+b,0)+gap*(parts.length-1))/2;
    parts.forEach((text,n)=>{
      const gas=(SIGNS[look.sign]??SIGNS.candy)[n];
      c.lineJoin='round';c.strokeStyle=gas;
      for(const [blur,width] of [[34,10],[14,8],[5,6]]){c.shadowColor=gas;c.shadowBlur=blur;c.lineWidth=width;c.strokeText(text,x,0)}
      c.shadowBlur=0;c.strokeStyle='#fffaf4';c.lineWidth=3.6;c.strokeText(text,x,0);
      x+=wide[n]+gap;
    });
    neon.needsUpdate=true;
  }
  const gas=keep(new MeshBasicMaterial({map:neon,transparent:true,depthWrite:false,color:new Color(1.55,1.55,1.55)}));
  const sign=put3(new PlaneGeometry(6,1.5),gas,0,2.84,5.95), behind=put3(new PlaneGeometry(6,1.5),gas,0,2.84,5.92,Math.PI);
  const shine=[glow(-1,2.84,5.9,3.4,1.9,.14),glow(1,2.84,5.9,3.4,1.9,.14)];
  put3(boxes([[.012,.35,.012,-1.2,3.13,5.94,'#111'],[.012,.35,.012,1.2,3.13,5.94,'#111']]),dull);

  // ---- Shelves ----
  // Two double racks make a long middle aisle, with one more on each side, and two shelves along the back.
  const sides:Side[]=[], shut:[number,number,number,number][]=[];
  const place=(x:number,z:number,turn:number,wall=false)=>sides.push({aisle:sides.length,x,z,turn,n:[Math.round(Math.sin(turn)),Math.round(Math.cos(turn))],right:[Math.round(Math.cos(turn)),-Math.round(Math.sin(turn))],wall});
  const Q=Math.PI/2, rim=RACK.x-RACK.half, out=RACK.x+RACK.half, edge=WIDE/2-.34;
  // The nearest ones fill up first.
  for(const z of UNITS){place(-rim,z,Q);place(rim,z,-Q)}
  for(const z of UNITS){place(-out,z,-Q);place(out,z,Q)}
  for(const z of UNITS){place(-edge,z,Q,true);place(edge,z,-Q,true)}
  for(const x of [-1.95,1.95])place(x,-DEEP/2+.34,0,true);
  const used=aisles.slice(0,sides.length);
  const slots:Slot[]=[], stock:Stock[]=[], filled:number[]=[];let places=0;
  /** From along the shelf and out of it, to the room. */
  const on3=(s:Side,along:number,y:number,off:number)=>new Vector3(s.x+s.right[0]*along+s.n[0]*off,y,s.z+s.right[1]*along+s.n[1]*off);
  const board=(r:number)=>FLOOR0+r*PITCH;
  const wood:Part[]=[], lips:Part[]=[];
  for(const s of sides){
    const flat=s.n[0]===0, box=(w:number,h:number,d:number,along:number,y:number,off:number,color:string,shade=1):Part=>{const p=on3(s,along,y,off);return [flat?w:d,h,flat?d:w,p.x,p.y,p.z,color,shade]};
    wood.push(box(UNIT+.1,RACK.top,.03,0,RACK.top/2,-.315,'#191a20',.34),box(UNIT+.1,FLOOR0-.02,.3,0,FLOOR0/2-.01,-.16,'#0f1014',.8),box(UNIT+.1,.045,.33,0,RACK.top-.02,-.165,'#33353d'));
    for(const e of [-1,1])wood.push(box(.045,RACK.top,.32,e*(UNIT/2+.03),RACK.top/2,-.16,'#2a2c34',.8));
    for(let r=0;r<ROWS;r++){wood.push(box(UNIT,.022,.31,0,board(r),-.165,'#3a3c45',.55));lips.push(box(UNIT,.042,.012,0,board(r)-.004,-.004,'#7d786b'))}
  }
  put3(boxes(wood),dull);put3(boxes(lips),glossy);
  // Little cards along the shelves: a price here, a sticker there.
  {
    const cards=keep(sheet(768,128,c=>{c.textAlign='center';c.textBaseline='middle';(['#e9dcb8','#dedad0','#f0c23c','#e8567c'] as const).forEach((q,k)=>{c.fillStyle=q;c.fillRect(k*192,0,192,128);c.fillStyle='#241a1c';c.font=`900 ${k===2?74:92}px Archivo, sans-serif`;c.fillText(['$3','$3','NEW','$4'][k],k*192+96,70)})}));
    const spot:Matrix4[]=[], cell:number[]=[];let n=7;const roll=()=>(n=(n*16807)%2147483647)/2147483647;
    for(const s of sides)for(let r=0;r<ROWS;r++)for(let k=0;k<7;k++)if(roll()<.62){spot.push(new Matrix4().compose(on3(s,(k-3)*.5+(roll()-.5)*.22,board(r)-.003,.004),new Quaternion().setFromAxisAngle(new Vector3(0,1,0),s.turn).multiply(new Quaternion().setFromAxisAngle(new Vector3(0,0,1),(roll()-.5)*.05)),new Vector3(1,1,1)));cell.push(Math.floor(roll()**1.7*4)/4,0)}
    const g=keep(new PlaneGeometry(.062,.039));g.setAttribute('cell',new InstancedBufferAttribute(new Float32Array(cell),2));
    const all=new InstancedMesh(g,keep(matter({map:cards,cell:[.25,1],gloss:.6})),spot.length);spot.forEach((m,k)=>all.setMatrixAt(k,m));all.frustumCulled=false;scene.add(all);trash.push(all);
  }
  for(const x of [-RACK.x,RACK.x])shut.push([x-RACK.half,x+RACK.half,RACK.from,RACK.to]);
  shut.push([-WIDE/2,-edge,RACK.from,RACK.to],[edge,WIDE/2,RACK.from,RACK.to],[-3.8,3.8,-DEEP/2,-DEEP/2+.4]);
  const lean=new Quaternion().setFromAxisAngle(new Vector3(1,0,0),-.07), tilt=(s:Side)=>new Quaternion().setFromAxisAngle(new Vector3(0,1,0),s.turn).multiply(lean);
  for(const [a,aisle] of used.entries()){
    const s=sides[a];
    // A few copies of each, side by side, for as long as there is room.
    const all=aisle.items.slice(0,COLS*FACES), each=Math.max(1,Math.min(3,Math.floor(COLS*FACES/all.length)));let n=0;
    for(const i of all){
      const stands:Place[]=[];
      for(let k=0;k<each;k++,n++){
        const along=(n%COLS-(COLS-1)/2)*STEP, r=FIRST[Math.floor(n/COLS)];
        stands.push({at:on3(s,along,board(r)+.012+BOX[1]/2,-.075),along});
      }
      const best=stands[Math.floor((each-1)/2)];
      slots.push({aisle:a,at:best.at,turn:tilt(s),side:s,along:best.along,stands,first:places});places+=each;stock.push(i);
    }
    filled[a]=n;
  }
  // Everything else on the shelves stands with its back out, packed tight.
  {
    let n=11;const roll=()=>(n=(n*16807)%2147483647)/2147483647;
    const names=aisles.flatMap(a=>a.items), ALONG=16, HIGHS=4, SW=64, SH=512;
    const spines=keep(sheet(SW*ALONG,SH*HIGHS/2,c=>{
      for(let k=0;k<ALONG*HIGHS;k++){
        const x=k%ALONG*SW, y=Math.floor(k/ALONG)*SH/2, t=names[Math.floor(k*names.length/(ALONG*HIGHS))]?.title??'Untitled', d=seed(t)+k, hue=HUES[d%HUES.length], pale=d%9===0;
        c.fillStyle=pale?'#a89f8b':d%6===1?'#1b1b20':`hsl(${hue} ${30+d%26}% ${17+d%17}%)`;c.fillRect(x,y,SW,SH/2);
        c.fillStyle=`hsl(${(hue+40)%360} 52% 46%)`;c.fillRect(x,y+(d%3?8:210),SW,d%2?18:30);
        c.fillStyle='#ffffff1c';c.fillRect(x,y,3,SH/2);c.fillStyle='#0009';c.fillRect(x+SW-5,y,5,SH/2);
        c.save();c.translate(x+SW/2+1,y+42);c.rotate(Math.PI/2);c.fillStyle=pale?'#1a1414':'#f3ead8';c.textAlign='left';c.textBaseline='middle';
        c.font=`${d%2?900:700} ${d%3?27:34}px Archivo, sans-serif`;c.fillText(t.toUpperCase(),0,0,160);c.restore();
      }
    }));
    spines.minFilter=LinearMipmapLinearFilter;
    const at:Matrix4[]=[], cell:number[]=[], dim:number[]=[], one=new Vector3(1,1,1), W=.0545;
    sides.forEach((s,a)=>{
      const own=filled[a]??0;
      for(let r=0;r<ROWS;r++){
        const row=FIRST.indexOf(r), full=Math.max(0,Math.min(COLS,own-row*COLS));
        let x=(full-COLS/2)*STEP+(full?.03:.01);
        if(row>=FACES)x=(-COLS/2)*STEP+.01;
        const end=COLS/2*STEP-.02;
        while(x<end){
          // Now and then a gap, and a few that lean into it.
          if(roll()<.018){x+=.08+roll()*.16;continue}
          const off=-.045-roll()*.03, tip=roll()<.03?(roll()-.5)*.16:(roll()-.5)*.012;
          at.push(new Matrix4().compose(on3(s,x+W/2,board(r)+.012+BOX[1]/2-.006,off),new Quaternion().setFromAxisAngle(new Vector3(0,1,0),s.turn).multiply(new Quaternion().setFromAxisAngle(new Vector3(0,0,1),tip)),one));
          const k=Math.floor(roll()*ALONG*HIGHS);cell.push(k%ALONG/ALONG,1-(Math.floor(k/ALONG)+1)/HIGHS);dim.push(.74+roll()*.36);x+=W+.0015;
        }
      }
    });
    const back:Side={aisle:-1,x:WIDE/2-.4,z:9,turn:-Q,n:[-1,0],right:[0,1],wall:true};
    for(const y of [.515,1.065,1.615])for(let x=-1.86;x<1.8;x+=W+.0015){
      if(roll()<.02){x+=.1+roll()*.3;continue}
      at.push(new Matrix4().compose(on3(back,x,y+BOX[1]/2,-roll()*.02),new Quaternion().setFromAxisAngle(new Vector3(0,1,0),-Q),one));const k=Math.floor(roll()*ALONG*HIGHS);cell.push(k%ALONG/ALONG,1-(Math.floor(k/ALONG)+1)/HIGHS);dim.push(.6+roll()*.3);
    }
    const plane=keep(new PlaneGeometry(W,BOX[1]*.97));plane.setAttribute('cell',new InstancedBufferAttribute(new Float32Array(cell),2));
    const pack=new InstancedMesh(plane,keep(matter({map:spines,cell:[1/ALONG,1/HIGHS],cover:true,gloss:.7,rough:.12})),at.length), g=new Color();
    at.forEach((mm,k)=>{pack.setMatrixAt(k,mm);pack.setColorAt(k,g.setScalar(dim[k]))});
    pack.frustumCulled=false;scene.add(pack);trash.push(pack);
  }
  // What each shelf holds, on a lit box over it.
  const boards:Mesh[]=[];
  used.forEach((aisle,a)=>{
    if(!aisle.items.length)return;
    const s=sides[a], hue=HUES[seed(aisle.name)%HUES.length], again=a>0&&used[a-1]?.name===aisle.name;
    const art=keep(sheet(768,224,c=>{
      const g=c.createLinearGradient(0,0,0,224);g.addColorStop(0,`hsl(${hue} 74% 46%)`);g.addColorStop(1,`hsl(${hue} 80% 33%)`);c.fillStyle='#0d0d12';c.fillRect(0,0,768,224);c.fillStyle=g;c.fillRect(10,10,748,204);
      words(c,aisle.name,34,34,700,164,'#fff7e8',2);
      if(again){c.fillStyle='#0004';c.fillRect(10,10,748,204)}
    }));
    const lamp=keep(matter({map:art,lit:1.15})), dark=keep(matter({color:'#15161b'}));
    const mesh=new Mesh(keep(new BoxGeometry(1.06,.31,.07)),[dark,dark,dark,dark,lamp,s.n[0]===0?dark:lamp]);
    if(s.n[0]===0)mesh.position.set(s.x,2.78,s.z+.06);else mesh.position.set(s.x+s.n[0]*(s.wall?.75:.6),2.74,s.z+.6);
    mesh.userData={kind:'aisle',n:a};scene.add(mesh);boards[a]=mesh;
  });
  // The ends of the racks face the door, each with a big picture.
  const ends=[-RACK.x,RACK.x].map((x,k)=>{
    put3(boxes([[RACK.half*2+.06,RACK.top,.05,x,RACK.top/2,RACK.to+.03,'#22242c']]),glossy);
    const i=stock[k*7]??stock[0];if(!i)return undefined;
    let c2!:CanvasRenderingContext2D;const t=keep(sheet(400,600,c=>{c2=c;printed(c,i,0,0,400,600)}));put3(new PlaneGeometry(.58,.87),keep(matter({map:t,gloss:1.2,rough:.04})),x,1.52,RACK.to+.062);
    return {i,c:c2,t};
  });

  // Every box in one go, and every cover from a few large sheets.
  const N=slots.length, hide=new Matrix4().makeScale(0,0,0), cases=new InstancedMesh(keep(new BoxGeometry(...BOX)),keep(matter({gloss:.8,rough:.1})),Math.max(1,places));
  const whose=slots.flatMap((s,n)=>s.stands.map(()=>n));
  const big=N<=160, ACROSS=big?11:14, DOWN=big?7:9, CW=big?186:146, CH=big?290:224, PER=ACROSS*DOWN;
  const covers:{mesh:InstancedMesh;ink:CanvasRenderingContext2D;map:CanvasTexture;from:number}[]=[];
  for(let k=0;k<Math.ceil(N/PER);k++){
    const mine=whose.filter(n=>Math.floor(n/PER)===k), count=mine.length;
    let ink!:CanvasRenderingContext2D;
    const map=keep(sheet(2048,2048,c=>{ink=c}));
    const plane=keep(new PlaneGeometry(BOX[0]*.985,BOX[1]*.985)), cell=new Float32Array(count*2);
    mine.forEach((n,q)=>{const c=n%PER;cell[q*2]=c%ACROSS*CW/2048;cell[q*2+1]=1-(Math.floor(c/ACROSS)+1)*CH/2048});
    plane.setAttribute('cell',new InstancedBufferAttribute(cell,2));
    const mesh=new InstancedMesh(plane,keep(matter({map,cell:[CW/2048,CH/2048],cover:true,gloss:1.5,rough:.045})),count);
    mesh.frustumCulled=false;scene.add(mesh);covers.push({mesh,ink,map,from:slots[k*PER].first});
  }
  // A row of posters over the outer shelves, from the same sheets.
  if(N>3){
    const first=covers[0], many=Math.min(PER,N), spot:Matrix4[]=[], cell:number[]=[], big2=new Vector3(1,1,1), W2=.44;
    const pin=(x:number,z:number,turn:number)=>{const n=(spot.length*7)%many;spot.push(new Matrix4().compose(new Vector3(x,2.89,z),new Quaternion().setFromAxisAngle(new Vector3(0,1,0),turn).multiply(new Quaternion().setFromAxisAngle(new Vector3(1,0,0),.13)),big2));cell.push(n%ACROSS*CW/2048,1-(Math.floor(n/ACROSS)+1)*CH/2048)};
    for(let z=RACK.from+.3;z<RACK.to;z+=W2+.06)for(const k of [-1,1])pin(k*(WIDE/2-.07),z,-k*Q);
    for(let x=-3.6;x<3.7;x+=W2+.06)pin(x,-DEEP/2+.07,0);
    const g=keep(new PlaneGeometry(W2,W2*1.5));g.setAttribute('cell',new InstancedBufferAttribute(new Float32Array(cell),2));
    const row=new InstancedMesh(g,keep(matter({map:first.map,cell:[CW/2048,CH/2048],gloss:.9,rough:.12})),spot.length);spot.forEach((q,k)=>row.setMatrixAt(k,q));row.frustumCulled=false;scene.add(row);trash.push(row);
  }
  cases.frustumCulled=false;scene.add(cases);
  const m=new Matrix4(), one=new Vector3(1,1,1), ahead=new Vector3(), tone=new Color();
  const gone=new Set<number>(), short=new Map<number,number>();
  function put(n:number){
    const s=slots[n], c=covers[Math.floor(n/PER)];
    s.stands.forEach((p,k)=>{
      const q=s.first+k;
      if(gone.has(n)||k>=s.stands.length-Math.round((short.get(n)??0)*s.stands.length/3)){cases.setMatrixAt(q,hide);c.mesh.setMatrixAt(q-c.from,hide);return}
      cases.setMatrixAt(q,m.compose(p.at,s.turn,one));
      ahead.set(0,0,BOX[2]/2+.0015).applyQuaternion(s.turn).add(p.at);
      c.mesh.setMatrixAt(q-c.from,m.compose(ahead,s.turn,one));
    });
    cases.instanceMatrix.needsUpdate=true;c.mesh.instanceMatrix.needsUpdate=true;
  }
  const corner=(n:number):[number,number]=>[n%PER%ACROSS*CW,Math.floor(n%PER/ACROSS)*CH];
  slots.forEach((_,n)=>{
    tone.setHSL(HUES[seed(stock[n].title)%HUES.length]/360,.35,.1);slots[n].stands.forEach((_,k)=>cases.setColorAt(slots[n].first+k,tone));
    printed(covers[Math.floor(n/PER)].ink,stock[n],...corner(n),CW,CH);put(n);
  });
  let alive=true;
  // Covers arrive a few at a time, the nearest shelves first.
  const queue=slots.map((_,n)=>n);
  const load=(src:string)=>new Promise<HTMLImageElement>((go,no)=>{const i=new Image();i.onload=()=>go(i);i.onerror=no;i.src=src});
  async function hang(){
    for(let n=queue.shift();n!==undefined&&alive;n=queue.shift()){
      const src=printable(stock[n].poster);
      if(!src)continue;
      try{const img=await load(src);if(!alive)return;const c=covers[Math.floor(n/PER)];pasted(c.ink,img,...corner(n),CW,CH);stale.add(c.map)}catch{/* The printed one stays. */}
    }
  }
  // A whole sheet goes to the graphics card at once, so not for every cover.
  const stale=new Set<Texture>();let sent=0;
  for(let k=0;k<6;k++)void hang();
  /** A bigger picture on something that has a canvas of its own. */
  async function poster(p:{i:Stock;c:CanvasRenderingContext2D;t:Texture}|undefined){
    const src=printable(p?.i.poster,'w500');if(!p||!src)return;
    try{const img=await load(src);if(alive){pasted(p.c,img,0,0,p.c.canvas.width,p.c.canvas.height);p.t.needsUpdate=true}}catch{/* The printed one stays. */}
  }
  for(const e of ends)void poster(e);

  // ---- The counter ----
  const TILL=2.55;
  put3(new BoxGeometry(.6,.98,4),keep(matter({color:'#7a4a2c',gloss:.7,rough:.16,of:'wood'})),TILL,.49,9);
  put3(boxes([[.03,.05,4,TILL-.31,.2,9,'#c9902f'],[.03,.05,4,TILL-.31,.82,9,'#c9902f'],
    [.05,2.2,.05,WIDE/2-.42,1.1,7.1,'#2b2d34'],[.05,2.2,.05,WIDE/2-.42,1.1,10.9,'#2b2d34'],...[.5,1.05,1.6,2.15].map(y=>[.4,.03,3.85,WIDE/2-.24,y,9,'#2b2d34'] as Part),[.02,1.7,3.85,WIDE/2-.2,1.35,9,'#101117',.5]]),dull);
  put3(boxes([[.72,.05,4.12,TILL,1.02,9,'#1b1b20']]),glossy);
  // The register, and the computer, which everyone else sees from behind.
  const soap=(w:number,h:number,d:number,x:number,y:number,z:number,color:string,r=.02,shade=1)=>dyed(new RoundedBoxGeometry(w,h,d,3,r).translate(x,y,z),color,shade), knobs:BufferGeometry[]=[];
  for(let a=0;a<4;a++)for(let b=0;b<6;b++)knobs.push(soap(.026,.014,.034,TILL+.07+a*.036,1.238-a*.012,7.08+b*.046,b>4?'#7c2a2a':a%3?'#6e695d':'#38393f',.004));
  for(let b=0;b<14;b++)for(let a=0;a<4;a++)knobs.push(soap(.02,.01,.02,TILL+.17+a*.024,1.075,10.24+b*.024,'#6b6656',.003));
  put3(fused([soap(.38,.14,.42,TILL+.03,1.115,7.2,'#26272d'),soap(.19,.1,.36,TILL+.1,1.2,7.2,'#2e3037',.025),soap(.09,.16,.24,TILL-.07,1.3,7.2,'#26272d'),soap(.012,.07,.19,TILL-.12,1.32,7.2,'#0c1512',.005),soap(.01,.035,.12,TILL+.225,1.09,7.2,'#80807c',.004),
    soap(.3,.34,.4,TILL+.02,1.28,10.4,'#645e4f',.03),soap(.2,.27,.3,TILL-.18,1.27,10.4,'#6c6655',.05,.85),soap(.34,.06,.42,TILL-.02,1.07,10.4,'#6f6957'),soap(.14,.022,.42,TILL+.2,1.062,10.4,'#6b6555',.008),
    ...[0,1,2,3,4].map(k=>soap(.01,.012,.2,TILL-.281,1.2+k*.034,10.4,'#2c2a24',.004)),...knobs]),glossy);
  {
    const t=keep(sheet(256,200,c=>{c.fillStyle='#03150d';c.fillRect(0,0,256,200);c.font='700 17px monospace';c.fillStyle='#5dffac';['RENTALS',' ','1  CHECK OUT','2  RETURNS','3  LATE FEES','4  LEAGUE',' ','READY _'].forEach((l,k)=>c.fillText(l,18,30+k*21))}));
    put3(new PlaneGeometry(.31,.245),keep(matter({map:t,lit:1.5})),TILL+.1735,1.29,10.4,Q);
  }
  shut.push([TILL-.34,TILL+.34,7,11],[WIDE/2-.45,WIDE/2,7,11]);
  const computer=put3(new BoxGeometry(.7,.7,.8),keep(new MeshBasicMaterial({visible:false})),TILL,1.3,10.4);computer.userData={kind:'computer'};
  const machine=put3(boxes([[.34,.17,.44,0,0,0,'#1a1a1f'],[.26,.02,.3,.01,.095,0,'#3a3a42'],[.01,.03,.2,.172,.03,0,'#d9d2c0']]),glossy,TILL+.04,1.135,7.65);machine.userData={kind:'rewinder'};
  const lamp=put3(new BoxGeometry(.012,.02,.05),keep(matter({color:'#ff3b5c',lit:2.4})),TILL+.215,1.17,7.82);
  const tag=(text:string,x:number,y:number,z:number,w:number,turn=0,ink='#201a18',paper='#efe6d2')=>{
    const t=keep(sheet(512,128,c=>{c.fillStyle=paper;c.fillRect(0,0,512,128);words(c,text,24,24,464,90,ink,1)}));
    return put3(new PlaneGeometry(w,w/4),keep(matter({map:t,gloss:.5})),x,y,z,turn);
  };
  // What gathers on a counter.
  put3(fused([...[0,1,2,3].map(k=>dyed(new RoundedBoxGeometry(.19,.028,.105,2,.006).rotateY(.2+k*.17%.4).translate(TILL+.02,1.062+k*.029,8.2),['#17171b','#3a1420','#17171b','#14283a'][k])),
    dyed(new CylinderGeometry(.045,.038,.1,18).translate(TILL+.2,1.095,9.35),'#d8d2c4'),dyed(new CylinderGeometry(.038,.038,.004,18).translate(TILL+.2,1.14,9.35),'#2a160c'),
    dyed(new SphereGeometry(.05,16,8,0,6.3,0,1.57).translate(TILL-.18,1.05,8.45),'#d6a24a'),dyed(new CylinderGeometry(.008,.008,.02,8).translate(TILL-.18,1.108,8.45),'#eee'),
    dyed(new BoxGeometry(.26,.012,.2).rotateY(.12).translate(TILL-.06,1.051,9.75),'#e9e4d6'),dyed(new CylinderGeometry(.004,.004,.15,6).rotateZ(1.57).rotateY(.6).translate(TILL-.06,1.062,9.75),'#1d3f8a')]),glossy);
  // Sweets by the till.
  put3(boxes([[.3,.03,.5,TILL-.14,1.06,9.95,'#2b2d34'],...Array.from({length:12},(_,k)=>[.075,.05,.1,TILL-.23+k%3*.09,1.1,9.77+Math.floor(k/3)*.12,['#d43a3a','#e8b52f','#3a8a5a','#7a3fa0'][Math.floor(k/3)]] as Part)]),glossy);
  // The way out, a vent and an eye in the ceiling.
  put3(new BoxGeometry(.5,.2,.05),keep(matter({color:'#0c1a12'})),1.6,2.82,DEEP/2-.2);
  {const t=keep(sheet(256,96,c=>{c.fillStyle='#06281a';c.fillRect(0,0,256,96);words(c,'Exit',62,12,140,76,'#4dffa0',1)}));put3(new PlaneGeometry(.47,.176),keep(matter({map:t,lit:1.7})),1.6,2.82,DEEP/2-.23,Math.PI)}
  put3(boxes([[1.1,.02,.55,-1.9,HIGH-.012,1.8,'#8f8d86'],...Array.from({length:9},(_,k)=>[1,.012,.02,-1.9,HIGH-.028,1.57+k*.056,'#5b5a56'] as Part),[1.1,.02,.55,1.9,HIGH-.012,-6,'#8f8d86'],...Array.from({length:9},(_,k)=>[1,.012,.02,1.9,HIGH-.028,-6.23+k*.056,'#5b5a56'] as Part)]),dull);
  put3(new SphereGeometry(.11,18,10,0,6.3,1.57,1.57),keep(matter({color:'#0a0a0d',gloss:2,rough:.03})),0,HIGH-.01,7.4);
  tag('Rewinder',TILL+.345,.88,7.65,.42,Q);tag('Please rewind',TILL-.325,.64,9,1.15,-Q);
  const bin=put3(boxes([[.8,1.02,.62,0,.51,0,'#8c1f2b'],[.62,.09,.03,0,.86,-.31,'#0b0b0e',.4],[.84,.05,.66,0,1.03,0,'#5e141d']]),glossy,-2.7,0,12.1);bin.userData={kind:'bin'};
  tag('Returns',-2.7,.6,11.78,.62,Math.PI);
  shut.push([-3.15,-2.25,11.7,12.6]);
  const waiting=put3(new BoxGeometry(.2,.05,.34),keep(matter({color:'#141418',gloss:1})),-2.7,1.085,12.1);waiting.visible=false;
  // A television over the counter, always on.
  put3(boxes([[.5,.5,.62,0,0,0,'#1c1c21'],[.05,.4,.05,.1,.42,0,'#33353d']]),dull,4.72,2.55,11.6,.35);
  const screen=keep(sheet(64,48,()=>{}));put3(new PlaneGeometry(.52,.4),keep(matter({map:screen,lit:1.5})),4.466,2.55,11.507,-Q+.35);
  // Popcorn, for those who earned it.
  const thing=(all:Part[],m2=glossy)=>{const g=new Group();g.visible=false;scene.add(g);put3(boxes(all),m2,0,0,0,0,g);return g};
  const corn=thing([[.6,.72,.5,0,.36,0,'#a3202a'],[.6,.1,.5,0,1.62,0,'#a3202a'],[.04,.8,.04,-.27,1.17,-.22,'#caa04a'],[.04,.8,.04,.27,1.17,-.22,'#caa04a'],[.04,.8,.04,-.27,1.17,.22,'#caa04a'],[.04,.8,.04,.27,1.17,.22,'#caa04a']]);
  corn.position.set(4.6,0,6.35);
  put3(new SphereGeometry(.24,12,8).scale(1.05,.8,.9),keep(matter({color:'#ffd98a',lit:1.05})),0,.92,0,0,corn);shut.push([4.25,4.95,6.05,6.65]);

  // ---- The film somebody brought in ----
  const STAND:[number,number]=[-1.62,7.35];
  const stand=new Group();stand.position.set(STAND[0],0,STAND[1]);stand.rotation.y=.24;scene.add(stand);
  put3(boxes([[.62,.92,.46,0,.46,0,'#17181d'],[.66,.04,.5,0,.94,0,'#c9902f'],[.62,.98,.035,0,1.42,-.125,'#101116'],[.5,.7,.006,0,1.42,-.146,'#8c1f2b'],[.36,.05,.008,0,1.62,-.148,'#ffb24d'],[.36,.05,.008,0,1.22,-.148,'#ffb24d'],[.64,.05,.48,0,.04,0,'#c9902f'],[.5,.6,.006,0,.5,.232,'#26272f']]),glossy,0,0,0,0,stand);
  let standInk!:CanvasRenderingContext2D, toldInk!:CanvasRenderingContext2D;
  const standArt=keep(sheet(512,768,c=>{standInk=c})), told=keep(sheet(512,160,c=>{toldInk=c}));
  put3(new PlaneGeometry(.54,.81),keep(matter({map:standArt,gloss:1.4,rough:.04})),0,1.42,-.1,0,stand);
  const header=put3(new PlaneGeometry(.7,.22),keep(matter({map:told,lit:1.25})),0,1.99,-.1,0,stand);
  put3(new BoxGeometry(.72,.24,.03),keep(matter({color:'#0d0d11'})),0,1.99,-.12,0,stand);
  stand.traverse(o=>{o.userData={kind:'stand'}});stand.visible=false;
  shut.push([STAND[0]-.38,STAND[0]+.38,STAND[1]-.3,STAND[1]+.32]);
  function feature(i:Stock|undefined,line:string){
    stand.visible=true;
    toldInk.fillStyle=i?'#ff4f93':'#ffb24d';toldInk.fillRect(0,0,512,160);words(toldInk,line,26,28,460,116,'#180a14',2);told.needsUpdate=true;
    if(i){printed(standInk,i,0,0,512,768);void poster({i,c:standInk,t:standArt})}
    else{standInk.fillStyle='#1b1c22';standInk.fillRect(0,0,512,768);standInk.strokeStyle='#ffb24d';standInk.lineWidth=8;standInk.setLineDash([34,22]);standInk.strokeRect(46,46,420,676);standInk.setLineDash([]);standInk.fillStyle='#ffb24d';standInk.fillRect(232,300,48,168);standInk.fillRect(172,360,168,48)}
    standArt.needsUpdate=true;
  }

  // ---- Things to buy for the room ----
  const things:Record<string,Object3D[]>={};
  {
    const g=thing([[.72,1.78,.7,0,.89,-.05,'#1d2a5c'],[.74,.34,.74,0,1.72,0,'#b3212f'],[.66,.08,.42,0,.98,.36,'#17181d'],[.04,.13,.04,-.18,1.07,.38,'#d9d9d9'],[.05,.03,.05,.06,1.03,.38,'#ff3b5c'],[.05,.03,.05,.17,1.03,.38,'#ffd24d']]);
    g.position.set(-4.72,0,10.6);g.rotation.y=Q;
    const play=keep(sheet(64,64,c=>{c.fillStyle='#050510';c.fillRect(0,0,64,64);for(let k=0;k<5;k++)for(let r=0;r<3;r++){c.fillStyle=['#63ff7a','#ff4fa8','#ffb24d'][r];c.fillRect(8+k*10,8+r*9,6,5)}c.fillStyle='#fff';c.fillRect(29,54,8,4)}));
    put3(new PlaneGeometry(.52,.44).rotateX(-.25),keep(matter({map:play,lit:1.5})),0,1.31,.33,0,g);tag2(g,'Tape Fighter',0,1.72,.375,.66);things.arcade=[g];
  }
  function tag2(g:Object3D,text:string,x:number,y:number,z:number,w:number){const t=keep(sheet(512,170,c=>{c.fillStyle='#ffd24d';c.fillRect(0,0,512,170);words(c,text,22,26,470,130,'#7c0f1c',2)}));put3(new PlaneGeometry(w,w/3),keep(matter({map:t,lit:1.2})),x,y,z,0,g)}
  {
    const g=thing([[1.9,.26,.8,0,.26,0,'#7a2f22'],[1.9,.5,.2,0,.6,-.32,'#6b281d'],[.2,.36,.8,-.88,.46,0,'#6b281d'],[.2,.36,.8,.88,.46,0,'#6b281d'],[.72,.12,.6,-.37,.44,.05,'#8a3a2b'],[.72,.12,.6,.37,.44,.05,'#8a3a2b'],[1,.04,.45,0,.4,1,'#2a1a12'],[.05,.38,.05,-.42,.19,.85,'#2a1a12'],[.05,.38,.05,.42,.19,.85,'#2a1a12'],[.05,.38,.05,-.42,.19,1.15,'#2a1a12'],[.05,.38,.05,.42,.19,1.15,'#2a1a12']],dull);
    g.clear();const hide2=keep(matter({color:'#7d2f22',gloss:.75,rough:.22,of:'plaster'})), legs2:Part[]=[];
    const pad=(w:number,h:number,d:number,x:number,y:number,z:number,r=.07)=>put3(new RoundedBoxGeometry(w,h,d,4,r),hide2,x,y,z,0,g);
    pad(1.94,.24,.8,0,.24,.02);pad(1.9,.56,.24,0,.62,-.33,.1);pad(.24,.4,.82,-.93,.44,.02,.1);pad(.24,.4,.82,.93,.44,.02,.1);pad(.8,.17,.62,-.4,.43,.07);pad(.8,.17,.62,.4,.43,.07);pad(.76,.38,.16,-.4,.7,-.17,.075);pad(.76,.38,.16,.4,.7,-.17,.075);
    for(const x of [-.85,.85])for(const z of [-.3,.34])legs2.push([.06,.12,.06,x,.06,z,'#1a100b']);
    for(const x of [-.42,.42])for(const z of [.86,1.14])legs2.push([.045,.38,.045,x,.19,z,'#1a100b']);
    // Something to read.
    legs2.push([.22,.012,.29,-.2,.432,1,'#c9b27a'],[.21,.01,.28,-.15,.443,.98,'#a33b3b'],[.2,.012,.27,.24,.432,1.03,'#2f5f6b']);
    put3(boxes(legs2),dull,0,0,0,0,g);put3(new RoundedBoxGeometry(1.04,.045,.5,2,.02),keep(matter({color:'#5b3a22',gloss:.9,rough:.1,of:'wood'})),0,.405,1,0,g);
    g.position.set(-4.72,0,8.2);g.rotation.y=Q;things.couch=[g];
  }
  {
    const pots=[[-4.75,12.4],[-4.75,5.75],[4.75,12.4]].map(([x,z],k)=>{
      const g=new Group();g.visible=false;g.position.set(x,0,z);scene.add(g);
      const leaves=Array.from({length:15},(_,q)=>{const l=new PlaneGeometry(.13,.78,1,5), p=l.attributes.position;for(let v=0;v<p.count;v++){const y=p.getY(v)+.39;p.setZ(v,y*y*(.55+q%3*.22));p.setX(v,p.getX(v)*Math.sin(Math.PI*Math.min(.96,.12+y*1.05)))}
        l.computeVertexNormals();return dyed(l.translate(0,.39,0).rotateX(.12+q%4*.13).rotateY(q*2.4+k).translate(0,.42,0),['#2f6b38','#3d7d3f','#275a35'][q%3],.95)});
      put3(fused([dyed(new CylinderGeometry(.19,.14,.42,14).translate(0,.21,0),'#c96f3b'),...leaves]),dull,0,0,0,0,g);return g;
    });things.plants=pots;
  }
  {
    const g=thing([[.05,.62,.05,0,.31,0,'#b01f2c'],[.36,.05,.36,0,.03,0,'#8a1722'],[.26,.24,.26,0,.72,0,'#b01f2c'],[.2,.06,.2,0,1.17,0,'#b01f2c']]);g.position.set(1.45,0,12.3);
    const balls:BufferGeometry[]=[];for(let k=0;k<46;k++){const a=k*2.4,r=.13*Math.sqrt(k%23/23);balls.push(dyed(new SphereGeometry(.026,6,5).translate(Math.cos(a)*r,.88+Math.floor(k/12)*.045,Math.sin(a)*r),['#ff4f4f','#ffd24d','#4fa8ff','#63d66a','#fff'][k%5]))}
    put3(fused(balls),glossy,0,0,0,0,g);
    const dome=put3(new SphereGeometry(.165,18,14),keep(new MeshBasicMaterial({color:'#bcd4ff',transparent:true,opacity:.13,depthWrite:false})),0,.99,0,0,g);dome.layers.set(1);things.gumball=[g];
  }
  {
    const g=new Group();g.visible=false;scene.add(g);const bulbs:BufferGeometry[]=[], wire:number[]=[];
    for(let l=0;l<4;l++)for(let k=0;k<=36;k++){const t=k/36, x=-WIDE/2+WIDE*t, y=3.12-.3*Math.sin(Math.PI*((t*3)%1)), z=6.7+l*1.55;wire.push(x,y,z);if(k%2)bulbs.push(dyed(new SphereGeometry(.034,8,6).translate(x,y-.04,z),['#ffb24d','#ff5c7a','#6fd3ff','#8dff9a'][(k+l)%4]))}
    const warm=keep(matter({lit:3.4,paint:true}));put3(fused(bulbs),warm,0,0,0,0,g);
    const cords:BufferGeometry[]=[], from=new Vector3(), to=new Vector3();
    for(let k=0;k+5<wire.length;k+=3){if(wire[k+2]!==wire[k+5])continue;from.set(wire[k],wire[k+1],wire[k+2]);to.set(wire[k+3],wire[k+4],wire[k+5]);const d=to.clone().sub(from), c=new CylinderGeometry(.004,.004,d.length(),4);c.applyQuaternion(new Quaternion().setFromUnitVectors(new Vector3(0,1,0),d.normalize()));cords.push(dyed(c.translate((from.x+to.x)/2,(from.y+to.y)/2,from.z),'#0d120e'))}
    put3(fused(cords),dull,0,0,0,0,g);things.lights=[g];
  }
  {
    // Nobody in particular, in a long coat.
    const art=keep(sheet(512,1024,c=>{
      c.fillStyle='#e9a23b';c.beginPath();c.ellipse(256,190,150,150,0,0,7);c.fill();
      c.fillStyle='#14141c';c.beginPath();c.moveTo(176,1010);c.lineTo(120,470);c.quadraticCurveTo(126,330,206,306);c.lineTo(306,306);c.quadraticCurveTo(386,330,392,470);c.lineTo(430,1010);c.lineTo(300,1010);c.lineTo(268,640);c.lineTo(240,1010);c.fill();
      c.fillStyle='#8c1f2b';c.beginPath();c.moveTo(214,310);c.lineTo(300,310);c.lineTo(270,560);c.lineTo(244,560);c.fill();
      c.fillStyle='#c98d63';c.beginPath();c.ellipse(256,212,54,72,0,0,7);c.fill();c.fillStyle='#14141c';c.fillRect(196,190,120,20);c.beginPath();c.ellipse(256,150,98,20,0,0,7);c.fill();c.fillRect(200,84,112,66);
      c.fillStyle='#ffe9b8';c.save();c.translate(418,560);c.rotate(-.3);c.fillRect(-16,-150,32,150);c.restore();
    }));
    const g=new Group();g.visible=false;g.position.set(-3.35,0,5.75);scene.add(g);
    const cut=matter({map:art,gloss:.5});cut.fragmentShader=cut.fragmentShader.replace('vec3 base=vC*tint;','if(texture2D(picture,vMap).a<.5)discard;vec3 base=vC*tint;');
    put3(new PlaneGeometry(.92,1.84),keep(cut),0,.93,0,.2,g);things.cutout=[g];
  }
  const solids:Record<string,[number,number,number,number][]>={arcade:[[-5.2,-4.3,10.2,11]],couch:[[-5.2,-4.25,7.2,9.2],[-4,-3.4,7.6,8.8]],plants:[[-5,-4.5,12.1,12.7],[-5,-4.5,5.5,6],[4.5,5,12.1,12.7]],gumball:[[1.25,1.65,12.1,12.5]],cutout:[[-3.75,-2.95,5.6,5.9]]};
  const fixed=shut.length;

  // ---- Pictures on the walls ----
  const FRAMES=[[-WIDE/2+.03,6.55,Q],[-WIDE/2+.03,8.2,Q],[-WIDE/2+.03,9.6,Q],[WIDE/2-.03,6.35,-Q],[-2.95,-DEEP/2+.03,0],[WIDE/2-.03,12.1,-Q]];
  const frames=FRAMES.map(([x,z,turn],n)=>{
    let c!:CanvasRenderingContext2D;const t=keep(sheet(512,768,q=>{c=q}));
    const y=n===4?3.6:1.86, g=new Group();g.position.set(x,y,z);g.rotation.y=turn;scene.add(g);
    put3(boxes([[.92,1.32,.03,0,0,0,'#0f1014'],[.84,1.24,.012,0,0,.015,'#2a2b31',.6]]),glossy,0,0,0,0,g);
    const face=put3(new PlaneGeometry(.8,1.2),keep(matter({map:t,gloss:1.3,rough:.03})),0,0,.024,0,g);
    g.traverse(o=>{o.userData={kind:'frame',n}});g.visible=false;
    return {g,c,t,face,id:''};
  });
  /** What hangs in each frame. */
  function gallery(all:(Stock|undefined)[]){
    frames.forEach((f,n)=>{
      const i=all[n], id=i?.id??'none';f.g.visible=n!==4;
      if(f.id===id)return;f.id=id;
      if(i){printed(f.c,i,0,0,512,768);void poster({i,c:f.c,t:f.t})}else{f.c.fillStyle='#1a1b21';f.c.fillRect(0,0,512,768);f.c.fillStyle='#ffffff18';f.c.fillRect(236,300,40,168);f.c.fillRect(172,364,168,40)}
      f.t.needsUpdate=true;
    });
  }

  // ---- Walking ----
  const at=new Vector2(from?.x??0,from?.z??11.1);let yaw=from?.yaw??0, pitch=from?.pitch??(canvas.clientWidth<canvas.clientHeight?-.13:0), speed=2.5;
  const R=.24, half=WIDE/2-.3, deep=DEEP/2-.35;
  const free=(x:number,z:number)=>Math.abs(x)<half&&Math.abs(z)<deep&&!shut.some(([a,b,c,d])=>x>a-R&&x<b+R&&z>c-R&&z<d+R);
  const CELL=.3, GX=Math.ceil(WIDE/CELL), GZ=Math.ceil(DEEP/CELL);
  const cellOf=(x:number,z:number)=>Math.min(GZ-1,Math.max(0,Math.floor((z+DEEP/2)/CELL)))*GX+Math.min(GX-1,Math.max(0,Math.floor((x+WIDE/2)/CELL)));
  const middle=(c:number):[number,number]=>[(c%GX+.5)*CELL-WIDE/2,(Math.floor(c/GX)+.5)*CELL-DEEP/2];
  let walkable:boolean[]=[];
  /** Paint, floor, sign and furniture. */
  function dress(next:Partial<Look>){
    const floorWas=look.carpet;Object.assign(look,next);
    const [a,b]=WALLS[look.walls]??WALLS.midnight, [p,q]=SIGNS[look.sign]??SIGNS.candy;
    wall.uniforms.tint.value.set(a);band.uniforms.tint.value.set(b);
    shared.inks.value[0].set(p);shared.inks.value[1].set(q);shine[0].material.color.set(p);shine[1].material.color.set(q);
    vinyl.uniforms.wet.value=WET[look.carpet]??.1;vinyl.uniforms.gloss.value=.4;
    if(floorWas!==look.carpet){flooring((tiles.image as HTMLCanvasElement).getContext('2d')!,look.carpet);tiles.needsUpdate=true}
    for(const [k,all] of Object.entries(things))for(const o of all)o.visible=look.things.includes(k);
    shut.length=fixed;for(const k of look.things)if(solids[k])shut.push(...solids[k]);
    shared.stands.value.forEach((v,k)=>{const s=shut[k];if(s)v.set(...s);else v.set(99,99,99,99)});
    walkable=Array.from({length:GX*GZ},(_,c)=>free(...middle(c)));
    bend();
  }
  dress({});
  /** Around the shelves, from here to there. */
  function route(x0:number,z0:number,x1:number,z1:number):[number,number][]{
    const near=(x:number,z:number)=>{
      const c=cellOf(x,z);if(walkable[c])return c;
      let best=-1,least=1e9;
      walkable.forEach((ok,n)=>{if(!ok)return;const [a,b]=middle(n), d=(a-x)**2+(b-z)**2;if(d<least){least=d;best=n}});
      return best;
    };
    const start=near(x0,z0), end=near(x1,z1), back=new Int32Array(GX*GZ).fill(-1);
    back[start]=start;
    let edge=[start];
    while(edge.length&&back[end]<0){
      const next:number[]=[];
      for(const c of edge)for(const [dx,dz] of [[1,0],[-1,0],[0,1],[0,-1],[1,1],[1,-1],[-1,1],[-1,-1]]){
        const x=c%GX+dx, n=c+dx+dz*GX;
        if(x<0||x>=GX||n<0||n>=GX*GZ||back[n]>=0||!walkable[n]||dx&&dz&&(!walkable[c+dx]||!walkable[c+dz*GX]))continue;
        back[n]=c;next.push(n);
      }
      edge=next;
    }
    const steps:[number,number][]=[];
    if(back[end]>=0)for(let c=end;c!==start;c=back[c])steps.unshift(middle(c));
    if(free(x1,z1))steps.push([x1,z1]);
    // Straight lines wherever nothing is in the way.
    const clear=(a:[number,number],b:[number,number])=>{const d=Math.hypot(b[0]-a[0],b[1]-a[1]), k=Math.ceil(d/.12);for(let n=1;n<k;n++)if(!free(a[0]+(b[0]-a[0])*n/k,a[1]+(b[1]-a[1])*n/k))return false;return true};
    const out:[number,number][]=[];let here:[number,number]=[x0,z0];
    for(let n=0;n<steps.length;){let far=n;for(let q=steps.length-1;q>n;q--)if(clear(here,steps[q])){far=q;break}out.push(steps[far]);here=steps[far];n=far+1}
    return out;
  }
  let path:[number,number][]=[], facing:number|undefined, then:(()=>void)|undefined, stuck=0;
  const push=new Vector2(), keys=new Set<string>();
  function go(x:number,z:number,look:number|undefined,after?:()=>void){path=route(at.x,at.y,x,z);facing=look;then=after;stuck=0;if(!path.length)arrive()}
  function arrive(){const f=then;then=undefined;f?.()}
  const angle=(a:number)=>Math.atan2(Math.sin(a),Math.cos(a));

  // ---- People ----
  /** From this number on, people are here to talk. */
  const ONSTAGE=9_000_000;
  const guests=new Map<number,Guest>(), DOOR:[number,number]=[0,12.5];
  const spotAt=(n:number):[number,number]=>[1.72,[9.05,9.85,8.25,10.6][n]??7.6];
  const soft=keep(new MeshBasicMaterial({map:halo,color:'#000',transparent:true,opacity:.95,depthWrite:false,toneMapped:false})), disc=keep(new PlaneGeometry(1.05,.95).rotateX(-Math.PI/2));
  const skinned=keep(matter({paint:true,shade:true,gloss:.9,rough:.1})), touchable=keep(outline()), unseen=keep(new MeshBasicMaterial({visible:false}));
  let troupe:Cast|undefined;
  void cast().then(c=>{if(!alive)return;troupe=c;for(const g of [...c.bodies,...c.heads])keep(g);for(const g of guests.values())g.ready(c)},()=>{/* The store does without them. */});
  function enter(id:number,o:{staff?:boolean;at?:[number,number]}={}){
    if(guests.has(id))return;
    const f=figure(Math.abs(id),o.staff), start=o.at??DOOR;
    f.body.position.set(start[0],0,start[1]);f.body.rotation.y=o.at?0:0;
    const blob=new Mesh(disc,soft);blob.position.y=.012;blob.layers.set(1);blob.renderOrder=1;
    const feel=new Mesh(touchable,unseen);feel.userData={kind:'guest',n:id};f.body.add(feel,blob);scene.add(f.body);if(troupe)f.ready(troupe);
    guests.set(id,{...f,id,path:[],leaving:false,step:id*1.7,blob,pace:1.05+Math.abs(id)%5*.07,nod:0,reach:0});
  }
  const spotOf=(w:Where):[number,number,number|undefined]=>{
    if('tape' in w){const s=slots[w.tape];return [s.side.x+s.side.right[0]*s.along+s.side.n[0]*.62,s.side.z+s.side.right[1]*s.along+s.side.n[1]*.62,s.side.turn]}
    if('till' in w)return [...spotAt(w.till),-Q];
    if('stand' in w)return [STAND[0]+.2,STAND[1]+.85,.24];
    return [w.x,w.z,w.look];
  };
  function send(id:number,w:Where,after?:()=>void){
    const g=guests.get(id);if(!g||g.leaving)return;
    const [x,z,l]=spotOf(w);
    g.path=route(g.body.position.x,g.body.position.z,x,z);g.look=l;g.after=after;
    if(!g.path.length)g.path=[[g.body.position.x,g.body.position.z]];
  }
  function person(id:number,spot:number){enter(id);const g=guests.get(id)!;g.pace=1.9;send(id,{till:spot})}
  function remove(g:Guest){scene.remove(g.body);g.free();if(g.bubble){g.bubble.material.map?.dispose();g.bubble.material.dispose()}guests.delete(g.id)}
  /** What somebody has in their hand. */
  function carry(id:number,color?:string){
    const g=guests.get(id);if(!g)return;
    if(g.box){g.hand.remove(g.box);g.box=undefined}
    if(!color)return;
    const b=new Mesh(heldBox,skinned);b.raycast=()=>{};b.position.set(-.035,-.02,-.02);b.rotation.set(1.25,1.35,0);g.hand.add(b);g.box=b;
  }
  const heldBox=keep(dyed(new BoxGeometry(.19,.29,.035),'#20222c'));
  /** What someone says or wants, over their head. */
  function bubble(id:number,draw?:(c:CanvasRenderingContext2D)=>void,w=256,h=300){
    const g=guests.get(id);if(!g)return;
    if(g.bubble){g.body.remove(g.bubble);g.bubble.material.map?.dispose();g.bubble.material.dispose();g.bubble=undefined}
    if(!draw)return;
    const t=sheet(w,h,draw), s=new Sprite(new SpriteMaterial({map:t,depthTest:false,transparent:true}));
    s.scale.set(.46*w/256,.46*h/256,1);s.position.y=1.86+.23*h/256;s.userData={kind:'guest',n:id,w:.46*w/256,h:.46*h/256};s.renderOrder=5;s.layers.set(1);g.body.add(s);g.bubble=s;
  }
  const slip=(c:CanvasRenderingContext2D,w:number,h:number)=>{c.fillStyle='#fff6ea';c.fillRect(8,8,w-16,h-46);c.beginPath();c.moveTo(w/2-20,h-40);c.lineTo(w/2,h-4);c.lineTo(w/2+20,h-40);c.fill()};
  function say(id:number,text?:string){
    if(!text)return bubble(id);
    const w=text.length>3?384:170, h=text.length>3?170:200;
    bubble(id,c=>{
      slip(c,w,h);let size=w===170?120:74;c.fillStyle='#24121f';c.textAlign='center';c.textBaseline='middle';
      do c.font=`900 ${size}px Archivo, sans-serif`;while(c.measureText(text).width>w-50&&(size-=4)>20);
      c.fillText(text,w/2,(h-30)/2);
    },w,h);
  }
  async function wants(id:number,tape:number|undefined,aisle:number){
    const card=(img?:HTMLImageElement)=>(c:CanvasRenderingContext2D)=>{
      slip(c,256,300);
      if(tape===undefined){c.fillStyle='#ffb24d';c.fillRect(20,20,216,230);words(c,used[aisle].name,32,34,192,200,'#24121f',5)}
      else{if(img)pasted(c,img,60,18,136,204);else printed(c,stock[tape],60,18,136,204);words(c,stock[tape].title,18,226,220,26,'#24121f',1)}
    };
    let img:HTMLImageElement|undefined;
    const src=tape===undefined?undefined:printable(stock[tape].poster);
    if(src)try{img=await load(src)}catch{/* Words will do. */}
    if(alive&&!guests.get(id)?.leaving)bubble(id,card(img));
  }
  function leave(id:number,happy=true){
    const g=guests.get(id);if(!g||g.leaving)return;
    bubble(id);g.leaving=true;g.after=undefined;g.look=undefined;
    g.path=route(g.body.position.x,g.body.position.z,...DOOR);if(!happy)g.pace*=1.25;
  }

  // ---- One tape in hand ----
  const hand=new Group();scene.add(hand);hand.visible=false;hand.traverse(o=>o.layers.set(1));
  const heldCase=new Mesh(keep(new BoxGeometry(...BOX)),keep(matter({color:'#17131c',gloss:1})));heldCase.layers.set(1);hand.add(heldCase);
  const heldInk=keep(new MeshBasicMaterial({color:new Color(1.35,1.33,1.3)})), heldCover=new Mesh(keep(new PlaneGeometry(BOX[0]*.985,BOX[1]*.985)),heldInk);
  heldCover.position.z=BOX[2]/2+.0015;heldCover.layers.set(1);hand.add(heldCover);
  let held=-1, pulled=0, away=false;const fromAt=new Vector3(), fromTurn=new Quaternion(), toAt=new Vector3(), toTurn=new Quaternion();
  async function hold(n:number){
    if(held>=0)show(held,true);
    held=n;away=false;pulled=0;hand.visible=true;fromAt.copy(slots[n].at);fromTurn.copy(slots[n].turn);show(n,false);
    const make=(img?:HTMLImageElement)=>{heldInk.map?.dispose();heldInk.map=sheet(512,768,c=>img?pasted(c,img,0,0,512,768):printed(c,stock[n],0,0,512,768));heldInk.needsUpdate=true};
    make();
    const src=printable(stock[n].poster,'w500');
    if(src)try{const img=await load(src);if(alive&&held===n)make(img)}catch{/* The printed one stays. */}
  }
  function release(){if(held>=0){away=true;pulled=1}}
  function show(n:number,yes:boolean){if(yes)gone.delete(n);else gone.add(n);put(n)}

  // ---- Fingers and keys ----
  const ray=new Raycaster(), pointer=new Vector2();ray.layers.enable(1);
  // The racks stop a finger, without being seen.
  const ghost=keep(new MeshBasicMaterial({visible:false}));
  const racks=[...[-RACK.x,RACK.x].map(x=>put3(new BoxGeometry(.6,RACK.top,RACK.to-RACK.from),ghost,x,RACK.top/2,(RACK.to+RACK.from)/2)),put3(new BoxGeometry(.6,.9,4),ghost,TILL,.45,9)];
  let down:{id:number;x:number;y:number;moved:boolean;yaw:number;pitch:number}|undefined;
  const pressed=(e:PointerEvent)=>{
    if(down)return;
    canvas.setPointerCapture(e.pointerId);down={id:e.pointerId,x:e.clientX,y:e.clientY,moved:false,yaw,pitch};
  };
  const dragged=(e:PointerEvent)=>{
    if(!down||e.pointerId!==down.id)return;
    const dx=e.clientX-down.x, dy=e.clientY-down.y;
    if(!down.moved&&Math.hypot(dx,dy)<9)return;
    down.moved=true;facing=undefined;
    const k=2.6/Math.min(canvas.clientWidth,canvas.clientHeight*1.2);
    yaw=down.yaw+dx*k;pitch=Math.max(-.95,Math.min(.6,down.pitch+dy*k));
  };
  const lifted=(e:PointerEvent)=>{
    if(!down||e.pointerId!==down.id)return;
    const tap=!down.moved;down=undefined;
    if(!tap)return;
    const box=canvas.getBoundingClientRect();
    touch((e.clientX-box.left)/box.width*2-1,1-(e.clientY-box.top)/box.height*2);
  };
  /** What is there. A finger is wider than the gap between two tapes, so just beside something counts too. */
  function touch(x:number,y:number){
    const px=2/canvas.clientHeight, around=[[0,0]];
    for(const far of [14,28])for(let k=0;k<8;k++)around.push([Math.cos(k*.785)*far*px/eye.aspect,Math.sin(k*.785)*far*px]);
    for(const [dx,dy] of around){
      pointer.set(x+dx,y+dy);
      ray.setFromCamera(pointer,eye);
      const hits=ray.intersectObjects([cases,...racks,...boards.filter(Boolean),machine,bin,computer,floor,...(stand.visible?[stand]:[]),...frames.filter(f=>f.g.visible).map(f=>f.g),...[...guests.values()].map(g=>g.body)],true);
      const h=hits.find(h=>h.object!==cases||h.instanceId!==undefined&&!gone.has(whose[h.instanceId]));
      if(!h)continue;
      if(h.object===cases)return on.tap({kind:'tape',n:whose[h.instanceId!]});
      if(h.object===floor){if(dx||dy)continue;on.moved?.();return go(h.point.x,h.point.z,undefined)}
      const {kind,n}=h.object.userData as Target&{n:number};
      if(kind)return on.tap({kind,n} as Target);
    }
  }
  const WALK:Record<string,[number,number]>={KeyW:[0,-1],ArrowUp:[0,-1],KeyS:[0,1],ArrowDown:[0,1],KeyA:[-1,0],KeyD:[1,0]};
  const typed=(e:KeyboardEvent)=>{
    if((e.target as HTMLElement).closest?.('input,select,textarea')||e.metaKey||e.ctrlKey||e.altKey)return;
    if(WALK[e.code]||e.code==='ArrowLeft'||e.code==='ArrowRight'){keys.add(e.code);e.preventDefault()}
    else if((e.code==='KeyE'||e.code==='Enter')&&!(e.target as HTMLElement).closest?.('button,a')&&!e.repeat)touch(0,0);
  };
  const let_go=(e:KeyboardEvent)=>keys.delete(e.code), blurred=()=>keys.clear();
  canvas.addEventListener('pointerdown',pressed);canvas.addEventListener('pointermove',dragged);canvas.addEventListener('pointerup',lifted);
  const dropped=()=>{down=undefined};canvas.addEventListener('pointercancel',dropped);
  addEventListener('keydown',typed);addEventListener('keyup',let_go);addEventListener('blur',blurred);
  const size=()=>{
    const w=canvas.clientWidth||1, h=canvas.clientHeight||1;
    gl.setSize(w,h,false);eye.aspect=w/h;
    // A tall screen sees more of the shelves up and down, so it isn't a keyhole.
    eye.fov=w<h?Math.min(82,2*Math.atan(Math.tan(.47)/(w/h))*57.3):64;eye.updateProjectionMatrix();
    const wide=w<h?.46:.6;sign.scale.setScalar(wide);behind.scale.setScalar(wide);
    const k=gl.getPixelRatio(), low=sharp>1?.5:.3;ground.setSize(Math.max(64,Math.round(w*k*low)),Math.max(64,Math.round(h*k*low)));vinyl.uniforms.screen.value.set(Math.floor(w*k),Math.floor(h*k));film.size(Math.floor(w*k),Math.floor(h*k));
  };
  const watch=new ResizeObserver(size);watch.observe(canvas);size();

  // ---- Every frame ----
  let frame=0, last=performance.now(), bob=0, lit=-1, each:((dt:number)=>void)|undefined, fps=60, slow=0;
  const v=new Vector3(), dir=new Vector3(), flip=new Matrix4().makeScale(1,-1,1), under=new PerspectiveCamera();
  under.matrixAutoUpdate=false;under.matrixWorldAutoUpdate=false;
  const dust=(()=>{
    const g=keep(new BufferGeometry()), n=still?0:150, p=new Float32Array(n*3);for(let k=0;k<n;k++){p[k*3]=(Math.random()-.5)*WIDE;p[k*3+1]=Math.random()*HIGH;p[k*3+2]=(Math.random()-.5)*DEEP}
    g.setAttribute('position',new BufferAttribute(p,3));const m2=new Points(g,keep(new PointsMaterial({map:halo,color:'#cfe0ff',size:.022,transparent:true,opacity:.4,depthWrite:false,blending:AdditiveBlending})));m2.layers.set(1);m2.frustumCulled=false;scene.add(m2);return m2;
  })();
  const began=performance.now();
  let vx=0, vz=0, pace=0, spin=0, was=yaw, foot=0, tread:(()=>void)|undefined, dusk=0, dark=0;
  function draw(now:number){
    frame=requestAnimationFrame(draw);
    const spent=(now-last)/1000, dt=Math.min(.1,spent);last=now;
    fps+=(1/Math.max(spent,.001)-fps)*Math.min(.5,Math.max(.03,spent*1.5));
    // A phone that can't keep up gets fewer pixels, and then a floor without reflections.
    slow=fps<34?slow+Math.min(1,spent):0;
    if(sharp&&slow>2.5&&now-began>4000){sharp--;slow=0;fps=60;gl.setPixelRatio(Math.min(devicePixelRatio,1.75)*(sharp?.75:.6));if(!sharp)vinyl.uniforms.wet.value=0;size()}
    each?.(dt);
    if(keys.has('ArrowLeft'))yaw+=dt*1.9;
    if(keys.has('ArrowRight'))yaw-=dt*1.9;
    let sx=push.x, sz=push.y;
    for(const k of keys)if(WALK[k]){sx+=WALK[k][0];sz+=WALK[k][1]}
    const long=Math.hypot(sx,sz);let gone_=0;
    if(long>.08){path=[];then=undefined;facing=undefined;on.moved?.()}
    {
      const k=long>.08?speed*Math.min(1,long)/long:0, c=Math.cos(yaw), s=Math.sin(yaw), soon=still?1:Math.min(1,dt*(k?9:12));
      vx+=((sx*c+sz*s)*k-vx)*soon;vz+=((sz*c-sx*s)*k-vz)*soon;
    }
    if(path.length){
      vx=vz=0;
      let rest=0, px=at.x, pz=at.y;for(const [x,z] of path){rest+=Math.hypot(x-px,z-pz);px=x;pz=z}
      pace=still?1:Math.min(1,pace+dt*3.2,.3+rest*1.5);
      const [x,z]=path[0], dx=x-at.x, dz=z-at.y, d=Math.hypot(dx,dz), step=speed*1.25*dt*pace;
      if(d<=step){at.set(x,z);path.shift();if(!path.length)arrive()}
      else{at.x+=dx/d*step;at.y+=dz/d*step}
      gone_=Math.min(d,step);
      if(!down&&d>.3&&(path.length>1||facing===undefined))yaw+=angle(Math.atan2(-dx,-dz)-yaw)*Math.min(1,dt*5);
      if((stuck+=dt)>14){path=[];arrive()}
    }else{
      pace=0;
      if(Math.abs(vx)+Math.abs(vz)>.02){const x=at.x, z=at.y;if(free(at.x+vx*dt,at.y))at.x+=vx*dt;else vx=0;if(free(at.x,at.y+vz*dt))at.y+=vz*dt;else vz=0;gone_=Math.hypot(at.x-x,at.y-z)}
    }
    if(down?.moved){if(dt>0)spin+=(Math.max(-5,Math.min(5,angle(yaw-was)/dt))-spin)*.4}
    else if(facing!==undefined||path.length||still)spin=0;
    else if(Math.abs(spin)>.02){yaw+=spin*dt;spin*=Math.exp(-dt*6)}
    was=yaw;
    if(facing!==undefined&&path.length<2&&!down){
      const off=angle(facing-yaw);yaw+=off*Math.min(1,dt*7);pitch+=(-.04-pitch)*Math.min(1,dt*5);
      if(Math.abs(off)<.01&&!path.length)facing=undefined;
    }
    bob+=gone_*5.2;
    if(Math.floor((bob+1.57)/6.283)!==foot){foot=Math.floor((bob+1.57)/6.283);if(gone_)tread?.()}
    eye.position.set(at.x,EYE+(still?0:Math.sin(bob)*.016),at.y);eye.rotation.set(pitch,yaw,0,'YXZ');
    for(const g of guests.values()){
      const p=g.body.position, next=g.path[0];
      let going=false;
      if(next){
        const dx=next[0]-p.x, dz=next[1]-p.z, d=Math.hypot(dx,dz), step=(g.leaving?g.pace*1.1:g.pace)*dt;
        // Nobody walks through whoever is playing.
        const near=Math.hypot(at.x-p.x,at.y-p.z)<.62&&(at.x-p.x)*dx+(at.y-p.z)*dz>0&&!g.leaving&&(g.nod+=dt)<3;
        if(d<=step){g.path.shift();if(!g.path.length&&!g.leaving){g.nod=0;const f=g.after;g.after=undefined;f?.()}}
        else if(!near){p.x+=dx/d*step;p.z+=dz/d*step;going=true}
        if(d>.02)g.body.rotation.y+=angle(Math.atan2(-dx,-dz)-g.body.rotation.y)*Math.min(1,dt*7);
        g.step+=dt*(going?g.pace*4.5:0);
      }else if(g.leaving){remove(g);continue}
      else g.body.rotation.y+=angle((g.look??Math.atan2(p.x-at.x,p.z-at.y))-g.body.rotation.y)*Math.min(1,dt*4);
      // At a shelf a hand goes up to it now and then.
      const reaching=!going&&!g.box&&g.look!==undefined&&g.id<ONSTAGE&&Math.sin(now/1700+g.id*2.1)>.1?1:0;g.reach+=(reaching-g.reach)*Math.min(1,dt*3);
      const near=Math.hypot(at.x-p.x,at.y-p.z)<4.5;
      g.pose({going,step:g.step,now,eyes:near&&(!g.look||g.id>=ONSTAGE)?eye.position:undefined,carry:!!g.box,reach:g.reach,still});
      p.y=0;
      if(g.bubble){const u=g.bubble.userData as {w:number;h:number}, k=Math.min(1.5,Math.max(.5,Math.hypot(at.x-p.x,at.y-p.z)/3.4));g.bubble.scale.set(u.w*k,u.h*k,1);g.bubble.position.y=1.85+u.h*k/2}
      // Nobody is seen from the inside.
      g.body.visible=Math.hypot(at.x-p.x,at.y-p.z)>.48;
    }
    if(held>=0){
      pulled=Math.max(0,Math.min(1,pulled+(away?-dt:dt)*(still?99:2.4)));
      const t=ease(pulled), tall=eye.aspect<1;
      dir.set(0,tall?.085:.02,tall?-.72:-.84).applyQuaternion(eye.quaternion);toAt.copy(eye.position).add(dir);
      if(!tall){v.set(-.24,0,0).applyQuaternion(eye.quaternion);toAt.add(v)}
      toTurn.copy(eye.quaternion).multiply(sway.setFromAxisAngle(up,still?0:Math.sin(now/900)*.16));
      hand.position.lerpVectors(fromAt,toAt,t);hand.quaternion.slerpQuaternions(fromTurn,toTurn,t);
      if(away&&!pulled){hand.visible=false;show(held,true);held=-1}
    }
    boards.forEach((b,n)=>{if(b)b.scale.setScalar(n===lit&&!still?1.1+Math.sin(now/130)*.07:n===lit?1.14:1)});
    lamp.visible=winding?Math.sin(now/60)>0:true;
    if(dusk!==dark){
      dusk=still?dark:dusk+Math.sign(dark-dusk)*Math.min(Math.abs(dark-dusk),dt*.6);
      // One light stays on by the counter, and the sign.
      TUBES.forEach((t,k)=>shared.tubes.value[k].z=t[2]*(1-(k===10?.55:.96)*dusk));shared.ambient.value.set('#5a6480').multiplyScalar(1-.62*dusk);hum.uniforms.power.value=2.6*(1-.9*dusk);
    }
    if(!still){
      // One tube at the back has been meaning to go for weeks.
      const bad=Math.sin(now/97)*Math.sin(now/31)>.55&&Math.sin(now/2600)>.2?.35:1;shared.tubes.value[4].z=TUBES[4][2]*bad*(1-.96*dusk);
      const hum2=.14+Math.sin(now/1300)*.015+(Math.sin(now/53)>.985?-.06:0);shine[0].material.opacity=shine[1].material.opacity=hum2;
      dust.position.set(Math.sin(now/9000)*.4,Math.sin(now/7000)*.15,Math.cos(now/11000)*.4);
    }
    if(stale.size&&now-sent>420){sent=now;const t=stale.values().next().value!;stale.delete(t);t.needsUpdate=true}
    if(!still&&Math.floor(now/110)!==Math.floor((now-dt*1000)/110)){
      const c=(screen.image as HTMLCanvasElement).getContext('2d')!, hue=now/40%360;
      c.fillStyle=`hsl(${hue} 60% 26%)`;c.fillRect(0,0,64,48);c.fillStyle=`hsl(${hue+150} 75% 58%)`;c.beginPath();c.arc(32+Math.sin(now/700)*17,25+Math.cos(now/500)*9,9,0,7);c.fill();
      for(let y=0;y<48;y+=3){c.fillStyle='#0004';c.fillRect(0,y,64,1)}
      screen.needsUpdate=true;
    }
    if(vinyl.uniforms.wet.value>.02&&pitch<.45){
      // The room once more, upside down, for the floor to show.
      eye.updateMatrixWorld();under.projectionMatrix.copy(eye.projectionMatrix);under.projectionMatrixInverse.copy(eye.projectionMatrixInverse);
      under.matrixWorld.multiplyMatrices(flip,eye.matrixWorld);under.matrixWorldInverse.multiplyMatrices(eye.matrixWorldInverse,flip);
      gl.setRenderTarget(ground);gl.clear();gl.render(scene,under);gl.setRenderTarget(null);
    }
    film.render(scene,eye);
  }
  const sway=new Quaternion(), up=new Vector3(0,1,0);let winding=false;
  // Once right away, so the first tap already knows where everything is.
  draw(performance.now());
  const awake=()=>{cancelAnimationFrame(frame);if(!document.hidden){last=performance.now();frame=requestAnimationFrame(draw)}};
  document.addEventListener('visibilitychange',awake);

  /** Where someone stands to see something, and which way they look. */
  function before(t:Target):[number,number,number]{
    const tall=eye.aspect<1;
    if(t.kind==='tape'||t.kind==='aisle'){
      const s=t.kind==='tape'?slots[t.n].side:sides[t.n], along=t.kind==='tape'?slots[t.n].along:0, off=t.kind==='tape'?(tall?1.45:1.15):1.85;
      return [s.x+s.right[0]*along+s.n[0]*off,s.z+s.right[1]*along+s.n[1]*off,s.turn];
    }
    if(t.kind==='bin')return [-2.7,10.9,Math.PI];
    if(t.kind==='rewinder')return [3.5,7.65,Q];
    if(t.kind==='computer')return [3.45,10.4,Q];
    if(t.kind==='stand')return [STAND[0]+.32,STAND[1]+(tall?1.55:1.3),.24];
    if(t.kind==='frame'){const [x,z,turn]=FRAMES[t.n];return [x+Math.sin(turn)*1.7,z+Math.cos(turn)*1.7,turn]}
    const g=guests.get(t.n)?.body.position;
    // Behind the counter is where people come. Anyone else is met where they are.
    if(!g||g.x>1.3&&g.z>7.2&&g.z<11.4)return [3.95,g?Math.min(10.6,Math.max(7.6,g.z)):9,Q];
    const dx=at.x-g.x, dz=at.y-g.z, d=Math.hypot(dx,dz)||1;return [g.x+dx/d*1.35,g.z+dz/d*1.35,Math.atan2(dx,dz)];
  }
  return {
    stock, aisleOf:(n:number)=>slots[n].aisle, count:N, aisles:used,
    /** Walks up to something, then does it. Close enough already is close enough. */
    visit(t:Target,after:()=>void){go(...before(t),after)},
    hold,release,get held(){return held},
    show,shown:(n:number)=>!gone.has(n),
    /** How many of its three copies are out. */
    out(n:number,k:number){if((short.get(n)??0)!==k){short.set(n,k);put(n)}},
    person,wants,leave,has:(id:number)=>guests.has(id),
    enter,send,carry,say,dress,feature,gallery,
    get people(){return [...guests.keys()]}, leaving:(id:number)=>!!guests.get(id)?.leaving,
    clear(only?:(id:number)=>boolean){for(const g of [...guests.values()])if(!only||only(g.id))remove(g)},
    every(f?:(dt:number)=>void){each=f},
    /** Called at every step of whoever is playing. */
    steps(f?:()=>void){tread=f},
    /** The lights go down, and up again. */
    night(yes:boolean){dark=yes?1:0},
    push(x:number,z:number){push.set(x,z)},
    quick(k:number){speed=2.5*k},
    light(n:number){lit=n}, returns(any:boolean){waiting.visible=any}, wind(yes:boolean){winding=yes}, popcorn(yes:boolean){corn.visible=yes},
    get view():View{return {x:at.x,z:at.y,yaw,pitch}},
    set view(v2:View){at.set(v2.x,v2.z);yaw=v2.yaw;pitch=v2.pitch;path=[];facing=undefined},
    get fps(){return fps}, get work(){return gl.info.render},
    close(){
      alive=false;cancelAnimationFrame(frame);watch.disconnect();document.removeEventListener('visibilitychange',awake);
      canvas.removeEventListener('pointerdown',pressed);canvas.removeEventListener('pointermove',dragged);canvas.removeEventListener('pointerup',lifted);canvas.removeEventListener('pointercancel',dropped);
      removeEventListener('keydown',typed);removeEventListener('keyup',let_go);removeEventListener('blur',blurred);
      for(const g of [...guests.values()])remove(g);
      heldInk.map?.dispose();for(const t of trash)t.dispose();film.dispose();cases.dispose();for(const c of covers)c.mesh.dispose();gl.dispose();
    },
  };
}
export type Store = ReturnType<typeof openStore>;
