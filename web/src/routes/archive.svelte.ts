import { appFetch } from './session';
import type { At, Card } from './titles';

/** Something at the Internet Archive. `of` is the film it is, when it was found on that film's page. */
export type Find = Card & {kind:'archive';sound?:boolean;rights?:string|null;tag?:string;/** Only its address is known, so the title is a guess. */guess?:boolean;of?:{title:string;year?:number;tmdb?:string}};
export type Part = {file:string;title:string;url:string;bytes:number|null;seconds:number|null;height:number|null;/** A browser can play it. */browser:boolean};
export type Whole = Find & {about:string;by:string|null;date:string|null;page:string;first:number;files:Part[]};
export type Shelf = {name:string;/** Whole tapes, as they were on TV. */taped:boolean;items:Find[]};
export type Results = {items:Find[];total:number;more:boolean};
export type Saved = {id:number;item:string;file:string;title:string;year:number|null;tmdb:number|null};

export const shelvesAt:At<Shelf[]>='archive/shelves';
export const wholeAt=(id:string):At<Whole>=>'archive/item/'+encodeURIComponent(id);
export const tapedAt=(title:string,year?:number):At<Find[]>=>'archive/taped?'+new URLSearchParams({title,...(year?{year:String(year)}:{})});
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
