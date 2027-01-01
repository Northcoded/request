import { deviceHeader } from './push';
import { appFetch } from './session';
import type { At, Card } from './titles';

/** Something that comes out later. `tag` says what happens that day, or who wrote it. */
export type Soon = Card & {day:string;tag:string;author?:string;asin?:string;series?:string|null;/** By an author in this house. */yours?:boolean};
export type Kind = 'movie'|'tv'|'book';
export const soonAt=(kind:Kind):At<Soon[]>=>'coming/'+kind;
export type Wait = {id:number;title:string;author:string;cover:string|null;asin:string|null;day:string|null;looking:boolean};

const same=(s:string)=>s.toLowerCase().replace(/[^\p{L}\p{N}]+/gu,' ').trim();
/** Audiobooks Request gets by itself once they are out. */
class Waits {
  items=$state.raw<Wait[]>([]);
  busy=$state('');
  said=$state('');
  async load(){
    try{const r=await appFetch('/api/v1/books/wait');if(r.ok)this.items=await r.json()}catch{/* The rest of the page still works. */}
  }
  of=(b:{title:string;author?:string;asin?:string})=>this.items.find(w=>b.asin&&w.asin===b.asin||same(w.title)===same(b.title)&&same(w.author)===same(b.author??''));
  async #ask(key:string,go:()=>Promise<Response>,good:string){
    if(this.busy)return false;
    this.busy=key;this.said='';
    try{
      const r=await go();
      this.said=r.ok?(await r.json().catch(()=>null))?.message??good:r.status===403?'Audiobook downloads are turned off in Settings.':r.status===409?'A hundred books are waiting already. Let one go first.':'That didn’t work. Try again shortly.';
      await this.load();
      return r.ok;
    }catch{this.said='The connection was interrupted. Try again.';return false}
    finally{this.busy=''}
  }
  add=(b:{title:string;author?:string;asin?:string;poster?:string})=>this.#ask(b.title,()=>appFetch('/api/v1/books/wait',{method:'POST',headers:{'Content-Type':'application/json',...deviceHeader()},
    body:JSON.stringify({title:b.title,author:b.author??'',authorized:true,...(b.asin?{asin:b.asin}:{}),...(b.poster?.startsWith('https://m.media-amazon.com/')?{cover:b.poster}:{})})}),'');
  drop=(w:Wait)=>this.#ask(w.title,()=>appFetch('/api/v1/books/wait/'+w.id,{method:'DELETE'}),'Okay, Request won’t wait for '+w.title+'.');
}
export const waits=new Waits();
/** Asked once per book, like every other download. */
export const allowed=(title:string)=>window.confirm('Get “'+title+'” when it’s out? Confirm you have permission to download this recording.');
