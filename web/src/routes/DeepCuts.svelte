<script module lang="ts">
  import {build,precompute,programme,defaults,imports,levels,mergeFilms,type Movie,type Film,type Catalogue} from './deepCuts';
  // Preserve the exact result set when returning from a title.
  type Director={id:number;name:string};
  let lastDirector:Director|undefined,works:Film[]=[];
  let snapshot:Catalogue|undefined, options=defaults(),source:Film|undefined,extra:Film[]=[],special:Film[]=[];
</script>
<script lang="ts">
  import {onMount} from 'svelte';
  import {Shuffle,SlidersHorizontal} from 'lucide-svelte';
  import {hidden} from './hidden.svelte';
  import {appFetch} from './session';
  import Shelf from './Shelf.svelte';
  import {forYou} from './foryou.svelte';
  import {model,neighbours} from './taste';
  import {identity} from './daily';
  let {takeSeed,inventory,advice,couch,enrich,open,saved,broken,learned }:{takeSeed:()=>Movie|undefined;inventory:Movie[];advice:Movie[];couch:boolean;enrich:(i:Movie)=>Movie;open:(i:Movie)=>void;saved:Movie[];broken:Set<string>;learned:(ids:string[])=>void}=$props();
  let f=$state({...options}), data=$state.raw<Catalogue>(snapshot??{films:[],played:[],visits:[]});
  let seed=$state.raw(source),related=$state.raw(extra),collection=$state.raw(special);
  let director=$state.raw(lastDirector),directed=$state.raw(works), directorId=$state(0);
  let search=$state(''),hits=$state.raw<Film[]>([]),searchStatus=$state('');
  let mode=$state<'pair'|'roulette'>(),turn=$state(0);
  let loading=$state(!snapshot),updating=$state(false),syncing=$state(false),busy=$state(false);
  let notice=$state(''),offline=$state(false),historyError=$state(false);
  let term=$state(''),pending=$state<number[]>([]),list=$state(''),lists=$state.raw<{name:string;path:string}[]>([]);
  const languages=new Intl.DisplayNames(['en'],{type:'language'}),countries=new Intl.DisplayNames(['en'],{type:'region'});
  const today=Math.floor(Date.now()/86400000);
  const pool=$derived(mergeFilms([forYou.films,[...forYou.cards.values()],inventory,advice,collection,related,directed,data.films,seed?[seed]:[]]).map(i=>{
    const match=enrich(i);
    return {...i,link:broken.has(i.tmdb)?undefined:match.link,watched:forYou.viewer===1&&(i.watched||match.watched)};
  }));
  const marks=$derived(forYou.taste);
  const played=$derived(new Set([...(forYou.viewer===1?data.played:[]),...forYou.profile.diary.map(d=>d.card.tmdb!),...forYou.films.map(i=>i.tmdb),...Array.from(forYou.with("seen")).filter(k=>k.startsWith('movie:tmdb:')).map(k=>k.slice(11)),...pool.filter(i=>i.watched).map(i=>i.tmdb)]));
  const seeds=$derived([...(seed?[seed]:[]),...pool.filter(i=>(forYou.scores.get(identity(i))??0)>=8).slice(0,6),
    ...pool.filter(i=>!forYou.scores.has(identity(i))&&(marks[identity(i)]==='more'||saved.some(m=>m.kind==='movie'&&m.tmdb===i.tmdb))),
    ...pool.filter(i=>played.has(i.tmdb)&&!forYou.scores.has(identity(i))).slice(0,6)].filter(hidden.visible).slice(0,12));
  const credits=$derived.by(()=>{
    const names=new Map<number,string>();
    for(const film of [...seeds,...pool])for(const [id,name,job] of film.people??[])
      if(id&&name&&job?.split(', ').includes('Director'))names.set(id,name);
    return names;
  });
  const favourites=$derived.by(()=>{
    const counts=new Map<number,number>();
    for(const item of seeds)for(const [id,,job] of item.people??[]){
      if(job?.split(', ').includes('Director'))counts.set(id,(counts.get(id)??0)+1);
    }
    return [...counts].sort((a,b)=>b[1]-a[1]).slice(0,4).map(([id])=>id);
  });
  const directors=$derived([...credits].sort((a,b)=>a[1].localeCompare(b[1])));
  const workIds=$derived(new Set(directed.map(i=>i.tmdb)));
  const choices=$derived(pool.filter(i=>hidden.visible(i)&&!forYou.rejected.has(identity(i))&&marks[identity(i)]!=='more'&&i.tmdb!==seed?.tmdb&&(!director||workIds.has(i.tmdb))));
  const scores=$derived.by(()=>{
    const table=precompute(pool,seeds,forYou.films.filter(hidden.visible));
    const feedback=Object.values(forYou.profile.reasons);
    const taste=model(pool,forYou.films,feedback);
    const byId=new Map(pool.map(i=>[i.tmdb,i]));
    const similar=neighbours(seeds.map(i=>byId.get(i.tmdb)??i));
    for(const i of pool){
      const score=table.get(i.tmdb);if(!score)continue;
      score.points+=(taste.predict(i)?.stars??taste.mean)-taste.mean-taste.penalty(i);
      const match=similar(i);
      if(match){
        score.points+=match.weight*2;
        const across=i.genreIds?.length&&match.source.genreIds?.length&&match.source.genreIds.every(g=>!i.genreIds?.includes(g));
        if(!score.reason||across){
          score.reason='Similar plot · '+match.source.title;score.role=across?'Cross-genre plot':'Plot';
        }
      }
    }
    return table;
  });
  const result=$derived(build(choices,seeds,played,data.visits,f,today,scores,!!director));
  const picks=$derived(mode?programme(result.ranked,mode,turn):undefined);
  function deal(next:'pair'|'roulette'){
    turn=mode===next?turn+1:0;
    mode=next;
  }
  async function filmography(id:number){
    const name=credits.get(id);
    if(!name||busy)return;
    busy=true;notice='';mode=undefined;
    try{
      const films=await api<Film[]>('deep/director/'+id);
      if(!Array.isArray(films))throw Error();
      directed=films;director={id,name};directorId=id;
    }catch{
      directed=pool.filter(i=>i.people?.some(([n,,job])=>n===id&&job?.split(', ').includes('Director')));
      director={id,name};notice='Showing local directing credits only.';
    }finally{busy=false}
  }
  $effect(()=>{
    const q=search.trim();
    hits=[];searchStatus='';
    if(q.length<2)return;
    const controller=new AbortController();
    searchStatus='Searching…';
    const timer=setTimeout(async()=>{
      try{
        const response=await appFetch('/api/v1/cinema/search?q='+encodeURIComponent(q),{signal:controller.signal});
        if(!response.ok)throw Error();
        const films=await response.json() as Film[];
        if(controller.signal.aborted)return;
        hits=films.filter(i=>i.kind==='movie'&&hidden.visible(i));
        searchStatus=hits.length?'':'No local movies found.';
      }catch{if(!controller.signal.aborted)searchStatus='Local search unavailable.'}
    },180);
    return ()=>{clearTimeout(timer);controller.abort()};
  });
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
      const ids=[...(forYou.viewer===1?data.played:[]),...forYou.profile.diary.map(d=>d.card.tmdb!),...pending.map(String)];
      data={...data,played:ids};learned(ids);pending=[];notice='Household watch history saved.';
    }catch{notice='Couldn’t save that change. Try again.'}finally{busy=false}
  }
  async function deeper(i:Film){
    director=undefined;directed=[];mode=undefined;seed=i;related=[];term='';notice='';busy=true;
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
    if(forYou.viewer===1)void history();
    void api<{configured:boolean;lists:typeof lists}>('curated').then(d=>{if(d.configured)lists=d.lists}).catch(()=>{});
    return ()=>{lastDirector=director;works=directed;snapshot=data;options={...f};source=seed;extra=related;special=collection};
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
    <div class="filters">
      <label>Search catalogue<input type="search" maxlength="120" placeholder="Title, person or studio" bind:value={search}/></label>
      <label>Director filmographies<select bind:value={directorId}>
        <option value={0}>Choose a director</option>
        {#each directors as [id,name]}<option value={id}>{name}</option>{/each}
      </select></label>
      <button class="fnoutline" disabled={busy||!directorId} onclick={()=>filmography(directorId)}>Show films</button>
    </div>
    {#if searchStatus}<div role="status">{searchStatus}</div>{/if}
    {#if hits.length}<div class="matches">
      {#each hits as film}<button onclick={()=>open(enrich(film))}>{film.title} {film.year??''}</button>{/each}
    </div>{/if}
    {#if favourites.length&&!director}
      <div class="filters">
        {#each favourites as id}<button class="fnoutline" disabled={busy} onclick={()=>filmography(id)}>More by {credits.get(id)}</button>{/each}
      </div>
    {/if}
    {#if director}
      <div class="filters"><strong>Directed by {director.name} · {result.total} matching films</strong>
        <button class="fnoutline" onclick={()=>{director=undefined;directed=[];directorId=0;notice=''}}>All directors</button>
      </div>
    {/if}
    <div class="chips">
      <label><input type="checkbox" bind:checked={f.unwatched}/>Never watched</label>
      <label><input type="checkbox" bind:checked={f.novel}/>Never recommended</label>
      <label><input type="checkbox" bind:checked={f.ready}/>Ready now</label>
      <label><input type="checkbox" bind:checked={f.short}/>Under 2 hours</label>
    </div>
    <div class="filters">
      <button class="fnoutline" onclick={()=>deal('pair')}>{mode==='pair'?'Another double feature':'Double feature'}</button>
      <button class="fnoutline" onclick={()=>deal('roulette')}>{mode==='roulette'?'Spin again':'Movie roulette'}</button>
      {#if mode}<button class="fnoutline" onclick={()=>mode=undefined}>Close picks</button>{/if}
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
      {#if forYou.viewer===1}<details>
        <summary>Household watch history · {played.size} films</summary>
        <p>Jellyfin plays and your marks are shared across devices. Import a Letterboxd watched CSV or Trakt movie history JSON. Only matched TMDB IDs are saved.</p>
        <input type="file" aria-label="Watch history export" accept=".csv,.json" onchange={e=>bring(e.currentTarget.files?.[0])}/>
        {#if pending.length}<button class="fnoutline" disabled={busy} onclick={()=>save()}>Mark {pending.length} films watched</button>{/if}
      </details>{/if}
    </details>
    <div aria-live="polite">
      {#if syncing}Checking Jellyfin history…{:else if historyError}Jellyfin history unavailable. Using saved history.{/if}
      {#if offline} Catalogue offline. Showing loaded films.{/if}
      {notice}
    </div>
  </div>
  {#if picks&&mode}
    {#if picks.items.length===(mode==='pair'?2:3)}
      <p class="pairnote" role="status">{picks.note}</p>
      <Shelf row={{name:mode==='pair'?'Double feature':'Movie roulette',items:picks.items.map(i=>({...i,tag:i.why}))}} {couch} track {open}/>
    {:else}<p class="pairnote" role="status">{mode==='pair'?'No connected pair here.':'Fewer than three films match.'} Try widening your filters.</p>{/if}
  {/if}
  {#if !result.rows.length}
    <div class="fninfo" role="status">{loading||updating?'Finding films…':!pool.length?'Connect TMDB or browse some movies to start your catalogue.':'No films match this combination.'}
      {#if pool.length}<button onclick={()=>f=defaults()}>Reset filters</button>{/if}</div>
  {/if}
  {#each result.rows as row (row.name)}
    {@const visible=row.items.filter(i=>!picks||picks.items.length!==(mode==='pair'?2:3)||!picks.items.some(p=>p.tmdb===i.tmdb))}
    {#if visible.length}
    <Shelf row={{name:row.name,items:visible.map(i=>({...i,tag:[i.year,i.rating?Number(i.rating).toFixed(1)+' ★':'',i.link?'Ready':'',i.tag].filter(Boolean).join(' · ')}))}} {couch} track {open}/>
    {/if}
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
  .pairnote{margin:1rem var(--pad);color:var(--hot);font-weight:700}
  .filters button{max-width:100%;white-space:normal;overflow-wrap:anywhere}
  .matches{display:grid;max-height:18rem;overflow:auto;margin-bottom:1rem}
  .matches button{text-align:left;background:transparent;color:inherit;border:0;border-bottom:1px solid #fff3;min-height:44px;cursor:pointer}
  .matches button:hover{color:var(--hot)}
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
