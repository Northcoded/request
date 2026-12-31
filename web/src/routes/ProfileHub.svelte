<script lang="ts">
  import {onMount} from 'svelte';
  import {forYou,keyOf,readViewer,type Profile,type Rated} from './foryou.svelte';
  import {hidden} from './hidden.svelte';
  import {mergeFilms,type Film,type Movie,type Catalogue} from './deepCuts';
  import {model,together,reasons,localDate,neighbours,context,discovery,rangeNames,varied} from './taste';
  import {appFetch} from './session';
  import {cachedArt} from './shelfWindow';
  import Chips from './Chips.svelte';
  import MovieStars from './MovieStars.svelte';
  import Shelf from './Shelf.svelte';
  let {inventory,open,ready}:{inventory:Movie[];open:(m:Movie)=>void;ready:Set<string>}=$props();
  let page=$state('rate'),skipped=$state.raw(new Set<string>()),partner=$state(0),other=$state.raw<Profile>(),error=$state(''),loading=$state(true);
  let data=$state.raw<Catalogue>({films:[],played:[],visits:[]}),onlyReady=$state(false),month=$state(localDate().slice(0,7));
  onMount(()=>{
    const ctrl=new AbortController();
    void appFetch('/api/v1/cinema/deep',{signal:ctrl.signal}).then(async r=>{
      if(!r.ok)throw Error();
      const v=await r.json();if(!Array.isArray(v.films))throw Error();data=v;
    }).catch(()=>error='Using loaded titles. The full catalogue is unavailable.').finally(()=>loading=false);
    return ()=>ctrl.abort();
  });
  const films=$derived(mergeFilms([forYou.films,[...forYou.cards.values()],inventory,data.films]).filter(hidden.visible));
  const index=$derived(new Map(films.map(i=>[i.tmdb,i])));
  const viewed=$derived(new Set([...forYou.logged,...forYou.with('seen'),...(forYou.viewer===1?[...data.played.map(n=>'movie:tmdb:'+n),...films.filter(i=>i.watched).map(keyOf)]:[])]));
  const mine=$derived(model(films,forYou.films,Object.values(forYou.profile.reasons)));
  const similar=$derived(neighbours(forYou.films.filter(r=>r.halves>=8).map(r=>index.get(r.tmdb)??r)));
  let when=$state('Auto');
  const today=localDate();
  const candidates=$derived(films.filter(i=>!forYou.scores.has(keyOf(i))&&!forYou.rejected.has(keyOf(i))&&(!i.year||i.year<=Number(today.slice(0,4)))&&(!i.released||i.released<=today)));
  const deck=$derived.by(()=>{
    if(page!=='rate')return [];
    const priority=(i:Film)=>(viewed.has(keyOf(i))?4:i.link||ready.has(i.tmdb)?2:0)+Math.min(1,(i.votes||0)/10000);
    return candidates.slice().sort((a,b)=>priority(b)-priority(a));
  });
  const current=$derived(deck.find(i=>!skipped.has(i.tmdb)));
  let start:number|undefined,swiped=false;
  function slide(e:PointerEvent,id:string){
    swiped=start!==undefined&&Math.abs(start-e.clientX)>72;
    start=undefined;
    if(swiped)skip(id);
  }
  function skip(id:string){skipped=new Set([...skipped,id])}
  const predicted=$derived.by(()=>{
    if(page!=='picks'&&page!=='night')return [];
    const night=page==='night';
    if(night&&(!partner||!other))return [];
    const marks=(partner===1?forYou.household:(other?.ratings??[])).filter((i):i is Rated & {tmdb:string}=>i.kind==='movie'&&!!i.tmdb);
    const second=night?model(films,marks,Object.values(other?.reasons??{})):undefined;
    const slot=when==='Auto'?context():when;
    const exclude=new Set([...marks.map(keyOf),...(other?.diary??[]).map(d=>keyOf(d.card)),...Object.keys(other?.reasons??{}),...Object.keys(other?.taste??{}).filter(k=>other?.taste[k]==='seen')]);
    if(partner===1){
      for(const n of data.played)exclude.add('movie:tmdb:'+n);
      for(const [k,v] of Object.entries(forYou.shared))if(v==='seen')exclude.add(k);
    }
    const picks=[];
    for(const i of candidates){
      const k=keyOf(i);
      if(!i.poster||viewed.has(k)||night&&exclude.has(k)||onlyReady&&!ready.has(i.tmdb))continue;
      const a=mine.predict(i), b=second?.predict(i);
      if(!night&&!a&&(forYou.depth!==4||forYou.films.length<3||!i.votes||!i.rating||i.rating<7))continue;
      const base=Math.min(5,(i.rating||6.5)/2);
      const match=night?undefined:similar(i);
      const score=(night?together(a?.stars??base,b?.stars??base):discovery(i,forYou.depth,a?a.stars-mine.mean:.5,slot)+(match?.weight??0)*.55)
        -mine.penalty(i)-(second?.penalty(i)??0);
      const tag=night?[a,b].map(n=>n?n.stars.toFixed(1)+' ★':'No estimate').join(' / '):a?a.stars.toFixed(1)+' ★ · '+a.confidence+' · '+(match?'Plot like '+match.source.title:a.why):'Outside your usual taste';
      picks.push({...i,tag,score,why:night?'Movie night · '+tag:a?'Estimated from your ratings · '+tag:tag});
    }
    return varied(picks.sort((a,b)=>b.score-a.score),36);
  });
  let issue=$state(''),waiting=$state(false);
  async function choose(id:number){
    partner=id;other=undefined;issue='';waiting=!!id;
    if(!id)return;
    try{const p=await readViewer(id);if(id===partner)other=p}
    catch{if(id===partner)issue='Couldn’t load that profile.'}finally{if(id===partner)waiting=false}
  }
  const historyIds=$derived(new Set(data.played));
  const recent=$derived(forYou.viewer===1?films.filter(i=>i.watched||historyIds.has(i.tmdb)):[]);
  const entries=$derived(forYou.profile.diary.filter(d=>d.day.startsWith(month)));
  const rewatches=$derived.by(()=>{
    const seen=new Set<string>(),again=new Set<number>();
    for(const d of [...forYou.profile.diary].reverse()){
      if(seen.has(keyOf(d.card)))again.add(d.id);
      seen.add(keyOf(d.card));
    }
    return again;
  });
</script>
<section class="hub">
  <div class="inside">
    <h2>{forYou.name}</h2>
    <Chips label="Profile views" bind:value={page} options={[{value:'rate',name:'Rate your library'},{value:'taste',name:'Taste'},{value:'picks',name:'Predictions'},{value:'night',name:'Movie night'},{value:'diary',name:'Diary'},{value:'feedback',name:'Feedback'}]}/>
    {#if error}<p role="status">{error}</p>{/if}
    {#if page==='rate'}
      {#if current}
        {@const film=current}
        <div class="deck" role="group" aria-label="Rate or swipe to skip" style:touch-action="pan-y" onpointerdown={e=>{start=e.clientX;swiped=false}} onpointerup={e=>slide(e,film.tmdb)}
          onpointercancel={()=>start=undefined} onclickcapture={e=>{if(swiped&&e.detail){e.preventDefault();e.stopPropagation()}swiped=false}}>
          <button class="poster" aria-label={'Open '+film.title} onclick={()=>open(film)}>{#if film.poster}<img draggable="false" alt="" src={cachedArt(film.poster)}/>{:else}{film.title}{/if}</button>
          <div>
            <small>{forYou.films.length} movies rated · {viewed.has(keyOf(film))?'Seen':'From your catalogue'}</small>
            <h3>{film.title}</h3><p>{film.year??''}</p>
            {#key film.tmdb}<MovieStars item={film}/>{/key}
            <button class="fnoutline" onclick={()=>skip(film.tmdb)}>Skip</button>
            <p>Tap a half star to rate. Swipe to skip.</p>
          </div>
        </div>
      {:else}<p>{loading?'Loading movies…':'No more movies in this deck.'}</p>{/if}
      {#if skipped.size}<button class="fnoutline" onclick={()=>skipped=new Set()}>Revisit skipped ({skipped.size})</button>{/if}
    {:else if page==='taste'}
      <p>{forYou.films.length} movies rated. Favourites use ratings above three stars and give more weight to repeated favourites.</p>
      {#each [...mine.groups] as [group,list]}
        <h3>{group}</h3>
        {#each list.slice(0,5) as v}<div class="record"><b>{v.label}</b><span>{(v.sum/v.count).toFixed(1)} ★ · {v.count} rated</span></div>{/each}
      {/each}
      <p>People and countries appear as credits become available.</p>
    {:else if page==='diary'}
      <label>Month <input type="month" bind:value={month}/></label>
      {@const repeated=entries.filter(d=>rewatches.has(d.id)).length}
      <h3>{entries.length} {entries.length===1?'screening':'screenings'} · {repeated} {repeated===1?'rewatch':'rewatches'}</h3>
      {#each entries as d (d.id)}
        <div class="record"><button onclick={()=>open(index.get(d.card.tmdb!)??d.card)}>{d.day} · {d.card.title} {rewatches.has(d.id)?'· Rewatch':''}</button>
          <button disabled={forYou.saving} onclick={()=>forYou.change(d.card,'remove',String(d.id))}>Remove entry</button></div>
      {:else}<p>Use “Log viewing” on a movie page to add a screening.</p>{/each}
      {#if recent.length}<details><summary>Household watch history · {recent.length} matched films</summary>
        <p>These movies are marked watched. Only dated entries count towards monthly totals.</p>
        {#each recent as film}<div class="record"><button onclick={()=>open(film)}>{film.title} {film.year??''}</button></div>{/each}
      </details>{/if}
    {:else if page==='feedback'}
      {#each Object.values(forYou.profile.reasons) as r}
        <div class="record"><span>{r.card.title} · {reasons[r.reason]}</span><button onclick={()=>forYou.change(r.card,'reason','')}>Undo</button></div>
      {:else}<p>Choose a reason on a movie page to adjust future picks.</p>{/each}
    {:else}
      {#if page==='night'}
        <label>Watch with <select value={partner} onchange={e=>choose(Number(e.currentTarget.value))}>
          <option value={0}>Select another profile</option>
          {#each forYou.profile.viewers as [id,n]}{#if id!==forYou.viewer}<option value={id}>{n}</option>{/if}{/each}
        </select></label>
        <p>Your estimate comes first. We favour films you both might like. Missing estimates use the public score for sorting.</p>
        {#if waiting||issue}<p>{issue||'Finding films…'}</p>{/if}
      {:else}
        <p>Rate three movies to start. Confidence grows with consistent ratings for similar films. Recent ratings carry more weight.</p>
        {#if mine.trials}<p>Historical replay · {mine.mae.toFixed(2)} ★ average error across {mine.trials} earlier estimates.</p>{/if}
        <label>Discovery · {rangeNames[forYou.depth]}
          <input type="range" min="0" max="4" step="1" aria-label="Discovery level" aria-valuetext={rangeNames[forYou.depth]} bind:value={()=>forYou.depth,v=>forYou.setDepth(v)}/>
        </label>
        <label>Viewing time <select bind:value={when}>
          <option value="Auto">Auto · {context()}</option>
          {#each ['Any time','Friday night','Sunday afternoon','Late night'] as slot}<option>{slot}</option>{/each}
        </select></label>
        <p>Discovery also changes your Home picks on this device. Viewing time adjusts this list only.</p>
        {#if data.semantic==='enabled'||data.semantic==='offline'}
          <p>Ollama · {films.filter(i=>i.plotCode).length} movies indexed{data.semantic==='offline'?' · Offline, using saved matches':''}</p>
        {:else}<p>Using catalogue details. Optional Ollama plot matching is off.</p>{/if}
      {/if}
      <label><input type="checkbox" bind:checked={onlyReady}/> Ready now</label>
      {#if !predicted.length&&!waiting&&(page==='picks'||partner)}<p>No matching picks yet.</p>{/if}
    {/if}
  </div>
  {#if predicted.length}<Shelf row={{name:page==='night'?'Movie night':'Predicted favourites',items:predicted,look:'grid'}} {open}/>{/if}
</section>
<style>
  input[type=range]{width:min(100%,22rem);accent-color:var(--hot);height:44px;vertical-align:middle}
  .inside{margin:1rem var(--pad) 3rem;max-width:960px}
  h2,h3{font:800 clamp(1.7rem,4vw,3.7rem)/1.08 var(--face);letter-spacing:-.04em;margin:1rem 0;overflow-wrap:anywhere}
  h3{font-size:clamp(1.35rem,3vw,2.2rem)}
  p{margin:.85rem 0;line-height:1.5}
  small{font-weight:700;color:var(--hot)}
  .deck,.record{display:flex;gap:1.4rem;align-items:center;margin-top:1rem;flex-wrap:wrap}
  .poster{width:min(30%,245px);aspect-ratio:2/3;background:#fff1;padding:0;border:none;cursor:pointer}
  .poster img{width:100%;height:100%;object-fit:cover}
  .deck>div{flex:1;min-width:min(235px,100%)}
  .record{justify-content:space-between;border-bottom:1px solid #fff3;padding:.6rem 0;margin:0}
  .record button,input,select{min-height:44px;max-width:100%;background:var(--bg);color:inherit;font:inherit;padding:.3rem .6rem;border:1px solid #fff5;cursor:pointer}
  .record button{color:var(--hot);border:0;text-align:left}
  @media(max-width:560px){.poster{width:130px}.deck{display:block}.deck>div{margin-top:.75rem}}
</style>
