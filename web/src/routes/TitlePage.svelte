<script lang="ts">
  import { ahead } from './motion';
  // Under the banner: the cast, the episodes, the rest of the series.
  import TitleReview from './TitleReview.svelte';
  import TitleCast from './TitleCast.svelte';
  import { loadCollection, loadEpisodes, runtime, type Card, type Episode, type Info, type Review } from './titles';
  type Subject={title:string;kind:string;tmdb?:string;year?:number;backdrop?:string};
  let {item,info,loading,season,open,review=null}:
    {review?:Review|null;item:Subject;info?:Info;loading:boolean;season:number;open:(c:Card)=>void}=$props();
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
{#if review}<div class="below"><TitleReview {review}/></div>{/if}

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
  /* On a phone the first screen is full, so the review sits under the cast. */
  .below{display:none}
  @media(max-width:619px){.below{display:block;margin:10px var(--pad) 40px}}
  .block{margin:0 0 clamp(30px,3vw,52px)}
  .block h2{margin:0}
  img{display:block}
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

  .run [aria-current] .fnart{outline:3px solid var(--hot);outline-offset:3px}
  .blank{background:#ffffff12}
  @media(max-width:760px){.nights{grid-auto-columns:62vw}}
</style>
