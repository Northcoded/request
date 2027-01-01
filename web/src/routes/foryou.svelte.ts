import {appFetch} from './session';
import {hidden,entry} from './hidden.svelte';
import type {List} from './foryou';
import type {Movie} from './deepCuts';

type Verdict='more'|'seen';
type Item=Parameters<typeof entry>[0];
export type Rateable=Movie & {author?:string;book?:{author:string}};
export type Rated=Movie & {updated?:number;halves:number};
export type Profile={
  viewers:[number,string][];ratings:Rated[];taste:Record<string,Verdict>;
  diary:{id:number;day:string;card:Rateable}[];
  reasons:Record<string,{reason:string;card:Rateable}>;
};
const base='/api/v1/cinema/profiles';
const post=(body:unknown)=>({method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body),signal:AbortSignal.timeout(8000)});
export const keyOf=(i:Rateable)=>entry(i).key;
const compact=(i:Rateable)=>({kind:i.kind,id:i.id,title:i.title,year:i.year,poster:i.poster,tmdb:i.tmdb,genreIds:i.genreIds??[],author:i.author||i.book?.author});
export async function readViewer(id:number):Promise<Profile>{
  const r=await appFetch(base+'/'+id,{signal:AbortSignal.timeout(10000)});
  if(!r.ok)throw Error();
  const data=await r.json();
  if(!Array.isArray(data.viewers))throw Error();
  return data;
}
class ForYou<T> {
  viewer=$state(1);
  private depths=$state<Record<number,number>>({});
  depth=$derived(this.depths[this.viewer]??2);
  setDepth(value:number){
    this.depths[this.viewer]=value;
    try{localStorage.setItem('request.depth.'+this.viewer,String(value))}catch{}
  }
  private restoreDepth(id:number){
    try{
      const v=localStorage.getItem('request.depth.'+id);
      if(v&&/^[0-4]$/.test(v))this.depths[id]=Number(v);
    }catch{}
  }
  profile=$state.raw<Profile>({viewers:[[1,'Household']],ratings:[],taste:{},diary:[],reasons:{}});
  name=$derived(this.profile.viewers.find(v=>v[0]===this.viewer)?.[1]??'Household');
  household=$state.raw<Rated[]>([]);
  shared=$state.raw<Record<string,Verdict>>({});
  ratings=$derived(this.viewer===1?[...this.household,...this.profile.ratings]:this.profile.ratings);
  films=$derived(this.ratings.filter((i):i is Rated & {tmdb:string}=>i.kind==='movie'&&!!i.tmdb));
  scores=$derived(new Map(this.ratings.map(r=>[keyOf(r),r.halves])));
  taste=$derived(this.viewer===1?this.shared:this.profile.taste);
  logged=$derived(new Set(this.profile.diary.map(d=>keyOf(d.card))));
  rejected=$derived(new Set(Object.keys(this.profile.reasons)));
  saving=$state(false);
  switching=$state(false);
  problem=$state('');
  private revision=0;
  private profileRevision=0;
  async select(id:number,name?:string){
    if(this.saving||this.busy||this.switching)return;
    this.switching=true;this.problem='';
    try{
      if(name){
        const r=await appFetch(base,post({name}));
        if(r.status===409){this.problem='Choose a different name. Up to 24 profiles can share this library.';return}
        if(!r.ok)throw Error();
        id=await r.json();
      }
      const data=await readViewer(id);
      this.restoreDepth(id);this.profile=data;this.viewer=id;this.profileRevision++;
      try{localStorage.setItem('request.viewer',String(id))}catch{}
    }catch{this.problem='Couldn’t load that profile. Try again.'}
    finally{this.switching=false}
  }
  async init(){
    let id=1;
    try{id=Number(localStorage.getItem('request.viewer'))||1}catch{}
    if(id!==1)return this.select(id);
    const rev=this.profileRevision;
    try{
      const data=await readViewer(1);
      if(this.viewer===1&&rev===this.profileRevision){this.restoreDepth(1);this.profile=data}
    }catch{/* Household movies remain usable without the extended profile. */}
  }
  private async write(item:Rateable,action:string,value:string){
    const r=await appFetch(base+'/'+this.viewer,post({action,value,key:keyOf(item),card:compact(item)}));
    if(!r.ok)throw Error();
    this.profileRevision++;
  }
  async change(item:Rateable,action:'log'|'remove'|'reason',value:string){
    if(this.saving||this.switching||this.busy)return false;
    this.saving=true;this.problem='';
    try{
      await this.write(item,action,value);
      this.profile=await readViewer(this.viewer);
      return true;
    }catch{this.problem='Couldn’t confirm that change. Refresh to check.';return false}
    finally{this.saving=false}
  }
  async rate(item:Rateable,halves:number){
    if(this.saving||this.switching||this.busy)return false;
    this.saving=true;
    const card=compact(item);
    const update=(rows:Rated[])=>[...(halves?[{...card,halves,updated:Math.floor(Date.now()/1000)}]:[]),...rows.filter(r=>keyOf(r)!==keyOf(item))];
    try{
      if(this.viewer===1&&item.kind==='movie'){
        const r=await appFetch('/api/v1/cinema/movie-rating',post({...card,tmdb:Number(item.tmdb),halves}));
        if(!r.ok)throw Error();
        this.revision++;
        this.household=update(this.household);
      }else{
        await this.write(item,'rating',halves?String(halves):'');
        this.profile={...this.profile,ratings:update(this.profile.ratings)};
      }
      return true;
    }catch{return false}finally{this.saving=false}
  }
  lists=$state.raw<List[]>([]);
  cards=$state.raw(new Map<string,T>());

  /** An answer came, or none will. */
  known=$state(false);
  busy=$state(false);
  error=$state('');
  readonly with=(v:Verdict)=>new Set(Object.keys(this.taste).filter(k=>this.taste[k]===v));
  async load(){
    const revision=this.revision;
    try{
      const r=await appFetch('/api/v1/cinema/for-you',{signal:AbortSignal.timeout(12000)});
      if(!r.ok)throw Error();
      const data=await r.json();
      if(!Array.isArray(data?.lists))throw Error();
      // The app knows a book by its name and author, the server by a number.
      const own=new Map<string,string>(), cards=new Map<string,T>();
      for(const [key,card] of Object.entries(data.cards)){
        const mine=key.startsWith('book:')?entry(card as Item).key:key;
        if(mine!==key)own.set(key,mine);
        cards.set(mine,card as T);
      }
      this.lists=own.size?data.lists.map((l:List)=>({...l,picks:l.picks.map(([k,n])=>[own.get(k)??k,n])})):data.lists;
      this.cards=cards;
      if(this.revision===revision)this.household=data.ratings??[];
      if(!this.busy)this.shared=data.taste;
      this.error='';
    }catch{this.error='The lists couldn’t be loaded.'}
    this.known=true;
  }
  /** Says something about a title, or takes it back. */
  async say(item:Item,verdict:Verdict){
    if(this.busy||this.switching||this.saving)return;
    const {key,title}=entry(item), before=this.taste, off=before[key]===verdict;
    this.busy=true;
    const {[key]:_,...rest}=before;
    const next=off?rest:{...rest,[key]:verdict};
    if(this.viewer!==1){
      try{
        await this.write(item as Rateable,'taste',off?'':verdict);
        this.profile={...this.profile,taste:next};this.error='';
      }catch{this.error='Couldn’t save that. Try again.'}finally{this.busy=false}
      return;
    }
    this.shared=next;
    try{
      const r=await appFetch('/api/v1/cinema/for-you',{method:'POST',headers:{'Content-Type':'application/json'},
        body:JSON.stringify({key,title,verdict:off?null:verdict}),signal:AbortSignal.timeout(8000)});
      if(!r.ok)throw Error();
      this.error='';
    }catch{this.shared=before;this.error='Couldn’t save that. Try again.'}
    finally{this.busy=false}
  }
  never=(item:Item)=>this.viewer===1?hidden.set(entry(item),true):this.change(item as Rateable,'reason','dislike');
}
export const forYou=new ForYou<any>();
