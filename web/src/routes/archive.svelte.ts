import { appFetch } from './session';
import type { At, Card } from './titles';

/** Something at the Internet Archive. `of` is the film it is, when it was found on that film's page. */
export type Find = Card & {kind:'archive';sound?:boolean;rights?:string|null;tag?:string;/** Only its address is known, so the title is a guess. */guess?:boolean;of?:{title:string;year?:number;tmdb?:string}};
export type Part = {file:string;title:string;url:string;bytes:number|null;seconds:number|null;height:number|null;/** A browser can play it. */browser:boolean;/** A second, and what was on screen then. */scenes?:[number,string][]};
export type Whole = Find & {about:string;by:string|null;date:string|null;page:string;first:number;files:Part[]};
export type Shelf = {name:string;/** Whole tapes, as they were on TV. */taped:boolean;items:Find[]};
export type Results = {items:Find[];total:number;more:boolean};
export type Saved = {id:number;item:string;file:string;title:string;year:number|null;tmdb:number|null};

export const shelvesAt=(group:string):At<Shelf[]>=>'archive/shelves/'+group;
export const yearAt=(year:number):At<Shelf[]>=>'archive/year/'+year;
export const dayAt=(d:Date):At<Shelf[]>=>'archive/today?day='+String(d.getMonth()+1).padStart(2,'0')+'-'+String(d.getDate()).padStart(2,'0');
export const likeAt=(id:string):At<Find[]>=>'archive/like/'+encodeURIComponent(id);
export const wholeAt=(id:string):At<Whole>=>'archive/item/'+encodeURIComponent(id);
export const tapedAt=(title:string,year?:number,show=false):At<Find[]>=>'archive/taped?'+new URLSearchParams({title,...(show?{show:'true'}:{}),...(year?{year:String(year)}:{})});
export const searchAt=(q:string,kind:string,page:number):At<Results>=>'archive/search?'+new URLSearchParams({q,kind,page:String(page)});
/** Its name at archive.org. */
export const nameOf=(id:string)=>id.replace(/^archive:/,'');

/** What this house saved from it. */
class Saves {
  items=$state.raw<Saved[]>([]);
  /** The movies folder and Jellyfin are both set up. */
  ready=$state(false);
  busy=$state(false);
  error=$state('');
  async load(){
    try{
      const r=await appFetch('/api/v1/archive/saved');
      if(r.ok){const d=await r.json();this.items=d.items;this.ready=d.ready}
    }catch{/* Saving is offered once this answers. */}
  }
  async #say(go:()=>Promise<Response>,why:string){
    this.busy=true;this.error='';
    try{
      const r=await go();
      if(!r.ok)throw new Error();
      await this.load();
      return true;
    }catch{this.error=why;return false}
    finally{this.busy=false}
  }
  save=(pick:{item:string;file:string;title:string;year?:number;tmdb?:number})=>this.#say(
    ()=>appFetch('/api/v1/archive/saved',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(pick)}),
    'That didn’t save. Check the movies folder and Jellyfin in Settings.');
  remove=(id:number)=>this.#say(()=>appFetch('/api/v1/archive/saved/'+id,{method:'DELETE'}),'That couldn’t be removed. Its file was moved or changed.');
}
export const saves=new Saves();

/** Where someone stopped, on this device. */
export type Place = {item:string;file:string;at:number;of:number;title:string;when:number};
class Places {
  all=$state.raw<Place[]>([]);
  constructor(){
    try{const v=JSON.parse(localStorage.getItem('request.tapes.v1')??'[]');if(Array.isArray(v))this.all=v}catch{/* None yet. */}
  }
  at=(item:string,file:string)=>this.all.find(p=>p.item===item&&p.file===file)?.at??0;
  /** The one of a set that was on last. */
  last=(item:string)=>this.all.find(p=>p.item===item);
  mark(p:Omit<Place,'when'>){
    // The first minute and the credits don't count.
    const done=p.at<60||p.of>0&&p.at>p.of*.96;
    this.all=[...(done?[]:[{...p,when:Date.now()}]),...this.all.filter(x=>x.item!==p.item)].slice(0,30);
    try{localStorage.setItem('request.tapes.v1',JSON.stringify(this.all))}catch{/* Only for this visit then. */}
  }
}
export const places=new Places();
