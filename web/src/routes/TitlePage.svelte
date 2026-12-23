<script lang="ts">
  import { ahead, sharpen } from './motion';
  // Under the banner: the cast, the episodes, one row of clips and stills, the rest of the series.
  import { ChevronLeft, ChevronRight, Play, X } from 'lucide-svelte';
  import TitleCast from './TitleCast.svelte';
  import { loadCollection, loadEpisodes, runtime, type Card, type Episode, type Info, type Reel } from './titles';
  type Subject={title:string;kind:string;tmdb?:string;year?:number;backdrop?:string};
  let {item,info,loading,season,open}:
    {item:Subject;info?:Info;loading:boolean;season:number;open:(c:Card)=>void}=$props();
  const stills=$derived(info?.stills??[]), reels=$derived(info?.reels??[]);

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

  const today=new Date(Date.now()-new Date().getTimezoneOffset()*60000).toISOString().slice(0,10);
  const day=(d:string|null|undefined)=>d?new Date(d+'T12:00:00').toLocaleDateString('en-CA',{month:'short',day:'numeric',...(d.slice(0,4)===today.slice(0,4)?{}:{year:'numeric'})}):'';
  // An episode nobody can watch yet gets a mention, not a box.
  const aired=$derived((episodes??[]).filter(e=>e.date?e.date<=today:!!e.still));
  const coming=$derived((episodes??[]).filter(e=>!aired.includes(e)));
  const soon=$derived.by(()=>{
    const [next,...later]=coming;
    if(!next)return '';
    const last=later.at(-1)?.date;
    return [(aired.length?'Next: episode ':'Starts with episode ')+next.number+(next.date?', '+day(next.date):''),
      later.length?later.length+' more'+(last?' through '+day(last):''):''].filter(Boolean).join(' · ');
  });
</script>

<TitleCast {info} {loading} {open}/>

{#if item.kind==='tv'&&info?.season_list?.length&&episodes?.length!==0}
  <section class="block" aria-label="Episodes" aria-busy={!episodes}>
    <div class="top"><h2>Season {season}</h2>{#if soon}<p>{soon}</p>{/if}</div>
    {#if !episodes||aired.length}<ol use:ahead class="nights">
      {#each aired as e (e.number)}
        <li>
          <span class="pic">{#if e.still}<img src={e.still} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={x=>x.currentTarget.setAttribute('hidden','')}/>{/if}</span>
          <strong>{e.number}. {e.name??'Episode '+e.number}</strong>
          <small>{[day(e.date),e.minutes?runtime(e.minutes):''].filter(Boolean).join(' · ')}</small>
          {#if e.overview}<p>{e.overview}</p>{/if}
        </li>
      {:else}{#each Array(6) as _}<li aria-hidden="true"><span class="pic"></span></li>{/each}{/each}
    </ol>{/if}
  </section>
{/if}

{#if reel||stills.length>2}
  <section class="block" class:playing aria-label="Trailers and clips">
    {#if playing}<button class="dark" aria-label="Bring the lights up" onclick={()=>playing=false}></button>{/if}
    <div use:ahead class="gallery">
      {#if reel}
        <div class="screen" bind:this={stage}>
          {#if playing}
            {#key reel.key}<iframe title={reel.name??kinds[reel.kind]+' for '+item.title} src={'https://www.youtube-nocookie.com/embed/'+reel.key+'?autoplay=1&rel=0'}
              allow="autoplay; encrypted-media; fullscreen; picture-in-picture" referrerpolicy="strict-origin-when-cross-origin" allowfullscreen></iframe>{/key}
          {:else}
            <button class="curtain" onclick={()=>roll(picked)} aria-label={'Play '+(reel.name??kinds[reel.kind])}>
              {#if poster(0)}<img use:sharpen={poster(0)} src={poster(0)} alt="" referrerpolicy="no-referrer"/>{/if}
              <span class="go"><Play size={26} fill="currentColor"/></span>
              <span class="bill">{reel.name??kinds[reel.kind]}</span>
            </button>
          {/if}
        </div>
        {#each reels as r,n (r.key)}{#if n>0}
          <button class="clip" aria-current={playing&&picked===n?'true':undefined} onclick={()=>roll(n)}>{#if stills.length>1}<img src={stills[(stills.length-n)%stills.length].small} alt="" loading="lazy" referrerpolicy="no-referrer"/>{/if}<Play size={18} fill="currentColor"/><span><b>{kinds[r.kind]}</b> {r.name}</span></button>
        {/if}{/each}
      {/if}
      {#each stills as s,n (s.small)}{#if !reel||n>0}
        <button class="still" onclick={()=>look(n)} aria-label={'Still '+(n+1)+' of '+stills.length}><img src={s.small} alt="" loading="lazy" referrerpolicy="no-referrer"/></button>
      {/if}{/each}
    </div>
    {#if playing&&reel}<div class="under"><button onclick={()=>playing=false}>Lights up</button><a href={'https://www.youtube.com/watch?v='+reel.key} target="_blank" rel="noreferrer">Open on YouTube</a></div>{/if}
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

{#if info?.collection&&(!series||series.titles.length>1)}
  <section class="fnrow" aria-label="In this series" aria-busy={!series}>
    <div class="fnheading"><h2>{series?.name??info.collection.name}</h2></div>
    <div use:ahead class="fnrail run">
      {#each series?.titles??[] as t (t.id)}
        <button class="fntile" aria-current={t.tmdb===item.tmdb?'true':undefined} onclick={()=>{if(t.tmdb!==item.tmdb)open(t)}}>
          <span class="fnart">{t.title}{#if t.poster}<img src={t.poster} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/if}</span>
          <strong>{t.title}</strong><span>{t.tmdb===item.tmdb?'You’re here':t.year??'Coming'}</span>
        </button>
      {:else}{#each [1,2,3] as n (n)}<div class="fntile" aria-hidden="true"><span class="fnart blank"></span><strong> </strong><span> </span></div>{/each}{/each}
    </div>
  </section>
{/if}

<style>
  .block{margin:0 0 clamp(30px,3vw,52px)}
  .block h2{margin:0}
  img{display:block}
  b{all:unset;font-weight:700}
  .top{display:flex;flex-wrap:wrap;align-items:baseline;gap:2px 22px;margin:0 var(--pad) 14px}
  .top p{margin:0;font-size:15px;opacity:.8}

  /* Episodes: one row to swipe. */
  .nights{list-style:none;margin:0;padding:0 var(--pad) 8px;display:grid;grid-auto-flow:column;grid-auto-columns:clamp(222px,18.5vw,330px);gap:18px;overflow-x:auto;scroll-padding:var(--pad);scroll-snap-type:x proximity;scrollbar-width:thin;scrollbar-color:#9995 transparent}
  .nights li{min-width:0;scroll-snap-align:start}
  .pic{display:block;aspect-ratio:16/9;border-radius:0;overflow:hidden;background:#ffffff12;margin-bottom:10px}
  .pic img{width:100%;height:100%;object-fit:cover}
  .nights strong{display:block;line-height:1.35}
  .nights small{display:block;font:500 13px/1.6 'DM Sans',sans-serif!important;color:inherit!important;letter-spacing:0!important;text-transform:none!important;opacity:.72}
  .nights p{font-size:14.5px;line-height:1.45;margin:3px 0 0;opacity:.88;display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}

  /* Clips and stills: the trailer leads, everything else sits beside it at half its height. */
  .gallery{--h:clamp(190px,23vw,430px);display:grid;grid-template-rows:repeat(2,calc((var(--h) - 12px)/2));grid-auto-flow:column;grid-auto-columns:max-content;gap:12px;overflow-x:auto;padding:4px var(--pad) 8px;scroll-padding:var(--pad);scrollbar-width:thin;scrollbar-color:#9995 transparent}
  .screen{grid-row:1/3;height:var(--h);aspect-ratio:16/9;position:relative;border-radius:0;overflow:hidden;background:#08080b}
  .playing .screen,.playing .under{position:relative;z-index:41}
  .dark{position:fixed!important;inset:0;z-index:40;background:#040406eb!important;border-radius:0!important;animation:dim .7s ease}
  @keyframes dim{from{opacity:0}}
  iframe{width:100%;height:100%;border:0;display:block}
  .curtain{position:absolute!important;inset:0;width:100%;padding:0!important;border-radius:0!important;overflow:hidden;color:#fff7e8!important}
  .curtain img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;transition:scale .8s cubic-bezier(.2,.7,.2,1)}
  .curtain:hover img{scale:1.035}
  .curtain:after{content:"";position:absolute;inset:0;background:linear-gradient(0deg,#050507d0,transparent 48%)}
  .go{position:relative;z-index:1;display:grid;place-items:center;width:clamp(58px,5vw,82px);aspect-ratio:1;border-radius:50%;background:var(--hot);color:#160d0a;padding-left:.25em;transition:scale .25s}
  .curtain:hover .go{scale:1.07}
  .bill{position:absolute;z-index:1;left:20px;right:16px;bottom:16px;text-align:left;font-weight:700;font-size:17px;line-height:1.3;display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
  .clip,.still{height:100%;aspect-ratio:16/9;padding:0!important;border-radius:0!important;overflow:hidden;display:block!important;background:#ffffff12}
  .clip{display:flex!important;flex-direction:column;align-items:flex-start!important;justify-content:space-between!important;padding:14px!important;text-align:left;color:inherit}
  .clip{position:relative}
  .clip img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;opacity:.3}
  .clip span,.clip :global(svg){position:relative}
  .clip :global(svg){color:var(--hot);flex:none}
  .clip span{font-size:14px;line-height:1.35;font-weight:500;display:-webkit-box;-webkit-line-clamp:3;line-clamp:3;-webkit-box-orient:vertical;overflow:hidden}
  .clip b{display:block;opacity:.7;font-weight:500;font-size:12.5px}
  .clip[aria-current]{outline:2px solid var(--hot)}
  .still img{width:100%;height:100%;object-fit:cover;transition:scale .5s}
  .still:hover img{scale:1.05}
  .under{display:flex;gap:20px;padding:6px var(--pad)}
  .viewer{border:0;padding:0;margin:auto;background:none;max-width:min(96vw,1500px);width:max-content;color:#fff7e8;overflow:visible}
  .viewer::backdrop{background:#040406f2}
  .viewer img{max-width:100%;max-height:82vh;border-radius:0;animation:develop .4s ease}
  @keyframes develop{from{opacity:0}}
  .turn{display:flex;align-items:center;justify-content:center;gap:10px;margin-top:10px;font-variant-numeric:tabular-nums}
  .turn button{min-width:48px;min-height:48px}

  .run [aria-current] .fnart{outline:3px solid var(--hot);outline-offset:3px}
  .blank{background:#ffffff12}
  @media(max-width:760px){.gallery{--h:47vw;gap:8px}.nights{grid-auto-columns:62vw}.clip{padding:10px!important}.clip span{font-size:13px;-webkit-line-clamp:2;line-clamp:2}.clip b{display:none}}
  @media(prefers-reduced-motion:reduce){.dark,.viewer img{animation:none}.curtain img,.still img,.go{transition:none}}
</style>
