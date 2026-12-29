import {entry} from './hidden.svelte';
import type {Shown} from './Shelf.svelte';
import {genres} from './filters';
import {appFetch} from './session';

type Card=Shown & {genres?:string[];genreIds?:number[];minutes?:number;rating?:number;
  votes?:number;critics?:number;home?:string;seasons?:number;ended?:boolean};
export const identity=(item:Card)=>entry(item).key;

// Only cards that enter the viewport count. Send each title once per visit.
const recorded=new Set<string>(),pending=new Set<string>();
let timer:ReturnType<typeof setTimeout>|undefined;
function send(){
  clearTimeout(timer);timer=undefined;
  const batch=Array.from(pending).slice(0,40);
  if(!batch.length)return;
  batch.forEach(k=>pending.delete(k));
  void appFetch('/api/v1/cinema/insights',{method:'POST',keepalive:true,
    headers:{'Content-Type':'application/json'},body:JSON.stringify(batch)})
    .then(r=>{if(!r.ok)batch.forEach(k=>recorded.delete(k))})
    .catch(()=>batch.forEach(k=>recorded.delete(k)));
  if(pending.size)timer=setTimeout(send,1000);
}
if(typeof window!=='undefined')window.addEventListener('pagehide',send);

export function impressions(node:HTMLElement,items:Card[]){
  if(typeof IntersectionObserver==='undefined')return;
  const observer=new IntersectionObserver(entries=>{
    for(const e of entries){
      if(e.intersectionRatio<0.5||document.hidden)continue;
      const key=(e.target as HTMLElement).dataset.impression;
      if(key&&!recorded.has(key)){
        recorded.add(key);pending.add(key);
        timer??=setTimeout(send,1200);
      }
    }
  },{threshold:0.5});
  [...node.children].forEach((tile,n)=>{
    if(!items[n])return;
    (tile as HTMLElement).dataset.impression=identity(items[n]);
    observer.observe(tile);
  });
  return ()=>observer.disconnect();
}

const adaptations:[string,string,number,string][]=[
  ['Pride and Prejudice','Jane Austen',4348,'Pride & Prejudice'],
  ['Frankenstein','Mary Shelley',3035,'Frankenstein'],
  ['Dracula','Bram Stoker',6114,'Bram Stoker’s Dracula'],
  ['The Time Machine','H. G. Wells',2135,'The Time Machine'],
  ['Alice’s Adventures in Wonderland','Lewis Carroll',12092,'Alice in Wonderland'],
  ['The Martian','Andy Weir',286217,'The Martian'],
  ['Dune','Frank Herbert',438631,'Dune'],
  ['The Shining','Stephen King',694,'The Shining'],
  ['The Handmaid’s Tale','Margaret Atwood',-69478,'The Handmaid’s Tale']
];
const normal=(s:string)=>s.toLowerCase().replace(/[^a-z0-9]/g,'');
export function connections<T extends Card>(pool:T[],make:(card:Shown)=>T){
  return adaptations.flatMap(([title,author,id,film])=>{
    const book=pool.find(i=>i.kind==='book'&&normal(i.title)===normal(title)&&normal(i.author||i.book?.author||'')===normal(author));
    if(!book)return [];
    const kind=id<0?'tv':'movie',tmdb=String(Math.abs(id));
    const screen=pool.find(i=>i.kind===kind&&i.tmdb===tmdb)??make({kind,tmdb,title:film,id:'tmdb:'+kind+':'+tmdb,staff:'Based on the book by '+author});
    return [{book,screen}];
  });
}

export function tags(i:Card){
  const tags=new Set((i.genreIds??[]).map(String));
  for(const g of i.genres??[]){
    const match=Object.keys(genres).find(k=>g.toLowerCase().includes(k.toLowerCase()));
    tags.add(match?String(genres[match]):g.toLowerCase());
  }
  const author=i.author||i.book?.author;
  if(author)tags.add('author/'+normal(author));
  return [...tags];
}
export function dailyRows<T extends Card>(pool:T[],positive:Set<string>,hidden:Set<string>,
  seen:Set<string>,uhd:string[],now:Date){
  const weight=new Map<string,number>();
  for(const i of pool){
    const key=identity(i);
    const amount=hidden.has(key)?-3:positive.has(key)?2:0;
    if(amount)for(const tag of tags(i))weight.set(tag,(weight.get(tag)??0)+amount);
  }
  const score=(i:T)=>tags(i).reduce((sum,g)=>sum+(weight.get(g)??0),0);
  const items=pool.filter(i=>!hidden.has(identity(i))&&!positive.has(identity(i))&&i.poster);
  const films=items.filter(i=>i.kind==='movie');
  const month=new Date(Date.UTC(now.getUTCFullYear(),now.getUTCMonth()-1,1)).toISOString().slice(0,7);
  const unseen=(i:T)=>!seen.has(identity(i));
  const rows:{name:string;items:T[];note:string}[]=[];
  function add(name:string,note:string,list:T[]){
    if(list.length)rows.push({name,note,items:list.slice(0,18)});
  }
  add('Picked for you','Based on household viewing, listening and subscriptions.',
    items.filter(i=>score(i)>0).sort((a,b)=>Number(unseen(b))-Number(unseen(a))||score(b)-score(a)));
  add('You missed these last month','First home releases you haven’t browsed.',
    films.filter(i=>i.home?.startsWith(month)&&unseen(i)));
  add('Recently available in 4K','Added to Jellyfin in the last 30 days.',
    uhd.flatMap(k=>items.filter(i=>identity(i)===k)));
  add('Great movies nobody’s watching','At least 7.5 on TMDB with 20 to 999 votes.',
    films.filter(i=>Number(i.rating)>=7.5&&Number(i.votes)>=20&&Number(i.votes)<1000));
  add('One-season wonders','One complete season, start to finish.',
    items.filter(i=>i.kind==='tv'&&i.ended&&i.seasons===1));
  add('Critics hated it, audiences loved it','Under 50% from critics and at least 7 on TMDB.',
    films.filter(i=>i.critics!=null&&i.critics<50&&Number(i.rating)>=7&&Number(i.votes)>=100));
  add('Under 90 minutes and worth it','At least 7 on TMDB.',
    films.filter(i=>i.minutes&&i.minutes<90&&Number(i.rating)>=7));
  if([...weight.values()].some(v=>v>0))add('Something completely outside your usual taste',
    'Try a different genre.',items.filter(i=>unseen(i)&&tags(i).length&&tags(i).every(g=>!weight.has(g))));
  return rows;
}
