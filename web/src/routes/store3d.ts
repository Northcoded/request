// The Video Store as a room. Drawn with three.js and loaded only when someone walks in.
// It knows where things are and how they look. What they mean is up to whoever opens it.
import {
  AmbientLight, BoxGeometry, CanvasTexture, CapsuleGeometry, Color, DoubleSide, Fog, Group, HemisphereLight, InstancedBufferAttribute, InstancedMesh,
  Matrix4, Mesh, MeshBasicMaterial, MeshLambertMaterial, type Object3D, PerspectiveCamera, PlaneGeometry, PointLight, Quaternion, Raycaster, RepeatWrapping, Scene, SphereGeometry,
  Sprite, SpriteMaterial, SRGBColorSpace, type Texture, Vector2, Vector3, WebGLRenderer, AdditiveBlending,
} from 'three';
import { printable } from './shelfWindow';

export type Stock = {id:string;title:string;year?:number;poster?:string};
export type Aisle = {name:string;items:Stock[]};
export type Target = {kind:'tape';n:number}|{kind:'aisle';n:number}|{kind:'guest';n:number}|{kind:'bin'}|{kind:'rewinder'};
export type View = {x:number;z:number;yaw:number;pitch:number};

const WIDE=17, DEEP=23, HIGH=3.3, EYE=1.58, COLS=8, ROWS=3, STEP=.44, BOX:[number,number,number]=[.3,.46,.07], UNIT=COLS*STEP+.16;
const HUES=[330,22,265,190,350,45,155,290,210,8];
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

type Side = {aisle:number;x:number;z:number;/** 1 faces the door, -1 the back. */face:number;y?:number};
type Slot = {aisle:number;at:Vector3;turn:Quaternion;stand:[number,number]};
type Guest = {id:number;body:Group;path:[number,number][];leaving:boolean;bubble?:Sprite;spot:number;step:number;legs:Object3D[]};

export function openStore(canvas:HTMLCanvasElement,aisles:Aisle[],on:{tap:(t:Target)=>void;moved?:()=>void},from?:View,still=false,name='Video Store'){
  const gl=new WebGLRenderer({canvas,antialias:devicePixelRatio<2,powerPreference:'high-performance'});
  gl.setPixelRatio(Math.min(devicePixelRatio,2));
  const scene=new Scene(), night=new Color('#150612');
  scene.background=night;scene.fog=new Fog(night,18,42);
  const eye=new PerspectiveCamera(70,1,.05,60);
  const trash:{dispose:()=>void}[]=[];
  const keep=<T extends {dispose:()=>void}>(x:T)=>{trash.push(x);return x};
  const lam=(color:string,more={})=>keep(new MeshLambertMaterial({color,...more}));
  const block=(w:number,h:number,d:number,m:MeshLambertMaterial|MeshBasicMaterial,x:number,y:number,z:number,into:Object3D=scene)=>{
    const mesh=new Mesh(keep(new BoxGeometry(w,h,d)),m);mesh.position.set(x,y,z);into.add(mesh);return mesh;
  };
  // ---- The room ----
  scene.add(new HemisphereLight('#ffe9d6','#8a3f70',2.5),new AmbientLight('#ffd9ee',1.15));
  for(const [x,z,color,power] of [[0,9,'#ffb24d',26],[4.6,5,'#ffe2c4',14],[0,-9,'#ff4fa8',30],[-6,-2,'#8f7bff',14]] as const){
    const l=new PointLight(color,power,13,1.7);l.position.set(x,2.7,z);scene.add(l);
  }
  const rug=keep(sheet(512,512,c=>{
    c.fillStyle='#2a1030';c.fillRect(0,0,512,512);
    let n=5;const roll=()=>(n=(n*16807)%2147483647)/2147483647;
    for(let k=0;k<90;k++){
      c.save();c.translate(roll()*512,roll()*512);c.rotate(roll()*6.3);
      c.strokeStyle=c.fillStyle=['#ff4fa8','#ffb24d','#46c8c0','#6c5ae0'][k%4]+'b0';c.lineWidth=5;
      if(k%3===0){c.beginPath();c.moveTo(-14,9);c.lineTo(0,-13);c.lineTo(14,9);c.closePath();c.fill()}
      else if(k%3===1){c.beginPath();for(let q=0;q<5;q++)c.lineTo(-22+q*11,q%2?-7:7);c.stroke()}
      else{c.beginPath();c.arc(0,0,8,0,4.4);c.stroke()}
      c.restore();
    }
  }));
  rug.wrapS=rug.wrapT=RepeatWrapping;rug.repeat.set(WIDE/3.4,DEEP/3.4);
  const floor=new Mesh(keep(new PlaneGeometry(WIDE,DEEP)),keep(new MeshLambertMaterial({map:rug})));
  floor.rotation.x=-Math.PI/2;scene.add(floor);
  const tiles=keep(sheet(256,256,c=>{c.fillStyle='#5b4163';c.fillRect(0,0,256,256);c.strokeStyle='#3a2745';c.lineWidth=5;c.strokeRect(0,0,256,256)}));
  tiles.wrapS=tiles.wrapT=RepeatWrapping;tiles.repeat.set(WIDE/1.2,DEEP/1.2);
  const roof=new Mesh(keep(new PlaneGeometry(WIDE,DEEP)),keep(new MeshLambertMaterial({map:tiles})));
  roof.rotation.x=Math.PI/2;roof.position.y=HIGH;scene.add(roof);
  const tube=keep(new MeshBasicMaterial({color:'#fff1e0'}));
  for(const x of [-5.6,0,5.6])for(const z of [-7.5,-2.5,2.5,7.5])block(1.5,.04,.34,tube,x,HIGH-.03,z);
  const paint=lam('#9a3a7d'), trim=lam('#ffb24d'), dark=lam('#24121f'), wood=lam('#5c2f50'), glass=keep(new MeshBasicMaterial({color:'#0a0716'}));
  block(WIDE,HIGH,.2,paint,0,HIGH/2,-DEEP/2);block(.2,HIGH,DEEP,paint,-WIDE/2,HIGH/2,0);block(.2,HIGH,DEEP,paint,WIDE/2,HIGH/2,0);block(WIDE,HIGH,.2,glass,0,HIGH/2,DEEP/2);
  for(const s of [-1,1])block(.05,.12,DEEP,trim,s*(WIDE/2-.12),2.62,0);
  block(WIDE,.12,.05,trim,0,2.62,-DEEP/2+.13);
  // The street outside: a few lights through the window, and the door.
  const street=keep(sheet(1024,256,c=>{
    const g=c.createLinearGradient(0,0,0,256);g.addColorStop(0,'#0b0720');g.addColorStop(1,'#2a1238');c.fillStyle=g;c.fillRect(0,0,1024,256);
    let n=9;const roll=()=>(n=(n*16807)%2147483647)/2147483647;
    for(let k=0;k<70;k++){const r=4+roll()*16, x=roll()*1024, y=90+roll()*130, l=c.createRadialGradient(x,y,0,x,y,r);l.addColorStop(0,['#ffd08a','#ff6a8a','#9ad0ff'][k%3]);l.addColorStop(1,'#0000');c.fillStyle=l;c.fillRect(x-r,y-r,r*2,r*2)}
    c.fillStyle='#24121f';for(let k=0;k<=8;k++)c.fillRect(k*128-5,0,10,256);
    c.fillStyle='#ffb24d';c.fillRect(462,60,100,196);c.fillStyle='#160a20';c.fillRect(470,68,84,188);c.fillStyle='#ffb24d';c.fillRect(540,160,7,34);
  }));
  const front=new Mesh(keep(new PlaneGeometry(WIDE,HIGH)),keep(new MeshBasicMaterial({map:street})));
  front.position.set(0,HIGH/2,DEEP/2-.12);front.rotation.y=Math.PI;scene.add(front);

  // ---- Lettering ----
  const glow=(x:number,y:number,z:number,w:number,h:number,color:string,power=.5)=>{
    const s=new Sprite(keep(new SpriteMaterial({map:halo,color,blending:AdditiveBlending,transparent:true,opacity:power,depthWrite:false})));
    s.position.set(x,y,z);s.scale.set(w,h,1);scene.add(s);return s;
  };
  const halo=keep(sheet(128,128,c=>{const g=c.createRadialGradient(64,64,0,64,64,64);g.addColorStop(0,'#fff');g.addColorStop(.4,'#fff5');g.addColorStop(1,'#fff0');c.fillStyle=g;c.fillRect(0,0,128,128)}));
  const neon=keep(sheet(1024,256,c=>{
    c.font='900 150px Archivo, sans-serif';c.textAlign='center';c.textBaseline='middle';
    // The first half of the name in pink, the rest in amber.
    const all=name.toUpperCase().split(/\s+/).filter(Boolean), cut=Math.ceil(all.length/2), parts=[all.slice(0,cut).join(' '),all.slice(cut).join(' ')].filter(Boolean);
    const gap=46, wide=parts.map(t=>c.measureText(t).width), fit=Math.min(1,(960-gap*(parts.length-1))/wide.reduce((a,b)=>a+b,0));
    c.translate(512,132);c.scale(fit,Math.max(fit,.62));c.textAlign='left';
    let x=-(wide.reduce((a,b)=>a+b,0)+gap*(parts.length-1))/2;
    parts.forEach((text,n)=>{
      const gas=n?'#ffb24d':'#ff4fa8';
      c.lineJoin='round';c.strokeStyle=gas;
      for(const [blur,width] of [[34,10],[14,8],[5,6]]){c.shadowColor=gas;c.shadowBlur=blur;c.lineWidth=width;c.strokeText(text,x,0)}
      c.shadowBlur=0;c.strokeStyle='#fff4ec';c.lineWidth=3.4;c.strokeText(text,x,0);
      x+=wide[n]+gap;
    });
  }));
  const sign=new Mesh(keep(new PlaneGeometry(6,1.5)),keep(new MeshBasicMaterial({map:neon,transparent:true,depthWrite:false})));
  sign.position.set(0,2.86,6.1);sign.scale.setScalar(.72);scene.add(sign);
  const behind=sign.clone();behind.rotation.y=Math.PI;behind.position.z-=.04;scene.add(behind);
  for(const x of [-1.9,1.9])block(.02,.3,.02,dark,x,HIGH-.12,6.08);
  const shine=glow(0,2.86,6.05,6.4,2.2,'#ff4fa8',.4);

  // ---- Shelves ----
  // Two rows of three units, each with a front and a back, and one long wall behind them. An aisle takes a whole side.
  const sides:Side[]=[], shut:[number,number,number,number][]=[];
  const place=(x:number,z:number,face:number,y?:number)=>{if(sides.length<aisles.length)sides.push({aisle:sides.length,x,z,face,y})};
  const zs=[3.1,-.9,-4.9], xs=[-4.7,0,4.7];
  for(const z of zs)for(const x of xs)place(x,z,1);
  for(const x of xs)place(x,-DEEP/2+.34,1);
  for(const z of zs)for(const x of xs)place(x,z,-1);
  const used=aisles.slice(0,sides.length);
  const slots:Slot[]=[], stock:Stock[]=[], first:number[]=[];
  const tilt=(face:number)=>new Quaternion().setFromAxisAngle(new Vector3(0,1,0),face>0?0:Math.PI).multiply(new Quaternion().setFromAxisAngle(new Vector3(1,0,0),-.13));
  const solid:Mesh[]=[];
  for(const x of xs)for(const z of zs)if(sides.some(s=>s.x===x&&s.z===z)){
    solid.push(block(UNIT,1.98,.08,wood,x,.99,z),block(UNIT+.06,.14,.86,dark,x,.07,z));
    for(const s of [-1,1])block(.05,1.98,.5,dark,x+s*UNIT/2,.99,z);
    for(let r=0;r<ROWS;r++)block(UNIT,.035,.62,trim,x,.26+r*.57,z);
    shut.push([x-UNIT/2,x+UNIT/2,z-.43,z+.43]);
  }
  for(const x of xs)if(sides.some(s=>s.x===x&&s.z<-9)){
    for(let r=0;r<ROWS;r++)block(UNIT,.035,.36,trim,x,.26+r*.57,-DEEP/2+.28);
    shut.push([x-UNIT/2,x+UNIT/2,-DEEP/2,-DEEP/2+.6]);
  }
  const boards:Mesh[]=[];
  for(const s of sides){
    first[s.aisle]=slots.length;
    const off=s.z<-9?.02:.2;
    const few=used[s.aisle].items.length<=COLS;
    used[s.aisle].items.slice(0,COLS*ROWS).forEach((i,n)=>{
      // One short row stands at eye level.
      const col=n%COLS, row=Math.floor(n/COLS)+(few?1:0), x=s.x+s.face*(col-(COLS-1)/2)*STEP;
      slots.push({aisle:s.aisle,at:new Vector3(x,.26+.02+BOX[1]/2+(ROWS-1-row)*.57,s.z+s.face*off),turn:tilt(s.face),stand:[x,s.z+s.face*1.45]});
      stock.push(i);
    });
    const art=keep(sheet(1024,150,c=>{c.fillStyle='#ffb24d';c.fillRect(0,0,1024,150);words(c,used[s.aisle].name,30,24,964,112,'#24121f',1)}));
    const board=new Mesh(keep(new BoxGeometry(UNIT*.86,.42,.06)),[dark,dark,dark,dark,keep(new MeshBasicMaterial({map:art})),dark]);
    board.position.set(s.x,2.24,s.z+s.face*(s.z<-9?.05:.12));board.rotation.y=s.face>0?0:Math.PI;
    board.userData={kind:'aisle',n:s.aisle};scene.add(board);boards[s.aisle]=board;
  }
  // Every box in one go, and every cover from a few large sheets.
  const N=slots.length, hide=new Matrix4().makeScale(0,0,0), cases=new InstancedMesh(keep(new BoxGeometry(...BOX)),keep(new MeshLambertMaterial({color:'#fff'})),Math.max(1,N));
  const ACROSS=14, DOWN=9, CW=146, CH=224, PER=ACROSS*DOWN;
  const covers:{mesh:InstancedMesh;ink:CanvasRenderingContext2D;map:CanvasTexture}[]=[];
  for(let k=0;k<Math.ceil(N/PER);k++){
    const count=Math.min(PER,N-k*PER);
    let ink!:CanvasRenderingContext2D;
    const map=keep(sheet(2048,2048,c=>{ink=c}));
    const plane=keep(new PlaneGeometry(BOX[0]*.97,BOX[1]*.975)), cell=new Float32Array(count*2);
    for(let n=0;n<count;n++){cell[n*2]=n%ACROSS*CW/2048;cell[n*2+1]=1-(Math.floor(n/ACROSS)+1)*CH/2048}
    plane.setAttribute('cell',new InstancedBufferAttribute(cell,2));
    const material=keep(new MeshBasicMaterial({map}));
    material.onBeforeCompile=s=>{
      s.vertexShader=s.vertexShader.replace('#include <common>','#include <common>\nattribute vec2 cell;')
        .replace('#include <uv_vertex>',`vMapUv=cell+uv*vec2(${(CW/2048).toFixed(6)},${(CH/2048).toFixed(6)});`);
    };
    const mesh=new InstancedMesh(plane,material,count);
    mesh.frustumCulled=false;scene.add(mesh);covers.push({mesh,ink,map});
  }
  cases.frustumCulled=false;scene.add(cases);
  const m=new Matrix4(), one=new Vector3(1,1,1), ahead=new Vector3(), tone=new Color();
  const gone=new Set<number>();
  function put(n:number){
    const s=slots[n], c=covers[Math.floor(n/PER)];
    if(gone.has(n)){cases.setMatrixAt(n,hide);c.mesh.setMatrixAt(n%PER,hide)}
    else{
      cases.setMatrixAt(n,m.compose(s.at,s.turn,one));
      ahead.set(0,0,BOX[2]/2+.003).applyQuaternion(s.turn).add(s.at);
      c.mesh.setMatrixAt(n%PER,m.compose(ahead,s.turn,one));
    }
    cases.instanceMatrix.needsUpdate=true;c.mesh.instanceMatrix.needsUpdate=true;
  }
  const corner=(n:number):[number,number]=>[n%PER%ACROSS*CW,Math.floor(n%PER/ACROSS)*CH];
  slots.forEach((_,n)=>{
    cases.setColorAt(n,tone.setHSL(HUES[seed(stock[n].title)%HUES.length]/360,.35,.13));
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

  // ---- The counter ----
  const till=new Group();scene.add(till);
  block(5,1.02,.75,wood,4.7,.51,8.3,till);block(5.2,.07,.95,trim,4.7,1.05,8.3,till);
  shut.push([2.1,7.3,7.8,8.8]);
  block(.55,.4,.45,lam('#d9cbb8'),6.5,1.29,8.3,till);block(.42,.28,.03,keep(new MeshBasicMaterial({color:'#46c8c0'})),6.5,1.31,8.06,till);
  const machine=block(.62,.24,.46,lam('#3b3340'),2.75,1.2,8.3,till);machine.userData={kind:'rewinder'};
  const lamp=block(.3,.05,.02,keep(new MeshBasicMaterial({color:'#ff4fa8'})),2.75,1.22,8.06,till);
  const tag=(text:string,x:number,y:number,z:number,w:number,turn=0,ink='#24121f',paper='#fff6ea')=>{
    const t=keep(sheet(512,128,c=>{c.fillStyle=paper;c.fillRect(0,0,512,128);words(c,text,24,24,464,90,ink,1)}));
    const p=new Mesh(keep(new PlaneGeometry(w,w/4)),keep(new MeshBasicMaterial({map:t,side:DoubleSide})));p.position.set(x,y,z);p.rotation.y=turn;scene.add(p);return p;
  };
  tag('Rewinder',2.75,.72,7.91,.8,Math.PI);
  const bin=block(.95,1.05,.75,lam('#ff4fa8'),-3.4,.525,9.6);bin.userData={kind:'bin'};
  block(.7,.1,.05,dark,-3.4,.86,9.21);tag('Returns',-3.4,.55,9.21,.8,Math.PI);
  shut.push([-3.9,-2.9,9.2,10]);
  const waiting=block(.28,.07,.44,dark,-3.4,1.09,9.6);waiting.visible=false;
  // A television over the counter, always on.
  block(1.15,.85,.6,dark,6.9,2.55,10.4);
  const screen=keep(sheet(64,48,()=>{}));const tv=new Mesh(keep(new PlaneGeometry(.95,.68)),keep(new MeshBasicMaterial({map:screen})));
  tv.position.set(6.9,2.57,10.09);tv.rotation.y=Math.PI;scene.add(tv);
  // Popcorn by the door, for those who earned it.
  const corn=new Group();corn.visible=false;scene.add(corn);
  block(.8,.8,.6,lam('#d8362f'),-6.6,.4,9.6,corn);block(.7,.75,.5,keep(new MeshBasicMaterial({color:'#ffe08a',transparent:true,opacity:.55})),-6.6,1.18,9.6,corn);block(.8,.14,.6,lam('#d8362f'),-6.6,1.62,9.6,corn);
  shut.push([-7.1,-6.1,9.2,10]);

  // ---- Walking ----
  const at=new Vector2(from?.x??0,from?.z??9.9);let yaw=from?.yaw??0, pitch=from?.pitch??.02, speed=2.7;
  const R=.32, half=WIDE/2-.35, deep=DEEP/2-.35;
  const free=(x:number,z:number)=>Math.abs(x)<half&&Math.abs(z)<deep&&!shut.some(([a,b,c,d])=>x>a-R&&x<b+R&&z>c-R&&z<d+R);
  const CELL=.36, GX=Math.ceil(WIDE/CELL), GZ=Math.ceil(DEEP/CELL);
  const cellOf=(x:number,z:number)=>Math.min(GZ-1,Math.max(0,Math.floor((z+DEEP/2)/CELL)))*GX+Math.min(GX-1,Math.max(0,Math.floor((x+WIDE/2)/CELL)));
  const middle=(c:number):[number,number]=>[(c%GX+.5)*CELL-WIDE/2,(Math.floor(c/GX)+.5)*CELL-DEEP/2];
  const walkable=Array.from({length:GX*GZ},(_,c)=>free(...middle(c)));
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
  const guests=new Map<number,Guest>(), DOOR:[number,number]=[0,10.7];
  const spotAt=(n:number):[number,number]=>[3+n*1.15,7.15];
  const limb=keep(new CapsuleGeometry(.09,.5,3,8)), trunk=keep(new CapsuleGeometry(.215,.34,4,12)), skull=keep(new SphereGeometry(.17,16,12)), mop=keep(new SphereGeometry(.185,16,8,0,6.3,0,1.75));
  function person(id:number,spot:number){
    const d=id*7+3, body=new Group(), pick=<T,>(from:readonly T[],by:number)=>from[(id*by+Math.floor(id/from.length))%from.length];
    const skin=lam(pick(['#f2c9a5','#c98d63','#8a5a3c','#5e3b28','#e8b48c'],2)), hair=lam(pick(['#2b1a14','#6b3d1f','#c9973f','#b1382a','#1b1b22'],3)), top=lam(pick(['#46c8c0','#e24a3b','#5a7be0','#e8b63a','#7ab85c','#c45ad0'],5)), legs=lam(pick(['#2f3d63','#3a3a44','#7a6a50'],1));
    const parts=[-.11,.11].map(x=>{const l=new Mesh(limb,legs);l.position.set(x,.36,0);body.add(l);return l});
    const chest=new Mesh(trunk,top);chest.position.y=1.02;chest.scale.z=.8;body.add(chest);
    for(const x of [-1,1]){const arm=new Mesh(limb,top);arm.scale.set(.72,.8,.72);arm.position.set(x*.27,.98,-.02);arm.rotation.z=x*.16;body.add(arm);const fist=new Mesh(skull,skin);fist.scale.setScalar(.4);fist.position.set(x*.325,.68,-.03);body.add(fist)}
    const head=new Mesh(skull,skin);head.position.y=1.53;body.add(head);
    const curls=new Mesh(mop,hair);curls.position.set(0,1.56,.015);curls.rotation.x=.28;body.add(curls);
    const shades=keep(new MeshBasicMaterial({color:'#1b1116'}));
    for(const x of [-.06,.06])block(.026,.045,.02,shades,x,1.54,-.163,body);
    const k=.92+d%9*.02;body.scale.setScalar(k);
    body.position.set(DOOR[0],0,DOOR[1]);body.traverse(o=>{o.userData={kind:'guest',n:id}});scene.add(body);
    guests.set(id,{id,body,path:route(...DOOR,...spotAt(spot)),leaving:false,spot,step:0,legs:parts});
  }
  /** What someone is asking for, over their head. */
  function bubble(id:number,draw:(c:CanvasRenderingContext2D)=>void){
    const g=guests.get(id);if(!g)return;
    const t=keep(sheet(256,300,draw)), s=new Sprite(keep(new SpriteMaterial({map:t,depthTest:false,transparent:true})));
    s.scale.set(.5,.586,1);s.position.y=2.08;s.userData={kind:'guest',n:id};s.renderOrder=5;g.body.add(s);g.bubble=s;
  }
  async function wants(id:number,tape:number|undefined,aisle:number){
    const card=(img?:HTMLImageElement)=>(c:CanvasRenderingContext2D)=>{
      c.fillStyle='#fff6ea';c.fillRect(8,8,240,254);c.beginPath();c.moveTo(108,260);c.lineTo(128,296);c.lineTo(148,260);c.fill();
      if(tape===undefined){c.fillStyle='#ffb24d';c.fillRect(20,20,216,230);words(c,used[aisle].name,32,34,192,200,'#24121f',5)}
      else{if(img)pasted(c,img,60,18,136,204);else printed(c,stock[tape],60,18,136,204);words(c,stock[tape].title,18,228,220,30,'#24121f',1)}
    };
    let img:HTMLImageElement|undefined;
    const src=tape===undefined?undefined:printable(stock[tape].poster);
    if(src)try{img=await load(src)}catch{/* Words will do. */}
    if(alive&&!guests.get(id)?.leaving)bubble(id,card(img));
  }
  function leave(id:number,happy:boolean){
    const g=guests.get(id);if(!g||g.leaving)return;
    g.leaving=true;if(g.bubble)g.body.remove(g.bubble);
    g.path=route(g.body.position.x,g.body.position.z,...DOOR);
    if(!happy)g.body.rotation.z=.05;
  }

  // ---- One tape in hand ----
  const hand=new Group();scene.add(hand);hand.visible=false;
  const heldCase=new Mesh(keep(new BoxGeometry(...BOX)),lam('#24121f'));hand.add(heldCase);
  const heldInk=keep(new MeshBasicMaterial({color:'#fff'})), heldCover=new Mesh(keep(new PlaneGeometry(BOX[0]*.98,BOX[1]*.985)),heldInk);
  heldCover.position.z=BOX[2]/2+.002;hand.add(heldCover);
  let held=-1, pulled=0, away=false;const fromAt=new Vector3(), fromTurn=new Quaternion(), toAt=new Vector3(), toTurn=new Quaternion();
  async function hold(n:number){
    if(held>=0)show(held,true);
    held=n;away=false;pulled=0;hand.visible=true;fromAt.copy(slots[n].at);fromTurn.copy(slots[n].turn);show(n,false);
    const make=(img?:HTMLImageElement)=>{heldInk.map?.dispose();heldInk.map=sheet(512,786,c=>img?pasted(c,img,0,0,512,786):printed(c,stock[n],0,0,512,786));heldInk.needsUpdate=true};
    make();
    const src=printable(stock[n].poster,'w500');
    if(src)try{const img=await load(src);if(alive&&held===n)make(img)}catch{/* The printed one stays. */}
  }
  function release(){if(held>=0){away=true;pulled=1}}
  function show(n:number,yes:boolean){if(yes)gone.delete(n);else gone.add(n);put(n)}

  // ---- Fingers and keys ----
  const ray=new Raycaster(), pointer=new Vector2();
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
    yaw=down.yaw+dx*k;pitch=Math.max(-.85,Math.min(.6,down.pitch+dy*k));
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
      const hits=ray.intersectObjects([cases,...solid,...boards.filter(Boolean),machine,bin,floor,...[...guests.values()].map(g=>g.body)],true);
      const h=hits.find(h=>h.object!==cases||h.instanceId!==undefined&&!gone.has(h.instanceId));
      if(!h)continue;
      if(h.object===cases)return on.tap({kind:'tape',n:h.instanceId!});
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
    eye.fov=w<h?Math.min(80,2*Math.atan(Math.tan(.44)/(w/h))*57.3):62;eye.updateProjectionMatrix();
    const wide=w<h?.46:.72;sign.scale.setScalar(wide);behind.scale.setScalar(wide);
  };
  const watch=new ResizeObserver(size);watch.observe(canvas);size();

  // ---- Every frame ----
  let frame=0, last=performance.now(), bob=0, lit=-1, each:((dt:number)=>void)|undefined, fps=60, sharp=true;
  const v=new Vector3(), dir=new Vector3();
  function draw(now:number){
    frame=requestAnimationFrame(draw);
    const dt=Math.min(.1,(now-last)/1000);last=now;
    fps+=(1/Math.max(dt,.001)-fps)*.03;
    // An old phone gets fewer pixels before it gets fewer frames.
    if(sharp&&fps<28&&now>6000){sharp=false;gl.setPixelRatio(1);size()}
    each?.(dt);
    if(keys.has('ArrowLeft'))yaw+=dt*1.9;
    if(keys.has('ArrowRight'))yaw-=dt*1.9;
    let sx=push.x, sz=push.y;
    for(const k of keys)if(WALK[k]){sx+=WALK[k][0];sz+=WALK[k][1]}
    const long=Math.hypot(sx,sz);let gone_=0;
    if(long>.08){
      path=[];then=undefined;facing=undefined;on.moved?.();
      const k=speed*dt*Math.min(1,long)/long, c=Math.cos(yaw), s=Math.sin(yaw), dx=(sx*c+sz*s)*k, dz=(sz*c-sx*s)*k;
      if(free(at.x+dx,at.y))at.x+=dx;
      if(free(at.x,at.y+dz))at.y+=dz;
      gone_=speed*dt*Math.min(1,long);
    }else if(path.length){
      const [x,z]=path[0], dx=x-at.x, dz=z-at.y, d=Math.hypot(dx,dz), step=speed*1.25*dt;
      if(d<=step){at.set(x,z);path.shift();if(!path.length)arrive()}
      else{at.x+=dx/d*step;at.y+=dz/d*step;gone_=step}
      if(!down&&d>.3&&(path.length>1||facing===undefined))yaw+=angle(Math.atan2(-dx,-dz)-yaw)*Math.min(1,dt*5);
      if((stuck+=dt)>14){path=[];arrive()}
    }
    if(facing!==undefined&&path.length<2&&!down){
      const off=angle(facing-yaw);yaw+=off*Math.min(1,dt*7);pitch+=(-.06-pitch)*Math.min(1,dt*5);
      if(Math.abs(off)<.01&&!path.length)facing=undefined;
    }
    bob+=gone_*5.2;
    eye.position.set(at.x,EYE+(still?0:Math.sin(bob)*.018),at.y);eye.rotation.set(pitch,yaw,0,'YXZ');
    for(const g of guests.values()){
      const p=g.body.position, next=g.path[0];
      if(next){
        const dx=next[0]-p.x, dz=next[1]-p.z, d=Math.hypot(dx,dz), step=(g.leaving?2.3:1.9)*dt;
        if(d<=step)g.path.shift();else{p.x+=dx/d*step;p.z+=dz/d*step}
        g.body.rotation.y+=angle(Math.atan2(-dx,-dz)-g.body.rotation.y)*Math.min(1,dt*8);g.step+=dt*9;
      }else if(g.leaving){scene.remove(g.body);guests.delete(g.id);continue}
      else g.body.rotation.y+=angle(Math.atan2(p.x-at.x,p.z-at.y)-g.body.rotation.y)*Math.min(1,dt*4);
      g.legs.forEach((l,n)=>{l.rotation.x=next?Math.sin(g.step+n*Math.PI)*.5:0});
    }
    if(held>=0){
      pulled=Math.max(0,Math.min(1,pulled+(away?-dt:dt)*(still?99:2.4)));
      const t=ease(pulled), tall=eye.aspect<1;
      dir.set(0,tall?.1:.02,tall?-.86:-.95).applyQuaternion(eye.quaternion);toAt.copy(eye.position).add(dir);
      if(!tall){v.set(-.24,0,0).applyQuaternion(eye.quaternion);toAt.add(v)}
      toTurn.copy(eye.quaternion).multiply(sway.setFromAxisAngle(up,still?0:Math.sin(now/900)*.16));
      hand.position.lerpVectors(fromAt,toAt,t);hand.quaternion.slerpQuaternions(fromTurn,toTurn,t);
      if(away&&!pulled){hand.visible=false;show(held,true);held=-1}
    }
    boards.forEach((b,n)=>{if(b)b.scale.setScalar(n===lit&&!still?1.08+Math.sin(now/130)*.06:n===lit?1.12:1)});
    lamp.visible=winding?Math.sin(now/60)>0:true;
    shine.material.opacity=.36+(still?0:Math.sin(now/1300)*.05);
    if(stale.size&&now-sent>420){sent=now;const t=stale.values().next().value!;stale.delete(t);t.needsUpdate=true}
    if(!still&&Math.floor(now/110)!==Math.floor((now-dt*1000)/110)){
      const c=(screen.image as HTMLCanvasElement).getContext('2d')!, hue=now/40%360;
      c.fillStyle=`hsl(${hue} 70% 30%)`;c.fillRect(0,0,64,48);c.fillStyle=`hsl(${hue+150} 85% 62%)`;c.beginPath();c.arc(32+Math.sin(now/700)*17,25+Math.cos(now/500)*9,9,0,7);c.fill();
      for(let y=0;y<48;y+=3){c.fillStyle='#0003';c.fillRect(0,y,64,1)}
      screen.needsUpdate=true;
    }
    gl.render(scene,eye);
  }
  const sway=new Quaternion(), up=new Vector3(0,1,0);let winding=false;
  // Once right away, so the first tap already knows where everything is.
  draw(performance.now());
  const awake=()=>{cancelAnimationFrame(frame);if(!document.hidden){last=performance.now();frame=requestAnimationFrame(draw)}};
  document.addEventListener('visibilitychange',awake);

  return {
    stock, aisleOf:(n:number)=>slots[n].aisle, count:N, aisles:used,
    /** Walks up to something, then does it. Close enough already is close enough. */
    visit(t:Target,after:()=>void){
      const [x,z,look]:[number,number,number]=t.kind==='tape'?[slots[t.n].stand[0],slots[t.n].stand[1]+(eye.aspect<1?.75:0)*(slots[t.n].stand[1]>slots[t.n].at.z?1:-1),(slots[t.n].stand[1]>slots[t.n].at.z?0:Math.PI)]
        :t.kind==='aisle'?[sides[t.n].x,sides[t.n].z+sides[t.n].face*(eye.aspect<1?2.5:2.1),sides[t.n].face>0?0:Math.PI]
        :t.kind==='bin'?[-3.4,8.4,Math.PI]:t.kind==='rewinder'?[2.4,6.9,Math.PI]
        :t.n<0?[4.3,4.95,Math.PI]:[guests.get(t.n)?.body.position.x??4,5.9,Math.PI];
      go(x,z,look,after);
    },
    hold,release,get held(){return held},
    show,shown:(n:number)=>!gone.has(n),
    person,wants,leave,has:(id:number)=>guests.has(id),
    clear(){for(const g of guests.values())scene.remove(g.body);guests.clear()},
    every(f?:(dt:number)=>void){each=f},
    push(x:number,z:number){push.set(x,z)},
    quick(k:number){speed=2.7*k},
    light(n:number){lit=n}, returns(any:boolean){waiting.visible=any}, wind(yes:boolean){winding=yes}, popcorn(yes:boolean){corn.visible=yes},
    /** Near enough to use, for whoever drives with a stick. */
    near(t:Target){const p=t.kind==='bin'?[-3.4,8.9]:t.kind==='rewinder'?[2.75,7.6]:t.kind==='aisle'?[sides[t.n].x,sides[t.n].z+sides[t.n].face*1.2]:t.kind==='guest'?[guests.get(t.n)?.body.position.x??99,7.2]:slots[t.n].stand;return Math.hypot(p[0]-at.x,p[1]-at.y)<2.1},
    get view():View{return {x:at.x,z:at.y,yaw,pitch}},
    get fps(){return fps},
    close(){
      alive=false;cancelAnimationFrame(frame);watch.disconnect();document.removeEventListener('visibilitychange',awake);
      canvas.removeEventListener('pointerdown',pressed);canvas.removeEventListener('pointermove',dragged);canvas.removeEventListener('pointerup',lifted);canvas.removeEventListener('pointercancel',dropped);
      removeEventListener('keydown',typed);removeEventListener('keyup',let_go);removeEventListener('blur',blurred);
      heldInk.map?.dispose();for(const t of trash)t.dispose();cases.dispose();for(const c of covers)c.mesh.dispose();gl.dispose();
    },
  };
}
export type Store = ReturnType<typeof openStore>;
