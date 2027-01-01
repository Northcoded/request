<script lang="ts">
  import {onMount} from 'svelte';
  import {appFetch} from './session';
  import {forYou,keyOf,type Rateable} from './foryou.svelte';
  import {hidden} from './hidden.svelte';
  import {linkStories,media,type Story} from './storyLinks';
  import {searchAt,type Find} from './archive.svelte';
  import {once,worldAt} from './titles';
  import type {Movie} from './deepCuts';
  import Shelf from './Shelf.svelte';
  import Taped from './Taped.svelte';
  import Chips from './Chips.svelte';
  let {inventory,open,selected=$bindable('')}:{inventory:Movie[];open:(i:Movie|Find)=>void;selected:string}=$props();
  let cards=$state.raw<Movie[]>([]),loading=$state(true),failed=$state(false),offline=$state(false);
  let format=$state(''),term=$state(''),audio=$state.raw<Find[]>([]),archiveError=$state(false);
  let interviews=$state.raw<Find[]>([]),audioLoading=$state(false);
  const names:Record<string,string>={movie:'Movies',tv:'TV shows',book:'Audiobooks'};
  onMount(()=>{
    const ctrl=new AbortController();
    void appFetch('/api/v1/cinema/connections',{signal:ctrl.signal}).then(async r=>{
      if(!r.ok)throw Error();
      const data=await r.json();
      if(!Array.isArray(data.items))throw Error();
      cards=data.items;offline=[data.semantic,data.style].includes('offline');
    }).catch(()=>failed=true).finally(()=>loading=false);
    return ()=>ctrl.abort();
  });
  const pool=$derived.by(()=>{
    const map=new Map<string,Story>();
    for(const i of [...forYou.ratings,...forYou.cards.values(),...inventory,...cards] as (Rateable & {book?:{finished?:boolean}})[]){
      if(!media.includes(i.kind)||!i.title||!hidden.visible(i))continue;
      const key=keyOf(i);
      if(forYou.rejected.has(key))continue;
      const prev=map.get(key);
      map.set(key,{...prev,...i,key,author:i.author||i.book?.author||prev?.author,watched:forYou.viewer===1&&(prev?.watched||i.watched||i.book?.finished)});
    }
    return [...map.values()];
  });
  const favourites=$derived(pool.filter(i=>(forYou.scores.get(i.key)??0)>=8).sort((a,b)=>forYou.scores.get(b.key)!-forYou.scores.get(a.key)!));
  const seed=$derived(pool.find(i=>i.key===selected)??favourites[0]);
  const choices=$derived((term.trim()?pool:favourites).filter(i=>i.title.toLowerCase().includes(term.trim().toLowerCase())).slice(0,12));
  let screen=$state.raw<Movie[]>([]);
  $effect(()=>{
    const book=seed;
    screen=[];
    if(book?.kind!=='book'||!book.author)return;
    let live=true;
    const timer=setTimeout(()=>{
      void once(worldAt({title:book.title,author:book.author!,work:book.id})).then(world=>{
        if(live)screen=world.screen??[];
      }).catch(()=>{});
    },250);
    return ()=>{live=false;clearTimeout(timer)};
  });
  const excluded=$derived(new Set([...forYou.logged,...forYou.with('seen'),...forYou.rejected]));
  const screens=$derived(screen.filter(i=>hidden.visible(i)&&!excluded.has(keyOf(i))&&!forYou.scores.has(keyOf(i))&&
    !pool.some(p=>p.key===keyOf(i)&&p.watched)));
  const matches=$derived(seed?linkStories(seed,pool,forYou.scores,new Set([...excluded,...screens.map(keyOf)])):undefined);
  const speaker=$derived(seed?.author||seed?.people?.find(p=>/Director|Creator|Writer/.test(p[2]))?.[1]||seed?.people?.find(p=>p[2]==='Cast')?.[1]);
  $effect(()=>{
    const name=speaker;
    interviews=[];
    if(!name||format&&format!=='archive')return;
    let live=true;
    const timer=setTimeout(()=>{
      void once(searchAt(name.slice(0,95)+' interview','',1)).then(v=>{
        if(live)interviews=v.items.filter(i=>/interview|in conversation/i.test(i.title)).slice(0,8);
      }).catch(()=>{});
    },400);
    return ()=>{live=false;clearTimeout(timer)};
  });
  $effect(()=>{
    const book=seed?.kind==='book'?seed:undefined;
    audio=[];archiveError=false;
    if(!book||format&&format!=='archive')return;
    audioLoading=true;
    let live=true;
    const timer=setTimeout(()=>{
      void once(searchAt(book.title.slice(0,110),'audio',1)).then(v=>{if(live)audio=v.items.slice(0,10)}).catch(()=>{if(live)archiveError=true}).finally(()=>{if(live)audioLoading=false});
    },250);
    return ()=>{live=false;clearTimeout(timer)};
  });
</script>
<section aria-label="Connections">
  <div class="intro">
    <h2>Connections</h2>
    <p>Start with a favourite or search your catalogue. Four stars or more puts a title here.</p>
    <input type="search" aria-label="Find a starting title" placeholder="Movie, show or audiobook" bind:value={term}/>
    <div class="choices">
      {#each choices as i (i.key)}
        <button aria-pressed={seed?.key===i.key} onclick={()=>{selected=i.key;term='';format=''}}>{i.title} · {names[i.kind]}</button>
      {:else}<span>{term?'No matching titles.':'Rate a title or search above.'}</span>{/each}
    </div>
    {#if loading}<p role="status">Looking for connections…</p>
    {:else if failed}<p role="status">Catalogue unavailable. Using loaded titles.</p>
    {:else if offline}<p role="status">Ollama is offline. Using saved matches.</p>{/if}
    {#if seed}<h3>From {seed.title}</h3>
      {#if seed.style&&Object.keys(seed.style).length}<p>Ollama suggests · {Object.values(seed.style).join(' · ')}</p>{/if}
    {/if}
  </div>
  {#if seed&&matches}
    <Chips label="Show connections" bind:value={format} options={[{value:'',name:'All'},...media.map(value=>({value,name:names[value]})),{value:'archive',name:'Archive'}]}/>
    {#if format!=='archive'}
      {@const pair=matches.companion}
      {#if pair&&(!format||format===pair.kind)}
        <Shelf row={{name:seed.kind==='movie'&&pair.kind==='movie'?'Double feature':'A companion pick',items:[{...seed,tag:'Your starting point'},pair]}} {open}/>
      {/if}
      {@const confirmed=[...screens.map(i=>({...i,tag:'Screen adaptation'})),...matches.confirmed].filter(i=>!format||i.kind===format)}
      {#if confirmed.length}<Shelf row={{name:'Adaptations and influences',items:confirmed}} {open}/>{/if}
      {@const versions=matches.adaptations.filter(i=>!format||i.kind===format)}
      {#if versions.length}<Shelf row={{name:'Same title, another medium',items:versions}} {open}/>{/if}
      {#each matches.rows as row}
        {#if row.items.length&&(!format||row.kind===format)}
          <Shelf row={{name:names[row.kind],items:row.items,look:row.kind==='book'?'square':undefined}} {open}/>
        {/if}
      {/each}
      {#if !loading&&!confirmed.length&&!versions.length&&(!pair||format&&pair.kind!==format)&&!matches.rows.some(r=>r.items.length&&(!format||r.kind===format))}
        <p class="intro">No related titles in this selection yet.</p>
      {/if}
    {/if}
    {#if !format||format==='archive'}
      {#key seed.key}
        {#if seed.kind==='book'}
          {#if audio.length}<Shelf row={{name:'Archive audio matching the title',items:audio,look:'square'}} {open}/>
          {:else if archiveError}<p class="intro">Archive audio unavailable.</p>
          {:else}<p class="intro">{audioLoading?'Searching Archive audio…':'No matching Archive audio.'}</p>{/if}
        {:else}
          <Taped film={{title:seed.title,year:seed.year,tmdb:seed.tmdb}} show={seed.kind==='tv'} {open}/>
        {/if}
      {/key}
      {#if interviews.length}<Shelf row={{name:'Interview search · '+speaker,items:interviews,look:'wide'}} {open}/>{/if}
    {/if}
  {/if}
</section>
<style>
  .intro{margin:1rem var(--pad) 2rem}
  h2,h3{font:800 clamp(1.7rem,4vw,3.7rem)/1.1 var(--face);letter-spacing:-.04em;margin:1rem 0;overflow-wrap:anywhere}
  h3{font-size:clamp(1.4rem,3vw,2.5rem)}
  p{line-height:1.5;margin:.7rem 0}
  input,button{min-height:44px;border:1px solid #fff6;color:inherit;background:transparent;padding:.6rem .9rem}
  input{width:min(100%,30rem);box-sizing:border-box}
  .choices{display:flex;gap:.5rem;overflow:auto;padding:.65rem 0}
  button{flex:none;max-width:80vw;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;cursor:pointer}
  button[aria-pressed=true]{background:var(--hot);color:#111;border-color:var(--hot)}
</style>
