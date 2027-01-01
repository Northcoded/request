import { deviceHeader } from './push';
import { appFetch } from './session';
import type { At, Card } from './titles';

/** Something at the Internet Archive. `of` is the film it is, when it was found on that film's page. */
export type Find = Card & {kind:'archive';sound?:boolean;rights?:string|null;tag?:string;/** Linked to this film by hand. */sure?:boolean;/** What it adds to a film. */what?:string;bytes?:number|null;/** One video of a set. */file?:string|null;/** Only its address is known, so the title is a guess. */guess?:boolean;/** Which list of finds it is from. */find?:Goods;/** A page at web.archive.org. */url?:string|null;of?:{title:string;year?:number;tmdb?:string;show?:boolean}};
/** Somebody talking through a film. */
export type Voice = Find & {who:string};
export type Part = {file:string;title:string;url:string;bytes:number|null;seconds:number|null;height:number|null;/** A browser can play it. */browser:boolean;/** A second, and what was on screen then. */scenes?:[number,string][];/** The upload itself, when it is sharper. */better?:{file:string;bytes:number|null;height:number}|null;/** Season and episode, as far as the names tell. */episode?:[number|null,number]};
export type Whole = Find & {about:string;by:string|null;date:string|null;page:string;first:number;files:Part[];/** The Archive's reader, its emulator, or a picture. */opens?:'read'|'play'|'see'|null;picture?:string|null};
export type Shelf = {name:string;/** Whole tapes, as they were on TV. */taped:boolean;items:Find[];/** How many there are, when this is a part. */total?:number};
export type Results = {items:Find[];total:number;more:boolean};
export type Saved = {id:number;item:string;file:string;title:string;year:number|null;tmdb:number|null;season:number|null;number:number|null;
  /** The video itself, rather than its address. */copy:boolean;bytes:number|null;done:number;state:'ready'|'copying'|'failed';why:string|null};
export type Pick = {item:string;title:string;year?:number;tmdb?:number;copy:boolean;file?:string;episodes?:{file:string;season:number;number:number}[]};

export const shelvesAt=(group:string):At<Shelf[]>=>'archive/shelves/'+group;
export const yearAt=(year:number):At<Shelf[]>=>'archive/year/'+year;
export const dayAt=(d:Date):At<Shelf[]>=>'archive/today?day='+String(d.getMonth()+1).padStart(2,'0')+'-'+String(d.getDate()).padStart(2,'0');
export const likeAt=(id:string):At<Find[]>=>'archive/like/'+encodeURIComponent(id);
export const wholeAt=(id:string):At<Whole>=>'archive/item/'+encodeURIComponent(id);
export const tapedAt=(title:string,year?:number,show=false):At<Find[]>=>'archive/taped?'+new URLSearchParams({title,...(show?{show:'true'}:{}),...(year?{year:String(year)}:{})});
export const filmAt=(title:string,year:number,tmdb?:string):At<Find[]>=>'archive/film?'+new URLSearchParams({title,year:String(year),...(tmdb?{tmdb}:{})});
export const extrasAt=(title:string,year:number):At<Find[]>=>'archive/extras?'+new URLSearchParams({title,year:String(year)});
export const voicesAt=(title:string,year:number):At<Voice[]>=>'archive/commentary?'+new URLSearchParams({title,year:String(year)});
export const allAt=(name:string,page:number):At<Results&{name:string}>=>'archive/shelf?'+new URLSearchParams({name,page:String(page)});
export const searchAt=(q:string,kind:string,page:number):At<Results>=>'archive/search?'+new URLSearchParams({q,kind,page:String(page)});
/** Its name at archive.org. One file of a set has a number behind it. */
export const nameOf=(id:string)=>id.replace(/^archive:/,'').replace(/#.*$/,'');
export const sharesAt=(tmdb:string):At<Partial<Record<Goods,Find[]>>>=>'archive/finds?'+new URLSearchParams({tmdb});
export type Goods='tape'|'radio'|'review'|'game'|'site'|'script'|'press'|'magazine'|'cover'|'record'|'opening'|'cut';
/** What goes with films, in the order people would look for it. */
export const KINDS:Record<Goods,{name:string}>={
  tape:{name:'Taped off TV'},review:{name:'Siskel & Ebert'},opening:{name:'Rental tape openings'},cut:{name:'Other cuts'},radio:{name:'Radio plays'},game:{name:'Games'},
  script:{name:'Screenplays'},press:{name:'Pressbooks'},magazine:{name:'Magazines'},cover:{name:'VHS covers'},record:{name:'Read-along records'},site:{name:'Old websites'}};
export const lookOf=(kind:string)=>kind==='script'||kind==='press'||kind==='magazine'||kind==='cover'?undefined:kind==='radio'||kind==='record'?'square' as const:'wide' as const;

/** What this house saved from it. */
class Saves {
  items=$state.raw<Saved[]>([]);
  /** The movies folder and Jellyfin are both set up. */
  ready=$state(false);
  /** The TV folder too. */
  shows=$state(false);
  busy=$state(false);
  error=$state('');
  async load(){
    try{
      const r=await appFetch('/api/v1/archive/saved');
      if(r.ok){const d=await r.json();this.items=d.items;this.ready=d.ready;this.shows=d.shows;this.#watch()}
    }catch{/* Saving is offered once this answers. */}
  }
  #later:ReturnType<typeof setTimeout>|undefined;
  /** While something is copying, someone may be looking at how far it is. */
  #watch(){
    clearTimeout(this.#later);
    if(this.watched&&this.items.some(i=>i.state==='copying'))this.#later=setTimeout(()=>void this.load(),document.hidden?20000:2500);
  }
  watched=0;
  /** For as long as a page shows them. */
  follow=()=>{this.watched++;void this.load();return ()=>{if(!--this.watched)clearTimeout(this.#later)}};
  async #say(go:()=>Promise<Response>,why:string,clash=''){
    this.busy=true;this.error='';
    try{
      const r=await go();
      if(!r.ok)throw new Error(String(r.status));
      await this.load();
      return true;
    }catch(e){await this.load();this.error=(e as Error).message==='409'&&clash||why;return false}
    finally{this.busy=false}
  }
  save=(pick:Pick)=>this.#say(
    ()=>appFetch('/api/v1/archive/saved',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(pick)}),
    'That didn’t save. Check the folders and Jellyfin in Settings.','Those are in the folder already.');
  again=(ids:number[])=>this.#say(async()=>{
    let last=new Response();
    for(const id of ids){const r=await appFetch('/api/v1/archive/saved/'+id,{method:'POST'});if(!r.ok)last=r}
    return last;
  },'That didn’t start again.');
  /** One or all of a set. The rest go even when one can't. */
  remove=(ids:number[])=>this.#say(async()=>{
    let last=new Response();
    for(const id of ids){const r=await appFetch('/api/v1/archive/saved/'+id,{method:'DELETE'});if(!r.ok&&r.status!==404)last=r}
    return last;
  },'That couldn’t be removed. Its file was moved or changed.');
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

/** One line for everything saved from the same item. */
export function progress(rows:Saved[]){
  const going=rows.filter(r=>r.state==='copying'), failed=rows.filter(r=>r.state==='failed');
  if(going.length){
    const copies=rows.filter(r=>r.copy), of=copies.reduce((n,r)=>n+(r.bytes??0),0), done=copies.reduce((n,r)=>n+r.done,0);
    return {going:true,share:of?done/of:0,line:'Downloading · '+Math.floor(of?done/of*100:0)+'%'};
  }
  if(failed.length)return {going:false,share:0,line:failed.length>1?failed.length+' didn’t download':'Didn’t download'};
  if(rows.some(r=>r.why))return {going:false,share:0,line:'No longer at the Archive'};
  return {going:false,share:0,line:rows.length>1?rows.length+' episodes':rows[0]?.copy?'Downloaded':'Streaming'};
}

type Followed = {id:number;q:string;kind:string};
/** Searches and shelves this house hears about when something new is uploaded. */
class Follows {
  all=$state.raw<Followed[]>([]);
  finds=$state.raw<Find[]>([]);
  busy=$state(false);
  error=$state('');
  async load(){
    try{const r=await appFetch('/api/v1/archive/follows');if(r.ok){const d=await r.json();this.all=d.follows;this.finds=d.finds}}catch{/* The shelves still work. */}
  }
  of=(q:string,kind:string)=>this.all.find(f=>f.kind===kind&&f.q.toLowerCase()===q.trim().replace(/\s+/g,' ').toLowerCase());
  async toggle(q:string,kind:string){
    if(this.busy)return;
    this.busy=true;this.error='';
    const had=this.of(q,kind);
    try{
      const r=await(had?appFetch('/api/v1/archive/follows/'+had.id,{method:'DELETE'})
        :appFetch('/api/v1/archive/follows',{method:'POST',headers:{'Content-Type':'application/json',...deviceHeader()},body:JSON.stringify({q,kind})}));
      if(!r.ok)throw new Error();
      await this.load();
    }catch{this.error='That didn’t work. Try again.'}
    finally{this.busy=false}
  }
}
export const follows=new Follows();
