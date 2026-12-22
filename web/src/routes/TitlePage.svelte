<script lang="ts">
  import { sharpen } from './motion';
  // One title as an evening: the screening, the players, the contact sheet, the ticket, the rest of the run.
  import { ChevronLeft, ChevronRight, Play, X } from 'lucide-svelte';
  import TitleCast from './TitleCast.svelte';
  import { loadCollection, loadEpisodes, runtime, type Card, type Episode, type Info, type Reel, type Scores } from './titles';
  type Subject={title:string;kind:string;tmdb?:string;year?:number;backdrop?:string};
  let {item,info,scores,loading,season,open}:
    {item:Subject;info?:Info;scores?:Scores;loading:boolean;season:number;open:(c:Card)=>void}=$props();
  const stills=$derived(info?.stills??[]), reels=$derived(info?.reels??[]), facts=$derived(info?.facts);

  // The screening. Nothing is fetched from YouTube until someone presses play.
  let picked=$state(0), playing=$state(false), stage=$state<HTMLElement>();
  const reel=$derived<Reel|undefined>(reels[picked]);
  const poster=(n:number)=>stills.length?stills[n%stills.length].large:item.backdrop;
  const kinds:Record<string,string>={Trailer:'Trailer',Teaser:'Teaser','Behind the Scenes':'Behind the scenes',Featurette:'Featurette',Clip:'Clip'};
  function roll(n:number){picked=n;playing=true;stage?.scrollIntoView({block:'center',behavior:matchMedia('(prefers-reduced-motion:reduce)').matches?'auto':'smooth'})}
  $effect(()=>{void info;picked=0;playing=false;frame=-1});
  $effect(()=>{
    if(!playing)return;
    const quit=(e:KeyboardEvent)=>{if(e.key==='Escape')playing=false};
    window.addEventListener('keydown',quit);
    return ()=>window.removeEventListener('keydown',quit);
  });

  // The contact sheet.
  let frame=$state(-1), box=$state<HTMLDialogElement>();
  function look(n:number){frame=(n+stills.length)%stills.length;if(!box?.open)box?.showModal()}
  function keys(e:KeyboardEvent){if(e.key==='ArrowRight')look(frame+1);else if(e.key==='ArrowLeft')look(frame-1)}

  // The rest of the run.
  let series=$state.raw<{name:string|null;titles:Card[]}>(), episodes=$state.raw<Episode[]>();
  $effect(()=>{
    const id=info?.collection?.id;series=undefined;
    if(!id)return;
    let current=true;
    void loadCollection(id).then(c=>{if(current)series=c}).catch(()=>{});
    return ()=>{current=false};
  });
  $effect(()=>{
    const id=item.kind==='tv'&&info?.season_list?.length?item.tmdb:undefined, n=season;episodes=undefined;
    if(!id)return;
    let current=true;
    void loadEpisodes(id,n).then(e=>{if(current)episodes=e}).catch(()=>{if(current)episodes=[]});
    return ()=>{current=false};
  });

  const day=(d:string|null|undefined)=>d?new Date(d+'T12:00:00').toLocaleDateString('en-CA',{year:'numeric',month:'long',day:'numeric'}):'';
  const money=(n:number|null|undefined)=>n?new Intl.NumberFormat('en-US',{style:'currency',currency:'USD',notation:'compact',maximumFractionDigits:1}).format(n):'';
  const stub=$derived([
    ['Opened',day(facts?.released)],['Ended',day(facts?.ended)],
    [item.kind==='tv'?'Network':'Studio',(item.kind==='tv'&&facts?.network)||facts?.studio||''],
    ['Runs',item.kind==='tv'?(facts?.episodes?facts.episodes+' episodes':''):info?.minutes?runtime(info.minutes):''],
    ['Made for',money(facts?.budget)],['Took in',money(facts?.takings)||(item.kind==='movie'&&scores?.box_office?scores.box_office+' (US)':'')],
    ['Language',facts?.language??''],['From',facts?.country??''],
  ].filter(r=>r[1]));
  // One line per job, however many people shared it.
  const credits=$derived.by(()=>{
    const jobs=new Map<string,string[]>();
    for(const c of info?.crew??[])jobs.set(c.jobs,[...(jobs.get(c.jobs)??[]),c.name]);
    return [...jobs];
  });
  // The same title always prints the same bars and number.
  const serial=$derived(String(item.tmdb??0).padStart(7,'0'));
  const bars=$derived([...serial.repeat(4)].map((c,n)=>(Number(c)+n*3)%4+1));
</script>

{#if reel}
  <section class="block screening" class:playing aria-label="Trailers and clips">
    {#if playing}<button class="dark" aria-label="Bring the lights up" onclick={()=>playing=false}></button>{/if}
    <div class="theatre">
      <div class="screen" bind:this={stage}>
        {#if poster(picked)}<img class="glow" src={poster(picked)} alt="" aria-hidden="true" referrerpolicy="no-referrer"/>{/if}
        <div class="sheet">
          {#if playing}
            {#key reel.key}<iframe title={reel.name??kinds[reel.kind]+' for '+item.title} src={'https://www.youtube-nocookie.com/embed/'+reel.key+'?autoplay=1&rel=0'}
              allow="autoplay; encrypted-media; fullscreen; picture-in-picture" referrerpolicy="strict-origin-when-cross-origin" allowfullscreen></iframe>{/key}
          {:else}
            <button class="curtain" onclick={()=>roll(picked)} aria-label={'Play '+(reel.name??kinds[reel.kind])}>
              {#if poster(picked)}<img use:sharpen={poster(picked)} src={poster(picked)} alt="" referrerpolicy="no-referrer"/>{/if}
              <span class="go"><Play size={30} fill="currentColor"/></span>
              <span class="bill"><b>{kinds[reel.kind]}</b>{reel.name??item.title}</span>
            </button>
          {/if}
        </div>
        {#if playing}<div class="under"><a href={'https://www.youtube.com/watch?v='+reel.key} target="_blank" rel="noreferrer">Open on YouTube</a><button onclick={()=>playing=false}>Lights up</button></div>{/if}
      </div>
      {#if reels.length>1}
        <ol class="programme" aria-label="Also showing">
          {#each reels as r,n (r.key)}
            <li><button aria-current={picked===n?'true':undefined} onclick={()=>roll(n)}><i>{n+1}</i><span><b>{kinds[r.kind]}</b>{r.name}</span></button></li>
          {/each}
        </ol>
      {/if}
    </div>
  </section>
{/if}

<TitleCast {info} {loading} {open}/>

{#if stills.length>2}
  <section class="block" aria-label="Stills">
    <div class="strip">
      <div class="film">
        {#each stills as s,n (s.small)}
          <button onclick={()=>look(n)} aria-label={'Still '+(n+1)+' of '+stills.length}>
            <img src={s.small} alt="" loading="lazy" referrerpolicy="no-referrer"/>
            <em aria-hidden="true">{n+1}{n%2?'A':''}</em>
          </button>
        {/each}
      </div>
    </div>
  </section>
  <dialog class="viewer" bind:this={box} aria-label={'Stills from '+item.title} onkeydown={keys} onclose={()=>frame=-1} onclick={e=>{if(e.target===box)box?.close()}}>
    {#if frame>=0&&stills[frame]}
      {#key frame}<img src={stills[frame].large} alt={'Still '+(frame+1)+' from '+item.title} referrerpolicy="no-referrer"/>{/key}
      <div class="turn"><button aria-label="Previous still" onclick={()=>look(frame-1)}><ChevronLeft/></button>
        <span>{frame+1} / {stills.length}</span>
        <button aria-label="Next still" onclick={()=>look(frame+1)}><ChevronRight/></button>
        <button aria-label="Close" onclick={()=>box?.close()}><X/></button></div>
    {/if}
  </dialog>
{/if}

{#if stub.length>1}
  <section class="block foyer" aria-label="Details">
    <div class="ticket">
      <div class="body">
        <p class="admit">Admit the whole house</p>
        <h2>{item.title}</h2>
        <dl>{#each stub as [name,value] (name)}<div><dt>{name}</dt><dd>{value}</dd></div>{/each}</dl>
        {#if scores?.awards}<p class="laurel">{scores.awards}</p>{/if}
      </div>
      <div class="tear" aria-hidden="true"><span class="bars">{#each bars as w,n (n)}<i style="width:{w}px"></i>{/each}</span><span>No. {serial}</span></div>
    </div>
    {#if info?.crew?.length}
      <div class="crew">
        <h2>Behind the camera</h2>
        <ul>{#each credits as [job,names] (job)}<li><span>{job}</span><strong>{names.join(', ')}</strong></li>{/each}</ul>
      </div>
    {/if}
  </section>
{/if}

{#if info?.collection&&(!series||series.titles.length>1)}
  <section class="block" aria-label="In this series" aria-busy={!series}>
    <h2>{series?.name??info.collection.name}</h2>
    <div class="fnrail run">
      {#each series?.titles??[] as t,n (t.id)}
        <button class="fntile" aria-current={t.tmdb===item.tmdb?'true':undefined} onclick={()=>{if(t.tmdb!==item.tmdb)open(t)}}>
          <b aria-hidden="true">{n+1}</b>
          <span class="fnart">{t.title}{#if t.poster}<img src={t.poster} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/if}</span>
          <strong>{t.title}</strong><span>{t.tmdb===item.tmdb?'You’re here':t.year??'Coming'}</span>
        </button>
      {:else}{#each [1,2,3] as n (n)}<div class="fntile" aria-hidden="true"><b>{n}</b><span class="fnart blank"></span><strong> </strong><span> </span></div>{/each}{/each}
    </div>
  </section>
{/if}

{#if item.kind==='tv'&&info?.season_list?.length&&episodes?.length!==0}
  <section class="block" aria-label="Episodes" aria-busy={!episodes}>
    <h2>Season {season}, night by night</h2>
    <ol class="nights">
      {#each episodes??[] as e (e.number)}
        <li>
          <span class="pic">{#if e.still}<img src={e.still} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={x=>x.currentTarget.setAttribute('hidden','')}/>{/if}<i>{e.number}</i></span>
          <div><strong>{e.name??'Episode '+e.number}</strong><small>{[e.minutes?runtime(e.minutes):'',day(e.date)].filter(Boolean).join(' · ')}</small>{#if e.overview}<p>{e.overview}</p>{/if}</div>
        </li>
      {:else}{#each Array(4) as _}<li aria-hidden="true"><span class="pic"></span><div></div></li>{/each}{/each}
    </ol>
  </section>
{/if}

<style>
  .block{margin:0 0 clamp(44px,5vw,84px);padding:0 var(--pad)}
  .block h2{margin:0 0 20px}
  img{display:block}
  b{background:none;padding:0;border-radius:0;color:inherit;text-transform:none}

  /* The screening: the picture lights the room, and pressing play dims everything else. */
  .theatre{display:grid;gap:clamp(20px,2.6vw,48px)}
  .screen{position:relative;min-width:0}
  .playing .screen{z-index:41}
  .playing .programme{position:relative;z-index:41}
  .dark{position:fixed!important;inset:0;z-index:40;background:#040406eb!important;border-radius:0!important;animation:dim .7s ease}
  @keyframes dim{from{opacity:0}}
  .glow{position:absolute;inset:4% 2% -6%;width:96%;height:100%;object-fit:cover;filter:blur(46px) saturate(1.5);opacity:.55}
  .sheet{position:relative;aspect-ratio:16/9;border-radius:14px;overflow:hidden;background:#08080b;box-shadow:0 24px 70px #0009}
  iframe{width:100%;height:100%;border:0;display:block}
  .curtain{position:absolute!important;inset:0;padding:0!important;border-radius:0!important;overflow:hidden;color:#fff7e8!important}
  .curtain img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;transition:scale .8s cubic-bezier(.2,.7,.2,1)}
  .curtain:hover img{scale:1.035}
  .curtain:after{content:"";position:absolute;inset:0;background:linear-gradient(0deg,#050507e0,transparent 48%)}
  .go{position:relative;z-index:1;display:grid;place-items:center;width:clamp(68px,7vw,104px);aspect-ratio:1;border-radius:50%;background:var(--hot);color:#160d0a;padding-left:.3em;box-shadow:0 0 0 12px #ff794c2e;transition:scale .25s}
  .curtain:hover .go{scale:1.07}
  .bill{position:absolute;z-index:1;left:clamp(16px,2vw,30px);right:16px;bottom:clamp(14px,1.8vw,26px);text-align:left;font:italic 700 clamp(18px,1.9vw,32px)/1.2 var(--face);display:-webkit-box;-webkit-line-clamp:3;line-clamp:3;-webkit-box-orient:vertical;overflow:hidden}
  .bill b,.programme b{display:block;font:700 12px/1.6 'DM Sans',sans-serif;color:var(--hot)}
  .under{display:flex;justify-content:space-between;position:relative}
  .programme{list-style:none;margin:0 calc(-1*var(--pad));padding:0 var(--pad);display:grid;grid-auto-flow:column;grid-auto-columns:min(66vw,280px);overflow-x:auto;gap:4px 12px;scrollbar-width:none}
  .programme button{width:100%;justify-content:flex-start!important;align-items:flex-start!important;text-align:left;gap:14px!important;padding:13px 12px!important;border-radius:12px!important;min-height:64px}
  .programme [aria-current]{background:#ffffff14}
  .programme i{font:italic 800 26px/1 var(--face);opacity:.5;min-width:1.1em}
  .programme [aria-current] i{opacity:1;color:var(--hot)}
  .programme span{min-width:0;font-weight:500;line-height:1.35;display:-webkit-box;-webkit-line-clamp:3;line-clamp:3;-webkit-box-orient:vertical;overflow:hidden}

  /* The contact sheet: one strip of film, holes and all. */
  .strip{margin:0 calc(-1*var(--pad));background:#050505;padding:0;border-block:1px solid #ffffff14}
  .film{display:grid;grid-auto-flow:column;grid-auto-columns:clamp(236px,25vw,430px);gap:12px;overflow-x:auto;padding:38px var(--pad);scroll-padding:var(--pad);scroll-snap-type:x proximity;scrollbar-width:thin;scrollbar-color:#d9cfbc55 transparent;
    background:
    repeating-linear-gradient(90deg,transparent 0 11px,#d9cfbc 11px 25px,transparent 25px 36px) 0 11px/100% 14px no-repeat local,
    repeating-linear-gradient(90deg,transparent 0 11px,#d9cfbc 11px 25px,transparent 25px 36px) 0 calc(100% - 11px)/100% 14px no-repeat local}
  .film button{position:relative;display:block!important;padding:0!important;border-radius:3px!important;overflow:hidden;aspect-ratio:16/9;scroll-snap-align:start;background:#17171b}
  .film img{width:100%;height:100%;object-fit:cover;transition:filter .35s,scale .5s;filter:saturate(.82) contrast(1.05)}
  .film button:hover img{filter:none;scale:1.03}
  .film em{position:absolute;right:9px;bottom:6px;font:700 13px/1 'DM Sans',sans-serif;color:#ffb454;text-shadow:0 1px 3px #000}
  .viewer{border:0;padding:0;margin:auto;background:none;max-width:min(96vw,1500px);width:max-content;color:#fff7e8;overflow:visible}
  .viewer::backdrop{background:#040406f2}
  .viewer img{max-width:100%;max-height:82vh;border-radius:6px;animation:develop .5s ease}
  @keyframes develop{from{opacity:0;filter:brightness(2.2) saturate(0)}}
  .turn{display:flex;align-items:center;justify-content:center;gap:10px;margin-top:10px;font-variant-numeric:tabular-nums}
  .turn button{min-width:48px;min-height:48px}

  /* The ticket. */
  .foyer{display:grid;gap:clamp(30px,4vw,80px);align-items:start}
  .ticket{color:#2b1a12;background:#f3e6cb;display:grid;filter:drop-shadow(0 18px 34px #0007);min-width:0;
    -webkit-mask:radial-gradient(circle 13px at 0 calc(100% - 78px),#0000 98%,#000) 0 0/51% 100% no-repeat,radial-gradient(circle 13px at 100% calc(100% - 78px),#0000 98%,#000) 100% 0/51% 100% no-repeat;
    mask:radial-gradient(circle 13px at 0 calc(100% - 78px),#0000 98%,#000) 0 0/51% 100% no-repeat,radial-gradient(circle 13px at 100% calc(100% - 78px),#0000 98%,#000) 100% 0/51% 100% no-repeat}
  .ticket .body{padding:clamp(24px,2.6vw,40px) clamp(26px,3vw,48px)}
  .ticket h2{font-size:clamp(28px,2.7vw,46px);line-height:1.05;margin:4px 0 20px;color:#2b1a12;overflow-wrap:anywhere}
  .ticket .admit{margin:0;font:700 14px/1.4 'DM Sans',sans-serif;color:#a13d1c;opacity:1}
  .ticket dl{display:grid;grid-template-columns:repeat(auto-fit,minmax(126px,1fr));gap:16px 22px;margin:0}
  .ticket dt{font-size:13px;color:#7a5a46}
  .ticket dd{margin:1px 0 0;font-weight:700;line-height:1.3}
  .ticket .laurel{max-width:none;margin:22px 0 0;padding-top:16px;border-top:1px solid #2b1a1233;font:italic 700 19px/1.4 var(--face);opacity:1}
  .tear{box-sizing:border-box;height:78px;border-top:2px dashed #2b1a1255;padding:18px clamp(26px,3vw,48px);display:flex;align-items:center;justify-content:space-between;gap:16px;font-weight:600;font-size:13px;font-variant-numeric:tabular-nums}
  .bars{display:flex;gap:2px;height:38px;overflow:hidden}.bars i{background:#2b1a12;flex:none}
  .crew ul{list-style:none;margin:0;padding:0}
  .crew li{display:flex;justify-content:space-between;gap:20px;padding:13px 0;border-top:1px solid #ffffff1f}
  .crew li span{opacity:.72}
  .crew li strong{text-align:right}

  /* The rest of the run. */
  .run{margin:0 calc(-1*var(--pad));grid-auto-columns:clamp(216px,19.4vw,350px);gap:18px}
  .run .fntile{position:relative;padding-left:clamp(62px,6.4vw,120px)!important}
  .run .fntile>b{position:absolute;left:0;top:clamp(76px,8.6vw,164px);text-align:left;font:italic 900 clamp(92px,9.4vw,172px)/.8 var(--face);letter-spacing:-.08em;color:transparent;-webkit-text-stroke:2px #fff7e88c;pointer-events:none}
  .run .fnart{z-index:1}
  .run [aria-current]>b{-webkit-text-stroke-color:var(--hot)}
  .run [aria-current] .fnart{outline:3px solid var(--hot);outline-offset:3px}
  .blank{background:#ffffff12}
  .nights{list-style:none;margin:0;padding:0;display:grid;gap:26px clamp(20px,2.4vw,40px);grid-template-columns:repeat(auto-fill,minmax(min(100%,300px),1fr))}
  .nights li{min-width:0}
  .pic{position:relative;display:block;aspect-ratio:16/9;border-radius:10px;overflow:hidden;background:#ffffff12;margin-bottom:11px}
  .pic img{width:100%;height:100%;object-fit:cover}
  .pic i{position:absolute;left:12px;bottom:6px;font:italic 800 44px/1 var(--face);color:#fff7e8;text-shadow:0 2px 14px #000c}
  .nights div{min-height:96px}
  .nights small{display:block;font:500 13px/1.5 'DM Sans',sans-serif!important;color:inherit!important;letter-spacing:0!important;text-transform:none!important;opacity:.72}
  .nights p{font-size:15px;line-height:1.5;margin:5px 0 0;display:-webkit-box;-webkit-line-clamp:3;line-clamp:3;-webkit-box-orient:vertical;overflow:hidden}

  @media(min-width:960px){
    .theatre:has(.programme){grid-template-columns:minmax(0,1fr) clamp(250px,23vw,370px)}
    .programme{margin:0;padding:0;grid-auto-flow:row;grid-auto-columns:auto;align-content:start;overflow:visible}
    .foyer{grid-template-columns:minmax(0,1.35fr) minmax(300px,1fr)}
  }
  @media(prefers-reduced-motion:reduce){.dark,.viewer img{animation:none}.curtain img,.film img,.go{transition:none}}
</style>
