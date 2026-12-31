// What to recommend, worked out from the lists Request reads and what this household watched.
// One order for Home and the For you page, so the two never disagree.
import {identity,tags} from './daily';
import type {Shown} from './Shelf.svelte';

export type List={id:string;name:string;short:string;group:string;note:string;total:number;/** Which titles, and their place on the list. */picks:[string,number][];problem?:string|null;needs?:string|null};
type Card=Shown & {genres?:string[];genreIds?:number[];rating?:number;votes?:number;overview?:string;/** How many lists have it, of all that were read. */lists?:number};
export type Taste={boost?:(i:Card)=>number;penalty?:(i:Card)=>number;scores?:Map<string,number>;likes:Set<string>;more:Set<string>;/** Not for this household. */hidden:Set<string>;/** Known already, so no use as a recommendation. */known:Set<string>;/** Shown before. */seen:Set<string>};
export type Pick<T>=T & {tag?:string;why?:string;worth:number;on:string[]};

const spread=(key:string,day:number)=>{let n=day*2654435761>>>0;for(const c of key)n=Math.imul(n^c.charCodeAt(0),16777619)>>>0;return n/4294967296};
/** A list by one person says more about someone's taste than a genre does. */
const marks=(card:Card,on:List[])=>[...tags(card),...on.filter(l=>l.group==='Directors'||l.group==='Tarantino').map(l=>'list/'+l.id)];

export function recommend<T extends Card>(cards:Map<string,T>,lists:List[],pool:T[],taste:Taste,day:number):Pick<T>[]{
  const on=new Map<string,List[]>(), place=new Map<string,number>();
  for(const list of lists)for(const [key,at] of list.picks){
    const all=on.get(key);
    if(all)all.push(list);else on.set(key,[list]);
    place.set(key,Math.min(place.get(key)??999,at));
  }
  // What they like, by genre, author and director.
  const weight=new Map<string,number>(), liked:{title:string;marks:Set<string>}[]=[], counted=new Set<string>();
  for(const card of [...pool,...cards.values()]){
    const key=identity(card);
    if(counted.has(key))continue;
    counted.add(key);
    const halves=taste.scores?.get(key);
    const amount=taste.hidden.has(key)?-2:halves!==undefined?halves-6:taste.more.has(key)?4:taste.likes.has(key)?1:0;
    if(!amount)continue;
    const all=marks(card,on.get(key)??[]);
    for(const m of all)weight.set(m,(weight.get(m)??0)+amount*(m.startsWith('list/')?2:1));
    if(amount>0)liked.push({title:card.title,marks:new Set(all)});
  }
  const most=Math.max(1,...[...weight.values()].map(Math.abs));
  const picks:Pick<T>[]=[];
  for(const [key,lists] of on){
    const card=cards.get(key);
    if(!card?.poster||taste.scores?.has(key)||taste.hidden.has(key)||taste.known.has(key)||taste.likes.has(key)||taste.more.has(key))continue;
    const all=marks(card,lists);
    const fit=all.reduce((n,m)=>n+(weight.get(m)??0)/most,0)/Math.sqrt(all.length||1);
    const everywhere=Number(card.lists)||0;
    const worth=2*fit+(taste.boost?.(card)??0)-(taste.penalty?.(card)??0)+Math.min(1.6,Math.log2(everywhere+1)*.28)+Math.min(2,.7*(lists.length-1))+1/(1+(place.get(key)??0)/12)
      +Math.max(0,Math.min(1,(Number(card.rating)||6.5)-6.5))*.6-(taste.seen.has(key)?1.2:0)+spread(key,day)*1.4;
    const names=[...new Set(lists.map(l=>l.short))];
    // Only when two things match, one of them more than a shared genre would by itself.
    const like=fit>.35?liked.map(l=>({l,n:all.filter(m=>l.marks.has(m)).length})).filter(x=>x.n>1).sort((a,b)=>b.n-a.n)[0]?.l:undefined;
    picks.push({...card,worth,on:lists.map(l=>l.id),
      tag:everywhere>2&&everywhere>=names.length?names[0]+' · On '+everywhere+' lists':names.length>2?names[0]+' + '+(names.length-1)+' more':names.join(' · '),
      why:Math.max(names.length,everywhere)>2?'On '+Math.max(names.length,everywhere)+' lists':like?'If you liked '+like.title:names[0]});
  }
  picks.sort((a,b)=>b.worth-a.worth);
  // The best ones, without five of the same in a row.
  const out:Pick<T>[]=[], kinds=new Map<string,number>(), from=new Map<string,number>();
  while(picks.length&&out.length<60){
    let best=0,top=-Infinity;
    for(let n=0;n<Math.min(picks.length,120);n++){
      const p=picks[n], score=p.worth-(p.genreIds?.length ?out.slice(-5).filter(i=>i.genreIds?.[0]===p.genreIds?.[0]).length*.85:0)-.45*(kinds.get(p.kind)??0)-.3*Math.max(...p.on.map(id=>from.get(id)??0));
      if(score>top){top=score;best=n}
    }
    const [p]=picks.splice(best,1);
    out.push(p);
    kinds.set(p.kind,(kinds.get(p.kind)??0)+1);
    for(const id of p.on)from.set(id,(from.get(id)??0)+1);
    // What came long ago no longer matters.
    if(out.length%6===0)for(const m of [kinds,from])for(const [k,n] of m)m.set(k,n/2);
  }
  return [...out,...picks];
}
