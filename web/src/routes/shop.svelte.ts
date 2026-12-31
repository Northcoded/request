import { appFetch } from './session';

/** The household's own video store, as the server keeps it. It runs there, whether anyone looks or not. */
export type Film = {id:number;title:string;year:number;poster:string|null;aisle:number;lists:number;on:string[];low:number;high:number;price:number;deal:boolean;owned:boolean};
export type Tape = {id:number;title:string;year:number;poster:string|null;aisle:number;demand:number;cult:number;/** At least one copy is in. */home:boolean;binned:boolean;/** Of three. */out:number;wear:number;rented:number;week:number;last:number;earned:number;worth:number;pick:boolean;seen:boolean;window:boolean};
export type Worker = {id:number;name:string;speed:number;charm:number;care:number;loves:number;wage:number;mood:number};
export type Mail = {id:number;hour:number;from:string;title:string;text:string;choices:{text:string;cash:number;after:string}[];chosen:number|null;until:number};
export type Week = {week:number;rentals:number;takings:number;costs:number;turned:number;rival:string;theirs:number};
export type Row = {name:string;you:boolean;won:number;drawn:number;lost:number;rentals:number;points:number};
export type List = {id:string;name:string;group:string;films:number;posters:string[]};
export type Skill = 'taste'|'haggle'|'charm'|'hustle';
export type Running = {open:true;name:string;hour:number;next:number;tick:number;lit:boolean;cash:number;rep:number;level:number;xp:number;need:number;points:number;skills:Record<Skill,number>;aisles:string[];
  tapes:Tape[];space:number;staff:Worker[];applicants:Worker[];jobs:number;regulars:{name:string;loves:number;bond:number;friend:boolean;visits:number;last:string}[];wishes:{who:string;until:number;film:Film}[];
  window:string|null;windowName:string;windowSince:number;prices:[number,number];rent:number;wages:number;extras:{id:string;name:string;what:string;price:number;have:number;more:boolean}[];
  league:{name:string;tier:number;season:number;round:number;rounds:number;rival:string;table:Row[]};week:Week;weeks:Week[];mail:Mail[];ticker:[number,string][];trophies:string[];
  goals:{what:string;xp:number;done:boolean}[];busy:boolean;quiet:boolean;shift:boolean;
  mine:{id:number;title:string;year:number;poster:string|null;rented:number;until:number}|null;canBring:boolean;brought:{id:number;title:string;poster:string|null;verdict:Verdict;rented:number;week:number}[];craze:number|null;
  ask:{id:number;who:string;loves:number;mood:Mood;options:{id:number;title:string;poster:string|null}[]}|null;visits:{who:string;id:number}[];
  look:{walls:string;carpet:string;sign:string;posters:number[];things:string[]};decor:Decor[]};
export type Mood = 'old'|'new'|'loved'|'odd';
export type Decor = {kind:'walls'|'carpet'|'sign'|'thing';id:string;name:string;price:number;own:boolean};
export type Verdict = 'smash'|'hit'|'steady'|'flop';
export type Bring = {id:number;title:string;year:number;poster:string|null;genres:number[];aisle:number;lists:number;halves:number|null;seen:boolean;hunch:string};
export type Known = {id:number;title:string;year?:number;poster?:string;genres?:number[]};
type View = Running|{open:false;lists:List[]};
export type Market = {name:string|null;films:Film[];lists:List[]};

const DAYS=['Monday','Tuesday','Wednesday','Thursday','Friday','Saturday','Sunday'];
export const dayOf=(hour:number)=>DAYS[Math.floor(hour/24)%7];
/** Store time, down to the minute. */
export function clockOf(hour:number){
  const h=Math.floor(hour%24), m=Math.floor(hour%1*60);
  return (h%12||12)+':'+String(m).padStart(2,'0')+(h<12?' am':' pm');
}

class Shop {
  view=$state.raw<View>();
  failed=$state(false);
  busy=$state(false);
  error=$state('');
  /** When this answer came, to run the clock between two of them. */
  #came=0;
  #timer:ReturnType<typeof setTimeout>|undefined;
  #watching=0;
  get now(){return this.view?.open?this.view:undefined}
  /** How far the hour is, from 0 to 1. */
  part=()=>{const s=this.now;return s?Math.min(.999,1-(s.next-(performance.now()-this.#came)/1000)/s.tick):0};
  #take(v:View){
    this.view=v;this.failed=false;this.#came=performance.now();
    this.#wait();
  }
  #wait(){
    clearTimeout(this.#timer);
    const s=this.now;
    if(this.#watching&&!document.hidden)this.#timer=setTimeout(()=>void this.load(),this.failed?15000:s?(s.next+1)*1000:20000);
  }
  async load(){
    try{
      const r=await appFetch('/api/v1/store');
      if(!r.ok)throw new Error();
      this.#take(await r.json());
    }catch{this.failed=true;this.#wait()}
  }
  /** Keeps up with the store for as long as a page shows it. */
  watch=()=>{
    const seen=()=>{if(document.hidden)clearTimeout(this.#timer);else void this.load()};
    if(!this.#watching++)void this.load();
    document.addEventListener('visibilitychange',seen);
    return ()=>{this.#watching--;document.removeEventListener('visibilitychange',seen);if(!this.#watching)clearTimeout(this.#timer)};
  };
  async act(what:{do:string}&Record<string,unknown>){
    if(this.busy)return false;
    this.busy=true;this.error='';
    try{
      const r=await appFetch('/api/v1/store',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(what)});
      const d=await r.json().catch(()=>undefined);
      if(r.ok){this.fit=d.fit??0;this.#take(d);return true}
      this.error=d?.message??'That didn’t work. Try again.';
    }catch{this.error='The store can’t be reached right now.'}
    finally{this.busy=false}
    return false;
  }
  /** The last answer to a customer: three when it was just right. */
  fit=0;
  async bringable(films:Known[]):Promise<Bring[]>{
    const r=await appFetch('/api/v1/store/bring',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({films})});
    if(!r.ok)throw new Error();
    return (await r.json()).films;
  }
  async market(list='',q=''):Promise<Market>{
    const r=await appFetch('/api/v1/store/market?'+new URLSearchParams({...(list?{list}:{}),...(q?{q}:{})}));
    if(!r.ok)throw new Error();
    return r.json();
  }
}
export const shop=new Shop();
