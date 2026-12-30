import {appFetch} from './session';
import {hidden,entry} from './hidden.svelte';
import type {List} from './foryou';

type Verdict='more'|'seen';
type Item=Parameters<typeof entry>[0];
class ForYou<T> {
  lists=$state.raw<List[]>([]);
  cards=$state.raw(new Map<string,T>());
  taste=$state.raw<Record<string,Verdict>>({});
  /** An answer came, or none will. */
  known=$state(false);
  busy=$state(false);
  error=$state('');
  readonly with=(v:Verdict)=>new Set(Object.keys(this.taste).filter(k=>this.taste[k]===v));
  async load(){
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
      if(!this.busy)this.taste=data.taste;
      this.error='';
    }catch{this.error='The lists couldn’t be loaded.'}
    this.known=true;
  }
  /** Says something about a title, or takes it back. */
  async say(item:Item,verdict:Verdict){
    if(this.busy)return;
    const {key,title}=entry(item), before=this.taste, off=before[key]===verdict;
    this.busy=true;
    const {[key]:_,...rest}=before;
    this.taste=off?rest:{...rest,[key]:verdict};
    try{
      const r=await appFetch('/api/v1/cinema/for-you',{method:'POST',headers:{'Content-Type':'application/json'},
        body:JSON.stringify({key,title,verdict:off?null:verdict}),signal:AbortSignal.timeout(8000)});
      if(!r.ok)throw Error();
      this.error='';
    }catch{this.taste=before;this.error='Couldn’t save that. Try again.'}
    finally{this.busy=false}
  }
  never=(item:Item)=>hidden.set(entry(item),true);
}
export const forYou=new ForYou<any>();
