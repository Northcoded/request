<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { AudioLines, ArrowLeft, ChevronLeft, ChevronRight, Search, Settings, Heart, Shuffle, X, Plus, Check, Library, Download, Play } from 'lucide-svelte';
  import { appFetch } from './session';
  import './cinema.css';

  type Book = {id:string;title:string;author:string;reader:string;description:string;url:string;progress:number|null;finished:boolean;last_played:number;seconds:number};
  type Item = {id:string;title:string;year?:number;kind:string;genres?:string[];genreIds?:number[];overview?:string;poster?:string;backdrop?:string;link?:string;tmdb?:string;imdb?:string;minutes?:number;rating?:number;book?:Book};
  type JellyMatch = Pick<Item,'id'|'kind'|'tmdb'|'imdb'> & {link:string};
  type Shelf = {name:string;items:Item[];note?:string;wide?:boolean};
  let {books,picks,leave,streaming,problem}:{
    books:Book[];picks:readonly (readonly unknown[])[];leave:(to:string,title?:string,year?:number)=>void;streaming:boolean;problem:string
  }=$props();
  const tabs=['Home','Movies','TV Shows','Audiobooks','Video Store'];
  let tab=$state('Home'), query=$state(''), showSearch=$state(false), focused=$state<Item>(), input=$state<HTMLInputElement>();
  let loading=$state(true), searching=$state(false), warning=$state(''), persisted=$state(true);
  let results=$state.raw<Item[]>([]), library=$state.raw<Item[]>([]), local=$state.raw<Item[]>([]);
  let online=$state.raw<Record<string,Item[]>>({}), saved=$state<Record<string,Item>>({});
  let hasTmdb=$state(false), hasJelly=$state(false), more=$state(false), page=0, paging=$state(false);
  let jellyLinks=$state.raw(new Map<string,string>()), availabilityWarning=$state(false);
  let availabilityRequest:AbortController|undefined;
  const storageKey='request.shelf.v1';
  const url='/api/v1/cinema/';
  const words=(s:string)=>s.normalize('NFD').replace(/[\u0300-\u036f]/g,'').toLowerCase();
  const hits=(i:Item,q:string)=>words([i.title,i.year,i.book?.author,i.book?.reader,...(i.genres||[])].join(' ')).includes(words(q));
  function keys(i:Pick<Item,'id'|'kind'|'tmdb'|'imdb'>) {
    return [i.id,...(i.tmdb?[i.kind+':tmdb:'+i.tmdb]:[]),...(i.imdb?[i.kind+':imdb:'+i.imdb]:[])];
  }
  function unique(xs:Item[],limit=100) {
    const found=new Set<string>(),out:Item[]=[];
    for(const i of xs){
      if(!i?.title || keys(i).some(k=>found.has(k)))continue;
      keys(i).forEach(k=>found.add(k));out.push(i);
      if(out.length>=limit)break;
    }
    return out;
  }
  const known=$derived(new Map(library.flatMap(i=>keys(i).map(k=>[k,i] as const))));
  function enrich(i:Item):Item {
    const match=keys(i).map(k=>known.get(k)).find(Boolean);
    if(match)return {...i,...match,poster:match.poster||i.poster,backdrop:match.backdrop||i.backdrop};
    const link=keys(i).map(k=>jellyLinks.get(k)).find(Boolean);
    return link?{...i,link}:i;
  }
  const audio=$derived(books.map((b):Item=>({id:'book:'+b.id,title:b.title,kind:'book',overview:b.description,book:b,
    poster:'/api/v1/library/books/'+encodeURIComponent(b.id)+'/cover',minutes:Math.round(b.seconds/60),link:b.url})));
  const classics=$derived(picks.map((p):Item=>({id:'classic:'+p[0],title:String(p[0]),year:Number(p[3]),kind:'book',poster:String(p[5]),overview:String(p[2])})));
  const listening=$derived(audio.filter(i=>i.book?.progress&&!i.book.finished).sort((a,b)=>(b.book?.last_played||0)-(a.book?.last_played||0)));
  const movies=$derived(unique([...(online.movies||[]).map(enrich),...library.filter(i=>i.kind==='movie'),...local.filter(i=>i.kind==='movie').slice(0,70).map(enrich)]));
  const shows=$derived(unique([...(online.series||[]).map(enrich),...library.filter(i=>i.kind==='tv'),...local.filter(i=>i.kind==='tv').slice(0,70).map(enrich)]));
  const comedies=$derived(unique([...(online.comedy||[]).map(enrich),...movies.filter(i=>i.genreIds?.includes(35)||i.genres?.includes('Comedy'))]));
  const vintage=$derived(unique([...(online.classics||[]).map(enrich),...movies.filter(i=>i.year&&i.year<=1960)]));
  const tapes=$derived(unique([...movies,...comedies,...vintage]));
  const watchlist=$derived(Object.values(saved).map(enrich).reverse());
  const inventory=$derived([...library,...audio,...classics,...movies,...shows,...tapes,...local]);
  const searchItems=$derived(query.trim()?unique([
    ...results.map(enrich),...inventory.filter(i=>hits(i,query.trim())).map(enrich)
  ],120):[]);
  const store=$derived(tab==='Video Store'), reading=$derived(tab==='Audiobooks');
  const pool=$derived(reading?[...listening,...audio,...classics]:tab==='TV Shows'?shows:tab==='My list'?watchlist:movies);
  const spotlight=$derived(focused ? enrich(focused) : pool[0]);
  const short=(i:Item)=>!!i.minutes&&i.minutes<90;
  const late=new Date().getHours()>=21;
  const shelves=$derived.by(()=>{
    let rows:Shelf[]=[];
    if(query.trim())rows=[{name:'Search results',items:searchItems}];
    else if(focused){
      const related=focused.kind==='tv'?shows:focused.kind==='book'?[...audio,...classics]:tapes;
      const ids=keys(focused);
      const similar=related.filter(i=>!keys(i).some(k=>ids.includes(k)));
      const common=similar.filter(i=>i.genreIds?.some(g=>focused?.genreIds?.includes(g))||i.genres?.some(g=>focused?.genres?.includes(g)));
      rows=[{name:'From page to screen',items:inventory.filter(i=>i.kind!==focused?.kind && words(i.title)===words(focused?.title||''))},
        {name:common.length?'In the same vein':'More to explore',items:common.length?common:similar,wide:focused.kind!=='book'}];
    } else if(store)rows=[
      {name:'Staff Picks',items:tapes.filter((_,n)=>n%3===0).slice(0,12)},
      {name:'Comedy aisle',items:comedies},{name:'From the vault',items:vintage},{name:'The back wall',items:tapes}];
    else if(reading)rows=[{name:'Continue listening',items:listening},{name:'Perfect for a long drive',items:audio.filter(i=>(i.minutes||0)>300)},
      {name:'Your shelves',items:audio},{name:'Classics worth revisiting',items:classics}];
    else if(tab==='TV Shows')rows=[{name:'Series in Jellyfin',items:library.filter(i=>i.kind==='tv'),wide:true},
      {name:'Series to explore',items:shows},{name:'A little mystery',items:shows.filter(i=>i.genreIds?.includes(9648)||i.genres?.includes('Mystery'))}];
    else if(tab==='My list') rows=[{name:'Saved on this device',items:watchlist}];
    else rows=[
      {name:'In Jellyfin',items:library.filter(i=>tab==='Home'||i.kind==='movie'),wide:true},
      {name:'Late Night Comedies',note:'One more before bed.',items:comedies},
      {name:'Classic cinema',note:'Before 1961. Bring your own intermission.',items:vintage,wide:true},
      {name:'Movies to explore',items:movies},
      {name:'Under 90 minutes',items:movies.filter(short)},
      ...(tab==='Home'?[{name:'Continue listening',items:listening},{name:'TV Shows',items:shows,wide:true},{name:'Off the bookshelf',items:audio.length?audio:classics}]:[])];
    return rows.filter(r=>r.items.length);
  });
  async function get<T>(path:string,signal?:AbortSignal):Promise<T>{
    const response=await appFetch(url+path,{signal:signal||AbortSignal.timeout(16000)});
    if(!response.ok)throw new Error(String(response.status));
    return response.json();
  }
  async function nextPage(){
    paging=true;
    try{
      const data=await get<{items:Item[];total:number}>('library?page='+page);
      hasJelly=true;page++;more=data.total>page*100;
      library=unique([...library,...data.items],1000000);
    }catch(e){if(String(e)!=='Error: 503')warning='Jellyfin is unavailable. Check its address and key.'}
    finally{paging=false}
  }
  async function indexJellyfin(signal:AbortSignal){
    const links=new Map<string,string>();
    let next:number|null=0;
    try{
      // Index just the provider IDs and links; keep browsing results paginated.
      while(next!==null&&!signal.aborted){
        const data:{items:JellyMatch[];next_page:number|null}=await get(
          'library?match_only=true&page='+next,AbortSignal.any([signal,AbortSignal.timeout(16000)]));
        if(signal.aborted)return;
        for(const item of data.items){
          for(const key of keys(item))if(!links.has(key))links.set(key,item.link);
        }
        jellyLinks=new Map(links);
        next=data.next_page;
      }
    }catch{if(!signal.aborted)availabilityWarning=true}
  }
  async function load(){
    availabilityRequest?.abort();
    const ctrl=availabilityRequest=new AbortController();
    jellyLinks=new Map();availabilityWarning=false;
    loading=true;warning='';page=0;library=[];hasJelly=false;more=false;online={};hasTmdb=false;
    async function shelf(name:string){
      const list=await get<Item[]>('discover/'+name);
      online={...online,[name]:list};
    }
    async function discover(){
      try{await shelf('movies');hasTmdb=true;
        const checks=await Promise.allSettled(['series','classics','comedy'].map(shelf));
        if(checks.some(c=>c.status==='rejected'))warning='Some TMDB shelves could not load.';
      }catch(e){if(String(e)!=='Error: 503')warning='TMDB is unavailable. Check your read token or connection.'}
    }
    const firstPage=nextPage().then(()=>{if(more&&!ctrl.signal.aborted)void indexJellyfin(ctrl.signal)});
    await Promise.all([firstPage,discover(),get<Item[]>('local').then(v=>{if(Array.isArray(v))local=v}).catch(e=>{if(String(e)!=='Error: 404')warning='Could not read the local catalogue.'})]);
    loading=false;
  }
  function switchTo(name:string){
    tab=name;focused=undefined;showSearch=false;query='';window.scrollTo(0,0);
  }
  function detail(i:Item){
    focused=i;showSearch=false;query='';window.scrollTo(0,0);
    void tick().then(()=>document.getElementById('friday-title')?.focus());
  }
  function toggle(i:Item){
    const found=keys(i).find(k=>saved[k]);
    if(found) {
      for(const key of keys(i))delete saved[key];
    }
    else {
      const {book,link,...data}=i;
      saved[i.tmdb?i.kind+':tmdb:'+i.tmdb:i.id]=data;
    }
    try{localStorage.setItem(storageKey,JSON.stringify(saved))}catch{persisted=false}
  }
  let trouble=$state(false);
  $effect(()=>{
    const q=query.trim();
    results=[];searching=false;trouble=false;
    if(q.length<2||(!hasJelly&&!hasTmdb))return;
    const paths=[...(hasTmdb?['discover/search']:[]),...(hasJelly?['library']:[])];
    const ctrl=new AbortController();searching=true;
    const timer=setTimeout(async()=>{
      const values=await Promise.allSettled(paths.map(p=>get<Item[]|{items:Item[]}>(p+'?q='+encodeURIComponent(q),ctrl.signal)));
      if(ctrl.signal.aborted)return;
      trouble=values.some(v=>v.status==='rejected');
      results=values.flatMap(v=>v.status==='fulfilled'?(Array.isArray(v.value)?v.value:v.value.items):[]);
      results=unique(results.sort((a,b)=>Number(!!b.link)-Number(!!a.link)));
      searching=false;
    },350);
    const timeout=setTimeout(()=>{if(searching){ctrl.abort();searching=false;trouble=true}},18000);
    return ()=>{clearTimeout(timer);clearTimeout(timeout);ctrl.abort()};
  });
  onMount(()=>{
    try{saved=JSON.parse(localStorage.getItem(storageKey)||'{}')||{}}catch{persisted=false}
    void load();
    return ()=>availabilityRequest?.abort();
  });
  let shade=$state('22, 19, 24');
  function tint(img:HTMLImageElement){
    try{
      const canvas=document.createElement('canvas');canvas.width=canvas.height=1;
      const ctx=canvas.getContext('2d');if(!ctx)return;ctx.drawImage(img,0,0,1,1);
      shade=Array.from(ctx.getImageData(0,0,1,1).data.slice(0,3)).map(x=>Math.round(x*.39)).join(',');
    }catch{shade='22, 19, 24'}
  }
  function goSearch(){showSearch=true;void tick().then(()=>input?.focus())}
  function move(el:HTMLElement,n:number){const rail=el.parentElement?.nextElementSibling;rail?.scrollBy({left:n*rail.clientWidth*.83})}
</script>
<div class="fn" class:reading={focused?focused.kind==="book":reading} class:store={store&&!focused} style="--tone:{shade}">
  <div class="fnbar" role="navigation" aria-label="Discovery">
    <button class="fnlogo" onclick={()=>switchTo('Home')}><AudioLines/>Request</button>
    <div class="fntabs">{#each tabs as t}
      <button aria-current={tab===t?'page':undefined} onclick={()=>switchTo(t)}>{t}</button>
    {/each}</div>
    <div class="fntools">
      <button aria-label="Search everything" onclick={goSearch}><Search/></button>
      <button aria-label="My list" onclick={()=>switchTo('My list')}><Heart/></button>
      <button aria-label="Audiobook library" onclick={()=>leave('Library')}><Library/></button>
      <button aria-label="Downloads" onclick={()=>leave('Downloads')}><Download/></button>
      <button aria-label="Settings" onclick={()=>leave('Settings')}><Settings/></button>
    </div>
  </div>
  {#if showSearch}
    <div class="fnsearch"><Search/><input bind:this={input} bind:value={query} maxlength="120" aria-label="Find a title" placeholder="Movies, series and books" onkeydown={e=>{if(e.key==='Escape'){showSearch=false;query=''}}}/>
      <button aria-label="Close search" onclick={()=>{showSearch=false;query=''}}><X/></button>
    </div>
  {/if}
  {#if query.trim()}
    <div class="fninfo" role="status">
      {searching?'Searching…':trouble?'Some sources are unavailable.':!searchItems.length?'No matching titles here.':''}
      <button onclick={()=>leave('Browse',query.trim())}>Search audiobook providers for “{query.trim()}” →</button>
    </div>
  {:else}
    {@const i=spotlight}
    {@const shop=store&&!focused}
    <div class="fnhero" class:shop class:paper={i?.kind==='book'}>
      {#if shop||!i}
        <img class="fnscene" src="/friday-night.webp" alt=""/>
      {:else if i.backdrop||i.poster}
        {#key i.id}
          <img class="fnscene" class:portrait={!i.backdrop} src={i.backdrop||i.poster} crossorigin="anonymous" alt="" referrerpolicy="no-referrer" onload={e=>tint(e.currentTarget as HTMLImageElement)} onerror={e=>e.currentTarget.setAttribute("hidden","")}/>
        {/key}
      {/if}
      <div class="fncopy">
        {#if focused}<button class="fnback" onclick={()=>switchTo(tab)}><ArrowLeft size={16}/> {tab}</button>{/if}
        {#if shop}
          <small>Request presents</small>
          <h1>Video Store</h1>
          <p>Open late. No rewind fees.</p>
          {#if tapes.length}<button class="fnaction" onclick={()=>detail(tapes[Math.floor(Math.random()*tapes.length)])}><Shuffle size={18}/> Random rental</button>
          {:else}<p>{loading?'Stocking the shelves…':'Connect TMDB or Jellyfin to fill the aisles.'}</p>{/if}
        {:else if i}
          <small>{i.kind==='book'?'Audiobooks':i.kind==='tv'?'TV Shows':late?'Late night feature':'Featured movie'} {i.link&&!i.book?' · In Jellyfin':''}</small>
          <h1 id="friday-title" tabindex="-1">{i.title}</h1>
          <b>{[i.book?.author,i.year,i.minutes?i.minutes+' min':'',...(i.genres||[]).slice(0,3)].filter(Boolean).join('  ·  ')}</b>
          {#if i.overview}<p class:cut={!focused}>{i.overview}</p>{/if}
          <div class="fnactions">
            {#if i.link&&/^https?:\/\//i.test(i.link)}
              <a class="fnaction" href={i.link} target="_blank" rel="noreferrer"><Play size={16} fill="currentColor"/> Open in {i.book?'Audiobookshelf':'Jellyfin'}</a>
            {:else if i.kind==='book'}
              <button class="fnaction" onclick={()=>leave('Browse',i.title)}>Find audiobook</button>
            {:else if !focused}
              <button class="fnaction" onclick={()=>detail(i)}>View details</button>
            {:else if streaming&&i.kind==='movie'}
              <button class="fnaction" onclick={()=>leave('Settings',i.title,i.year)}>Set up cached movie</button>
            {/if}
            {#if i.kind!=='book'}
              {@const kept=keys(i).some(k=>saved[k])}
              <button class="fnoutline" aria-pressed={kept} onclick={()=>toggle(i)}>{#if kept}<Check size={17}/> Saved{:else}<Plus size={17}/> My list{/if}</button>
            {/if}
          </div>
        {:else}
          <small>Request · {tab}</small>
          <h1>{tab==='My list'?'My list':tab==='Home'?'Open late.':tab}</h1>
          <p>{tab==='My list'?'Save movies and series on this browser.':loading?'Finding tonight’s picks…':'Connect TMDB or Jellyfin for movie and series discovery.'}</p>
          <button class="fnaction" onclick={goSearch}><Search size={18}/> Search titles</button>
        {/if}
      </div>
    </div>
  {/if}
  {#if reading||focused?.kind==='book'}<div class="fninfo"><button class="fnaction" onclick={()=>leave('Home')}>Browse audiobooks →</button></div>{/if}
  {#if !persisted||warning||availabilityWarning||problem}
    <div class="fninfo" role="status">
      {#if !persisted}Browser storage unavailable. Changes may be lost.{/if}
      {#if problem}Downloads are off. {problem}{/if}
      {#if warning}{warning} {/if}
      {#if availabilityWarning}Could not check all Jellyfin matches. {/if}
      {#if warning||availabilityWarning}<button disabled={loading} onclick={load}>Retry</button>{/if}
    </div>
  {/if}
  {#each shelves as row}
    <div class="fnrow">
      <div class="fnheading">
        <h2>{row.name}</h2>{#if row.note}<span>{row.note}</span>{/if}
        <button aria-label={'Previous '+row.name} onclick={e=>move(e.currentTarget,-1)}><ChevronLeft/></button>
        <button aria-label={'Next '+row.name} onclick={e=>move(e.currentTarget,1)}><ChevronRight/></button>
      </div>
      <div class="fnrail" class:land={row.wide} class:gridresults={!!query.trim()}>
        {#each row.items as card}
          {@const src=row.wide?card.backdrop||card.poster:card.poster}
          <button class="fntile" onclick={()=>detail(card)}>
            <span class="fnart">{card.title}
              {#if src}{#key src}<img src={src} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute("hidden","")}/>{/key}{/if}
              {#if card.book?.progress&&!card.book.finished}<span class="fnprogress" style="width:{card.book.progress*100}%"></span>{/if}
            </span>
            <strong>{card.title}</strong>
            <span>{card.book?.author||[card.kind==='tv'?'Series':card.kind==='book'?'Book':'Movie',card.year,card.link?'Jellyfin':''].filter(Boolean).join(' · ')}</span>
          </button>
        {/each}
      </div>
    </div>
  {/each}
  {#if more&&!reading&&!focused&&!query.trim()}<div class="fninfo"><button disabled={paging} onclick={nextPage}>Load more from Jellyfin</button></div>{/if}
  {#if hasTmdb}<div class="fncredit"><img width="86" alt="TMDB" src="https://www.themoviedb.org/assets/2/v4/logos/v2/blue_short-8e7b30f73a4020692ccca9c88bafe5dcb6f8a62a4c6bc55cd9ba82bb2cd95f6c.svg" referrerpolicy="no-referrer"/> This product uses the TMDB API but is not endorsed or certified by TMDB.</div>{/if}
</div>
