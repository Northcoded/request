<script lang="ts">
  import Shelf from './Shelf.svelte';
  import {once,type Card,type Info} from './titles';
  import {emptyFilters,genres,queryFor} from './filters';
  import {hidden} from './hidden.svelte';
  let {info,item,open,couch}:{info:Info;item:Card;open:(i:Card)=>void;couch:boolean}=$props();
  type Choice={name:string;paths:string[];author?:string};
  type Book={title:string;key:string;author_name:string[];cover_i?:number;first_publish_year?:number};
  const roles:Record<string,string>={Director:'director',Music:'music',Cinematography:'camera',Novel:'novel',Writer:'writer'};
  const options=$derived.by(()=>{
    const links:Choice[]=[];
    for(const person of info.crew??[]){
      for(const job of person.jobs.split(', ')){
        if(!roles[job])continue;
        links.push({name:job+' · '+person.name,paths:['cinema/connections/'+roles[job]+'/'+person.id]});
        if(job==='Novel')links.push({name:'Books by '+person.name,author:person.name,paths:[]});
      }
    }
    const year=info.card?.year||item.year,genre=info.genres.find(g=>genres[g]);
    if(year){
      const decade=year-year%10;
      const path=queryFor(item.kind,{...emptyFilters(),year:decade,genres:genre?[genre]:[]});
      if(path)links.push({name:decade+'s '+(genre||'titles'),paths:[path]});
    }
    for(const k of info.keywords??[])links.push({name:k.name,paths:['movie','tv'].map(kind=>'cinema/explore/'+kind+'?keyword='+k.id)});
    return links;
  });
  let selected=$state.raw<Choice>(),items=$state.raw<Card[]>([]),message=$state('');
  const visible=$derived(items.filter(i=>hidden.visible(i)&&!(i.kind===item.kind&&i.tmdb===item.tmdb)));
  async function books(author:string){
    const found=await once<Book[]>('books/search?q='+encodeURIComponent(author));
    return found.filter(b=>b.author_name?.some(a=>a.toLowerCase()===author.toLowerCase()))
      .map(b=>({kind:'book',id:b.key,title:b.title,author:b.author_name.join(', '),year:b.first_publish_year,poster:b.cover_i?'/api/v1/books/cover/id/'+b.cover_i:undefined}));
  }
  async function choose(choice:Choice){
    if(selected===choice){selected=undefined;return}
    selected=choice;items=[];message='Finding connections…';
    const results=await Promise.allSettled<Card[]>(choice.author?[books(choice.author)]:choice.paths.map(path=>once<Card[]>(path)));
    if(selected!==choice)return;
    items=[...new Map(results.flatMap(r=>r.status==='fulfilled'?r.value:[]).map(i=>[i.id,i])).values()];
    message=results.every(r=>r.status==='rejected')?'Couldn’t load this connection.':'';
  }
</script>
{#if options.length}
  <section aria-label="Connections">
    <h2>Follow a connection</h2>
    <div>{#each options as option}
      <button aria-pressed={selected===option} onclick={()=>choose(option)}>{option.name}</button>
    {/each}</div>
    {#if selected&&(message||!visible.length)}<p role="status">{message||'No other titles found.'}</p>{/if}
  </section>
  {#if selected&&visible.length}<Shelf row={{name:selected.name,items:visible}} {open} {couch} near={()=>{}} away={()=>{}}/>{/if}
{/if}
<style>
  section{padding:24px 0}
  h2{margin:0 0 14px;padding:0 var(--pad);font-size:1.2rem}
  p{margin:8px var(--pad) 0}
  /* The same chips as everywhere else. They keep their width and slide off the edge of a phone. */
  div{display:flex;gap:7px;overflow-x:auto;scrollbar-width:none;padding:3px var(--pad)}
  div::-webkit-scrollbar{display:none}
  div button{flex:none;min-height:44px;padding:0 14px;background:none;color:inherit;border:2px solid #ffffff4d;font:700 15px var(--face);white-space:nowrap;cursor:pointer}
  div button:hover{border-color:var(--hot)}
  div button[aria-pressed=true]{background:var(--ink);border-color:var(--ink);color:var(--bg)}
  div button:focus-visible{outline:2px solid var(--hot);outline-offset:2px}
</style>
