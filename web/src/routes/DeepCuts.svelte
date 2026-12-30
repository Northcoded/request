<script module lang="ts">
  import {build,defaults,imports,levels,mergeFilms,type Movie,type Film,type Catalogue} from './deepCuts';
  // Preserve the exact result set when returning from a title.
  let snapshot:Catalogue|undefined, options=defaults(),source:Film|undefined,extra:Film[]=[],special:Film[]=[];
</script>
<script lang="ts">
  import {onMount} from 'svelte';
  import {Shuffle,SlidersHorizontal} from 'lucide-svelte';
  import {hidden} from './hidden.svelte';
  import {appFetch} from './session';
  import Shelf from './Shelf.svelte';
  import {forYou} from './foryou.svelte';
  import {identity} from './daily';
  let {takeSeed,inventory,advice,couch,enrich,open,saved,broken,learned }:{takeSeed:()=>Movie|undefined;inventory:Movie[];advice:Movie[];couch:boolean;enrich:(i:Movie)=>Movie;open:(i:Movie)=>void;saved:Movie[];broken:Set<string>;learned:(ids:string[])=>void}=$props();
  let f=$state({...options}), data=$state.raw<Catalogue>(snapshot??{films:[],played:[],visits:[]});
  let seed=$state.raw(source),related=$state.raw(extra),collection=$state.raw(special);
  let loading=$state(!snapshot),updating=$state(false),syncing=$state(false),busy=$state(false);
  let notice=$state(''),offline=$state(false),historyError=$state(false);
  let term=$state(''),pending=$state<number[]>([]),list=$state(''),lists=$state.raw<{name:string;path:string}[]>([]);
  const languages=new Intl.DisplayNames(['en'],{type:'language'}),countries=new Intl.DisplayNames(['en'],{type:'region'});
  const today=Math.floor(Date.now()/86400000);
  const pool=$derived(mergeFilms([forYou.ratings,[...forYou.cards.values()],inventory,advice,collection,related,data.films,seed?[seed]:[]]).map(i=>{
    const match=enrich(i);
    return {...i,link:broken.has(i.tmdb)?undefined:match.link,watched:i.watched||match.watched};
  }));
  const marks=$derived(forYou.taste);
  const played=$derived(new Set([...data.played,...forYou.ratings.map(i=>i.tmdb),...Array.from(forYou.with("seen")).filter(k=>k.startsWith('movie:tmdb:')).map(k=>k.slice(11)),...pool.filter(i=>i.watched).map(i=>i.tmdb)]));
  const seeds=$derived([...(seed?[seed]:[]),...pool.filter(i=>(forYou.scores.get(identity(i))??0)>=8).slice(0,6),
    ...pool.filter(i=>!forYou.scores.has(identity(i))&&(marks[identity(i)]==='more'||saved.some(m=>m.kind==='movie'&&m.tmdb===i.tmdb))),
    ...pool.filter(i=>played.has(i.tmdb)&&!forYou.scores.has(identity(i))).slice(0,6)].filter(hidden.visible).slice(0,12));
  const choices=$derived(pool.filter(i=>hidden.visible(i)&&marks[identity(i)]!=='more'&&i.tmdb!==seed?.tmdb));
  const result=$derived(build(choices,seeds,played,data.visits,f,today,forYou.ratings.filter(hidden.visible)));
  const availableLanguages=$derived([...new Set(pool.flatMap(i=>i.language&&/^[a-z]{2}$/.test(i.language)?[i.language]:[]))].sort());
  const availableCountries=$derived([...new Set(pool.flatMap(i=>i.countries??[]).filter(c=>/^[A-Z]{2}$/.test(c)))].sort());
  const matches=$derived(term.trim().length>1?pool.filter(i=>hidden.visible(i)&&i.title.toLowerCase().includes(term.trim().toLowerCase())).slice(0,8):[]);
  const endpoint='/api/v1/cinema/';
  async function api<T>(path:string,body?:unknown):Promise<T>{
    const r=await appFetch(endpoint+path,{signal:AbortSignal.timeout(30000),...(body!==undefined?{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)}:{})});
    if(!r.ok)throw Error(String(r.status));
    return r.status===204?undefined as T:r.json();
  }
  async function refresh(){
    try{
      const response=await api<Catalogue>('deep');
      if(!Array.isArray(response?.films)||!Array.isArray(response.visits))throw Error();
      data={...response,played:[...new Set([...response.played,...data.played])],visits:snapshot?.visits??response.visits};
      offline=false;
    }catch{offline=true}finally{loading=false}
  }
  async function more(){
    updating=true;
    try{
      const added=await api<number>('deep',{});
      if(added)await refresh();
      else notice='The catalogue was just checked. Try again in two minutes.';
    }catch{notice='Couldn’t reach TMDB. Showing the local catalogue.'}
    finally{updating=false}
  }
  async function history(){
    syncing=true;
    try{const ids=await api<string[]>('deep/history');data={...data,played:ids};learned(ids);historyError=false}
    catch{historyError=true}finally{syncing=false}
  }
  async function save(){
    busy=true;
    try{
      await api('deep/history',pending);
      const ids=[...data.played,...pending.map(String)];
      data={...data,played:ids};learned(ids);pending=[];notice='Household watch history saved.';
    }catch{notice='Couldn’t save that change. Try again.'}finally{busy=false}
  }
  async function deeper(i:Film){
    seed=i;related=[];term='';notice='';busy=true;
    window.scrollTo({top:0});
    try{const next=await api<{seed:Film;films:Film[]}>('deep/like/'+i.tmdb);
      seed=next.seed;related=next.films;
    }catch{notice='Using local connections. Extra titles are unavailable.'}finally{busy=false}
  }
  async function bring(file?:File){
    pending=[];notice='';
    if(!file)return;
    if(file.size>5000000){notice='Choose an export under 5 MB.';return}
    try{
      const found=imports(await file.text(),pool).filter(n=>!played.has(String(n)));
      if(found.length>10000)notice='Import up to 10,000 films at a time.';
      else if(!found.length)notice='No new matches. CSV names and years must match a single film in the catalogue.';
      else pending=found;
    }catch{notice='Couldn’t read this export.'}
  }
  async function addList(){
    busy=true;
    try{
      const films=await api<Film[]>(list==='festival'?'deep/festival':'curated/'+list);
      collection=films.filter(i=>i.kind==='movie').map(i=>({...i,guest:true,tag:list==='festival'?'Festival selection':'MDBList'}));
      notice=collection.length+' films in this collection. Your filters still apply.';
    }catch{notice='Collection unavailable. Try again later.'}finally{busy=false}
  }
  onMount(()=>{
    const start=takeSeed();
    if(start?.tmdb)void deeper({...start,tmdb:start.tmdb});
    if(!snapshot)void refresh().then(more);
    void history();
    void api<{configured:boolean;lists:typeof lists}>('curated').then(d=>{if(d.configured)lists=d.lists}).catch(()=>{});
    return ()=>{snapshot=data;options={...f};source=seed;extra=related;special=collection};
  });
</script>
<section class="cuts">
  <header>
    <div class="lead">
      <b>Movie discovery</b>
      <h2>Deep Cuts</h2>
      {#if seed}<p>Following connections from {seed.title}</p>{/if}
      {#if seed}<button class="fnoutline" onclick={()=>{seed=undefined;related=[]}} disabled={busy}>Clear connection</button>{/if}
    </div>
    <div class="control">
      <div class="readout"><strong>{levels[f.depth]}</strong><span>{result.total.toLocaleString()} of {pool.length.toLocaleString()} films</span></div>
      <input class="dial" type="range" min="0" max="4" step="1" bind:value={f.depth} aria-label="Discovery dial" aria-valuetext={levels[f.depth]}/>
      <div class="ends"><span>Familiar</span><span>Absolute Wildcard</span></div>
      <button class="fnaction" onclick={()=>{f.roll++;notice=''}}><Shuffle size={18}/>Shuffle picks</button>
      <button disabled={updating} onclick={more}>{updating?'Looking further…':'Grow catalogue'}</button>
    </div>
  </header>
  <div class="tools">
    <div class="chips">
      <label><input type="checkbox" bind:checked={f.unwatched}/>Never watched</label>
      <label><input type="checkbox" bind:checked={f.novel}/>Never recommended</label>
      <label><input type="checkbox" bind:checked={f.ready}/>Ready now</label>
      <label><input type="checkbox" bind:checked={f.short}/>Under 2 hours</label>
    </div>
    <details>
      <summary><SlidersHorizontal size={18}/> Filters, connections &amp; history</summary>
      <div class="filters">
        <label>Minimum rating<select bind:value={f.stars}>{#each [0,5,6,7,7.5,8,8.5] as n}<option value={n}>{n?n+' / 10':'Any rating'}</option>{/each}</select></label>
        <label>Decade<select bind:value={f.decade}>{#each [0,2020,2010,2000,1990,1980,1970,1960,1950,1940,1930,1920,1910] as n}<option value={n}>{n?n+'s':'Any decade'}</option>{/each}</select></label>
        <label>Country<select bind:value={f.country}><option value="">Any country</option>{#each availableCountries as c}<option value={c}>{countries.of(c)}</option>{/each}</select></label>
        <label>Language<select bind:value={f.language}><option value="">Any language</option>{#each availableLanguages as l}<option value={l}>{languages.of(l)}</option>{/each}</select></label>
        <button onclick={()=>f=defaults()}>Reset filters</button>
      </div>
      <div class="filters">
        <label>Go deeper from a film<input type="search" placeholder="Find a title in this catalogue" bind:value={term}/></label>
        <label>Guest collection<select bind:value={list}><option value="">Choose a collection</option><option value="festival">Festival winners · Wikidata</option>{#each lists as l}<option value={l.path}>{l.name}</option>{/each}</select></label>
        <button class="fnoutline" disabled={!list||busy} onclick={addList}>Add to mix</button>
      </div>
      {#each matches as i}<button disabled={busy} onclick={()=>deeper(i)}>{i.title} {i.year??''} ↗</button>{/each}
      <details>
        <summary>Household watch history · {played.size} films</summary>
        <p>Jellyfin plays and your marks are shared across devices. Import a Letterboxd watched CSV or Trakt movie history JSON. Only matched TMDB IDs are saved.</p>
        <input type="file" aria-label="Watch history export" accept=".csv,.json" onchange={e=>bring(e.currentTarget.files?.[0])}/>
        {#if pending.length}<button class="fnoutline" disabled={busy} onclick={()=>save()}>Mark {pending.length} films watched</button>{/if}
      </details>
    </details>
    <div aria-live="polite">
      {#if syncing}Checking Jellyfin history…{:else if historyError}Jellyfin history unavailable. Using saved history.{/if}
      {#if offline} Catalogue offline. Showing loaded films.{/if}
      {notice}
    </div>
  </div>
  {#if !result.rows.length}
    <div class="fninfo" role="status">{loading||updating?'Finding films…':!pool.length?'Connect TMDB or browse some movies to start your catalogue.':'No films match this combination.'}
      {#if pool.length}<button onclick={()=>f=defaults()}>Reset filters</button>{/if}</div>
  {/if}
  {#each result.rows as row (row.name)}
    <Shelf row={{name:row.name,items:row.items.map(i=>({...i,tag:[i.year,i.rating?Number(i.rating).toFixed(1)+' ★':'',i.link?'Ready':'',i.tag].filter(Boolean).join(' · ')}))}} {couch} track {open}/>
  {/each}
</section>
<style>
  .cuts header{padding:clamp(2rem,6vw,6rem) var(--pad) 2rem;display:grid;grid-template-columns:1fr minmax(320px,38%);align-items:center;gap:2rem;background:linear-gradient(125deg,color-mix(in oklab,var(--hot) 14%,transparent),transparent 72%)}
  .lead b,.ends{font-size:.78rem;text-transform:uppercase;font-weight:800;letter-spacing:.12em;color:var(--hot)}
  .lead h2{font-size:clamp(3.2rem,8vw,9rem);letter-spacing:-.07em;line-height:1;margin:.35rem 0;text-transform:uppercase}
  p{font-size:1.07rem;margin:.65rem 0}
  .control{border-block:2px solid var(--hot);padding:1rem 0}
  .readout,.ends{display:flex;align-items:center;justify-content:space-between;gap:.5rem}
  .readout strong{font-size:1.35rem}.readout span{opacity:.8}
  .dial{width:100%;accent-color:var(--hot);height:42px;margin:0;cursor:pointer}
  .ends{margin-bottom:1rem}
  .tools{margin:0 var(--pad) 2rem}
  .chips,.filters{display:flex;flex-wrap:wrap;gap:.55rem;align-items:end;margin-bottom:.75rem}
  .chips label{border:1px solid #fff5;padding:.65rem;cursor:pointer;display:flex;gap:.45rem;align-items:center;min-height:44px}
  .chips label:has(:checked){border-color:var(--hot);color:var(--hot)}
  input[type=checkbox]{accent-color:var(--hot);width:18px;height:18px}
  summary{cursor:pointer;min-height:46px;display:flex;align-items:center;gap:.5rem;font-weight:700}
  summary:after{content:'+'}details[open]>summary:after{content:'−'}
  .filters label{display:grid;gap:.3rem;flex:1;min-width:min(100%,170px)}
  select,input[type=search]{background:var(--bg);padding:.65rem;border:1px solid #fff5;color:inherit;font-size:16px;height:46px;min-width:0;width:100%}
  input[type=file]{max-width:100%}
  @media(max-width:800px){.cuts header{grid-template-columns:1fr;gap:.6rem;padding-top:2rem}.chips{display:grid;grid-template-columns:1fr 1fr;font-size:.85rem}.control{padding:.6rem 0}.readout strong{font-size:1.1rem}.ends{font-size:.65rem}.control button{font-size:.87rem;padding:.7rem}.lead h2{font-size:clamp(2.8rem,12vw,5rem)}}
</style>
