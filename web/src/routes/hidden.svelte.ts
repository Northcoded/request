import {appFetch} from './session';

type Item={kind:string;title:string;year?:number;tmdb?:string;imdb?:string;id?:string;author?:string;book?:{author:string}};
type Entry={key:string;title:string};
const words=(s:string)=>s.normalize('NFKD').toLowerCase().replace(/[^\p{L}\p{N}]/gu,'');
export function entry(i:Item):Entry{
  const author=i.author||i.book?.author||'';
  if(i.kind==='book')return {key:'book:'+words(i.title)+':'+words(author),title:[i.title,author].filter(Boolean).join(' · ')};
  const id=i.tmdb?'tmdb:'+i.tmdb:i.imdb?'imdb:'+i.imdb:i.id||words(i.title);
  return {key:i.kind+':'+id,title:i.title+(i.year?' ('+i.year+')':'')};
}

class Hidden {
  rows=$state.raw<Entry[]>([]);
  keys=$derived(new Set(this.rows.map(r=>r.key)));
  visible=(i:Item)=>!this.keys.size||!this.keys.has(entry(i).key);
  busy=$state(false);
  error=$state('');
  private revision=0;
  async load(){
    if(this.busy)return;
    const id=++this.revision;
    try{
      const r=await appFetch('/api/v1/hidden',{signal:AbortSignal.timeout(8000)});
      if(!r.ok)throw Error();
      const rows=await r.json();
      if(id===this.revision){this.rows=rows;this.error=''}
    }catch{if(id===this.revision)this.error='Couldn’t load hidden titles.'}
  }
  async set(item:Entry,hidden:boolean){
    if(this.busy)return;
    this.busy=true;
    this.revision++;
    try{
      const r=await appFetch('/api/v1/hidden',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({item,hidden}),signal:AbortSignal.timeout(8000)});
      if(!r.ok)throw Error();
      const rest=this.rows.filter(row=>row.key!==item.key);
      this.rows=hidden?[item,...rest]:rest;
      this.error='';
    }catch{this.error='Couldn’t save that change. Try again.'}
    finally{this.busy=false}
  }
}
export const hidden=new Hidden();
