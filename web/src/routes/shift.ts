// A shift behind the counter: who wants what, what is out, and whether the rent gets paid.
// No drawing and no clock of its own, so it can be tested by itself.
export type Tape = {aisle:number;title:string};
export type Order = {id:number;/** This very tape, or any from the aisle. */tape?:number;aisle:number;left:number;patience:number;spot:number};
export type Held = {tape:number;/** It came back and still has to be rewound. */wound:boolean;/** It goes back on the shelf, not to a customer. */back:boolean};
export type Extra = 'bag'|'popcorn'|'rewinder'|'shoes'|'chairs'|'sign';
export type Run = {day:number;cash:number;stars:number;extras:Extra[]};
export type Said = {kind:'served'|'wrong'|'lost'|'back'|'took'|'full'|'wound'|'shelved'|'arrived'|'closed';text:string;order?:number;tape?:number};
export const EXTRAS:{id:Extra;name:string;does:string;price:number}[]=[
  {id:'bag',name:'Bigger bag',does:'Carry four tapes',price:25},
  {id:'shoes',name:'New sneakers',does:'Walk faster',price:30},
  {id:'rewinder',name:'Turbo rewinder',does:'Rewinds three times as fast',price:35},
  {id:'chairs',name:'Comfy chairs',does:'People wait longer',price:45},
  {id:'popcorn',name:'Popcorn machine',does:'$2 more on every rental',price:60},
  {id:'sign',name:'Bigger sign',does:'More people come in',price:70},
];
export const SPOTS=4, LENGTH=150;
export const rent=(day:number)=>Math.round(9+5*day+day*day*.6);
export const fresh=():Run=>({day:1,cash:20,stars:5,extras:[]});

export class Shift {
  left=LENGTH; orders:Order[]=[]; bag:Held[]=[]; bin:number[]=[]; served=0; lost=0; earned=0; open=true;
  /** Rented, and in how many seconds each comes back. */
  out=new Map<number,number>();
  said:Said[]=[];
  #next=2; #id=0; #winding=0;
  run:Run; tapes:Tape[]; roll:()=>number;
  constructor(run:Run,tapes:Tape[],roll:()=>number=Math.random){this.run=run;this.tapes=tapes;this.roll=roll}
  has(e:Extra){return this.run.extras.includes(e)}
  get room(){return this.has('bag')?4:2}
  get winding(){return this.#winding}
  /** On the shelf, where anyone can take it. */
  shelved(n:number){return !this.out.has(n)&&!this.bin.includes(n)&&!this.bag.some(h=>h.tape===n)}
  #say(kind:Said['kind'],text:string,more:Partial<Said>={}){this.said.push({kind,text,...more})}
  tick(dt:number){
    if(!this.open)return;
    this.left=Math.max(0,this.left-dt);
    for(const [n,due] of this.out){
      if(due>dt)this.out.set(n,due-dt);
      else{this.out.delete(n);this.bin.push(n);this.#say('back',this.tapes[n].title+' is back',{tape:n})}
    }
    for(const o of [...this.orders]){
      o.left-=dt;
      if(o.left>0)continue;
      this.orders=this.orders.filter(x=>x!==o);
      this.lost++;this.run.stars=Math.max(0,this.run.stars-1);
      this.#say('lost','Someone gave up and left',{order:o.id});
    }
    this.#next-=dt;
    // Nobody comes in during the last seconds.
    if(this.#next<=0&&this.left>14&&this.orders.length<SPOTS){this.#arrive();this.#next=Math.max(6,14-this.run.day)*(this.has('sign')?.75:1)*(.75+this.roll()*.5)}
    if(this.run.stars<=0||this.left<=0&&!this.orders.length||this.left<=0&&this.orders.every(o=>o.left<=0)){this.open=false;this.#say('closed',this.run.stars<=0?'Word got around. Nobody comes in anymore.':'Closing time')}
  }
  #arrive(){
    const here=this.tapes.map((_,n)=>n).filter(n=>this.shelved(n)&&!this.orders.some(o=>o.tape===n));
    if(!here.length)return;
    const n=here[Math.floor(this.roll()*here.length)], exact=this.roll()<.6;
    const patience=Math.max(30,66-3*this.run.day)*(this.has('chairs')?1.35:1);
    const taken=this.orders.map(o=>o.spot), spot=[0,1,2,3].find(s=>!taken.includes(s))!;
    const o:Order={id:++this.#id,tape:exact?n:undefined,aisle:this.tapes[n].aisle,left:patience,patience,spot};
    this.orders=[...this.orders,o];
    this.#say('arrived',exact?'Got '+this.tapes[n].title+'?':'Anything good?',{order:o.id});
  }
  /** From the shelf into the bag. */
  take(n:number){
    if(!this.shelved(n))return false;
    if(this.bag.length>=this.room){this.#say('full','Your hands are full');return false}
    this.bag=[...this.bag,{tape:n,wound:true,back:false}];
    this.#say('took',this.tapes[n].title,{tape:n});
    return true;
  }
  /** Something in the bag is what they asked for. */
  suits(o:Order,h:Held){return h.wound&&(o.tape===undefined?this.tapes[h.tape].aisle===o.aisle:h.tape===o.tape)}
  /** To whoever is waiting. The right tape, if it is in the bag. */
  give(id:number){
    const o=this.orders.find(x=>x.id===id);
    if(!o)return false;
    const fits=(h:Held)=>this.suits(o,h);
    const h=this.bag.find(fits);
    if(!h){
      if(this.bag.length){o.left-=5;this.#say('wrong',this.bag.some(b=>!b.wound&&fits({...b,wound:true}))?'That one isn’t rewound':'That’s not what they asked for',{order:id})}
      return false;
    }
    const tip=Math.round(2*Math.max(0,o.left)/o.patience), paid=4+tip+(this.has('popcorn')?2:0);
    this.bag=this.bag.filter(x=>x!==h);this.orders=this.orders.filter(x=>x!==o);
    this.out.set(h.tape,24+this.roll()*30);
    this.served++;this.earned+=paid;this.run.cash+=paid;this.run.stars=Math.min(5,this.run.stars+.25);
    this.#say('served','+$'+paid,{order:id,tape:h.tape});
    return true;
  }
  /** Out of the return bin, as many as fit. */
  empty(){
    let n=0;
    while(this.bin.length&&this.bag.length<this.room){this.bag=[...this.bag,{tape:this.bin.shift()!,wound:false,back:true}];n++}
    if(!n&&this.bin.length)this.#say('full','Your hands are full');
    return n;
  }
  /** Standing at the rewinder. True while there is something left to rewind. */
  wind(dt:number){
    const h=this.bag.find(x=>!x.wound);
    if(!h){this.#winding=0;return false}
    this.#winding+=dt/(this.has('rewinder')?.7:2.1);
    if(this.#winding>=1){this.#winding=0;this.bag=this.bag.map(x=>x===h?{...x,wound:true}:x);this.#say('wound',this.tapes[h.tape].title+' is rewound',{tape:h.tape})}
    return this.bag.some(x=>!x.wound);
  }
  /** Back where they belong. One that came back earns a dollar, one taken by mistake nothing. */
  shelve(aisle:number){
    const go=this.bag.filter(h=>h.wound&&this.tapes[h.tape].aisle===aisle);
    if(!go.length)return 0;
    const paid=go.filter(h=>h.back).length;
    this.bag=this.bag.filter(h=>!go.includes(h));this.earned+=paid;this.run.cash+=paid;
    this.#say('shelved',paid?'+$'+paid:'Put back');
    return go.length;
  }
  /** After closing: the rent, and whether there is a tomorrow. */
  settle(){
    const due=rent(this.run.day), paid=this.run.stars>0&&this.run.cash>=due;
    if(paid){this.run.cash-=due;this.run.day++}
    return {due,paid};
  }
}
export function buy(run:Run,id:Extra){
  const e=EXTRAS.find(x=>x.id===id);
  if(!e||run.extras.includes(id)||run.cash<e.price)return run;
  return {...run,cash:run.cash-e.price,extras:[...run.extras,id]};
}
