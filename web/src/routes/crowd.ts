// Who walks around in the store while someone is in it. The server says who rented what in the last hour;
// this lets it happen, a person at a time, with a few who only look.
import type { Store } from './store3d';
import type { Running } from './shop.svelte';

const BROWSER=20_000, RENTER=40_000, STAFF=-1, ASKER=9_999_999;
type Coming = {at:number;id:number;who:string};
export class Crowd {
  /** Taken in the last hour, but still on the shelf until whoever takes it gets there. */
  waiting=new Set<number>();
  #room:Store; #slot:(id:number)=>number; #changed:()=>void; #sold:(who:string,title:string)=>void;
  #view:Running|undefined; #hour=-1; #next=0; #clock=0; #coming:Coming[]=[]; #idle=2; #staff=new Map<number,number>(); #ask=0; #gone=false;
  constructor(room:Store,slot:(id:number)=>number,changed:()=>void,sold:(who:string,title:string)=>void){this.#room=room;this.#slot=slot;this.#changed=changed;this.#sold=sold}
  asker=ASKER;
  /** Somebody opened the door. */
  came:()=>void=()=>{};
  /** The newest answer from the server. `part` is how far its hour has gone, from 0 to 1. */
  see(v:Running,part:number){
    this.#view=v;
    if(v.hour!==this.#hour){
      const first=this.#hour<0;
      this.#hour=v.hour;this.waiting.clear();this.#coming=[];
      const left=v.tick*(1-part), shown=v.visits.slice(0,16);
      // Somebody who walks in halfway through missed the first half.
      shown.forEach((g,k)=>{const at=((k+.5)/shown.length*.86-(first?part:0))*(first?v.tick:left);if(at>0){this.#coming.push({at:this.#clock+at,id:g.id,who:g.who});this.waiting.add(g.id)}});
      this.#changed();
    }
    this.#hire();this.#wonder();
  }
  #hire(){
    const v=this.#view!, r=this.#room, now=v.lit?v.staff:[];
    for(const [key,id] of [...this.#staff])if(!now.some(w=>w.id===id)){r.leave(key);this.#staff.delete(key)}
    now.slice(0,5).forEach(w=>{
      if([...this.#staff.values()].includes(w.id))return;
      const key=STAFF-w.id*3;this.#staff.set(key,w.id);
      const first=this.#staff.size===1;
      r.enter(key,{staff:true,at:first?[3.35,8.9]:[(w.id%2?-1:1)*3.4,2+w.id%4]});
      if(first)r.send(key,{x:3.3,z:8.7,look:Math.PI/2});else this.#tidy(key);
    });
  }
  /** Straightens a shelf, and then another. */
  #tidy(key:number){
    if(this.#gone||!this.#staff.has(key))return;
    const n=Math.floor(Math.random()*this.#room.count);
    this.#room.send(key,{tape:n},()=>this.#later(5+Math.random()*9,()=>this.#tidy(key)));
  }
  #todo:{at:number;go:()=>void}[]=[];
  #later(s:number,go:()=>void){this.#todo.push({at:this.#clock+s,go})}
  #wonder(){
    const a=this.#view?.ask, r=this.#room;
    if(this.#ask&&a?.id!==this.#ask){this.#ask=0}
    if(!a||this.#ask===a.id||r.has(ASKER))return;
    this.#ask=a.id;
    r.enter(ASKER);r.send(ASKER,{x:.55,z:8.3},()=>r.say(ASKER,'?'));
  }
  /** What they thought of the answer. */
  told(fit:number,n:number){
    const r=this.#room;
    r.say(ASKER,fit===3?'♥':fit===2?'Oh, good':fit===1?'I guess':'No thanks');
    if(fit>0){r.show(n,false);r.carry(ASKER,'#20222c')}
    this.#ask=0;this.#later(2.2,()=>r.leave(ASKER,fit>0));
  }
  #rent(c:Coming){
    const r=this.#room, key=++this.#next+RENTER, own=this.#view?.mine?.id===c.id, n=this.#slot(c.id);
    r.enter(key);this.came();
    const pay=()=>{
      r.carry(key,'#20222c');
      r.send(key,{till:key%4},()=>{const t=this.#view?.tapes.find(t=>t.id===c.id)?.title??this.#view?.mine?.title;if(t)this.#sold(c.who,t);r.say(key,'$');this.#later(2.4,()=>r.leave(key))});
    };
    if(own)r.send(key,{stand:true},()=>this.#later(3,pay));
    else if(n<0){this.waiting.delete(c.id);r.send(key,{till:key%4},()=>this.#later(3,()=>r.leave(key)))}
    else r.send(key,{tape:n},()=>this.#later(2.5+Math.random()*3,()=>{this.waiting.delete(c.id);this.#changed();pay()}));
  }
  /** Only looking. */
  #browse(){
    const r=this.#room, key=++this.#next+BROWSER;let left=2+Math.floor(Math.random()*3);
    r.enter(key);this.came();
    const on=()=>{
      if(!left--||!this.#view?.lit)return r.leave(key);
      r.send(key,this.#view.mine&&Math.random()<.2?{stand:true}:{tape:Math.floor(Math.random()*r.count)},()=>this.#later(4+Math.random()*9,on));
    };
    on();
  }
  tick(dt:number){
    this.#clock+=dt;
    for(const t of this.#todo.filter(t=>t.at<=this.#clock)){this.#todo.splice(this.#todo.indexOf(t),1);t.go()}
    const v=this.#view, r=this.#room;
    if(!v)return;
    while(this.#coming[0]&&this.#coming[0].at<=this.#clock)this.#rent(this.#coming.shift()!);
    if(!v.lit){for(const k of r.people)if(!r.leaving(k)&&k>0)r.leave(k);return}
    const here=r.people.filter(k=>k>0).length, most=Math.min(6,2+Math.floor(v.rep/28)+v.league.tier);
    if((this.#idle-=dt)<=0){this.#idle=5+Math.random()*9;if(here<most&&r.count)this.#browse()}
  }
  /** Everybody out, for a shift or for good. */
  clear(){this.#gone=true;this.#todo=[];this.#coming=[];this.waiting.clear();this.#staff.clear();this.#ask=0;this.#room.clear();this.#gone=false;this.#hour=-1}
}
