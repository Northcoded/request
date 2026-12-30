<script lang="ts">
  import {localDay,type Guide,type Entry} from './guide';
  import {appFetch} from './session';
  import {deviceHeader} from './push';
  import { ahead } from './motion';
  // Under the banner: the episodes, the cast, the rest of the series.
  import TitleReview from './TitleReview.svelte';
  import Playback from "./Playback.svelte";
  import TitleCast from './TitleCast.svelte';
  import TitleSaga from './TitleSaga.svelte';
  import { episodesAt, follow, runtime, type Card, type Episode, type Info, type Review } from './titles';
  type Subject={title:string;kind:string;tmdb?:string;year?:number;backdrop?:string};
  let {item,info,loading,season,open,snapshot,unavailable,refresh,waiting=false,couch=false,review=null}:
    {snapshot?:Guide;unavailable:boolean;refresh:()=>void;waiting?:boolean;couch?:boolean;review?:Review|null;item:Subject;info?:Info;loading:boolean;season:number;open:(c:Card)=>void}=$props();
  let episodes=$state.raw<Episode[]>();
  $effect(()=>{
    const id=item.kind==='tv'&&info?.season_list?.length?item.tmdb:undefined, n=season;episodes=undefined;
    return id?follow(episodesAt(id,n),e=>episodes=e,()=>episodes=[]):undefined;
  });

  let today=$state(localDay());
  $effect(()=>{
    const clock=setInterval(()=>today=localDay(),60000);
    return ()=>clearInterval(clock);
  });
  function countdown(date:string){
    const days=Math.round((Date.parse(date)-Date.parse(today))/86400000);
    return days===1?'Tomorrow':days>0?'In '+days+' days':'';
  }
  let busy=$state(0), notice=$state('');
  $effect(()=>{if(item.tmdb&&season)notice=''});
  async function get(n:number,row?:Entry){
    if(busy)return;
    busy=n;
    const key=item.tmdb,s=season;
    const path=row?.ask?'asks/'+row.ask+'/again':row?.lost?'watching/season/'+row.lost+'/again':'shows/request';
    notice='Checking episode '+n+'…';
    try{
      const r=await appFetch('/api/v1/'+path,{method:'POST',headers:{...deviceHeader(),'Content-Type':'application/json'},
        body:path==='shows/request'?JSON.stringify({tmdb:Number(key),season:s,episode:n}):undefined,signal:AbortSignal.timeout(60000)});
      const data=await r.json().catch(()=>null);
      if(key===item.tmdb&&s===season)notice=data?.message??(r.ok?'Episode '+n+' requested. Check Downloads for progress.':'Couldn’t request this episode.');
    }catch{notice='Check Downloads to see whether the request went through.'}
    busy=0;refresh();
  }
  const status=(r:Entry)=>({ready:'Ready in Jellyfin',unknown:'In Jellyfin',resume:'Resume',watched:'Watched',working:'In progress',failed:'Stopped',searching:'Searching',lost:'Copy unavailable'})[r.state];
  const day=(d:string|null|undefined)=>d?new Date(d+'T12:00:00').toLocaleDateString('en-CA',{month:'short',day:'numeric',...(d.slice(0,4)===today.slice(0,4)?{}:{year:'numeric'})}):'';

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

{#if item.kind==='tv'&&info?.season_list?.length&&episodes?.length!==0}
  <section class="block" aria-label="Episodes" aria-busy={!episodes}>
    <div class="top"><h2>Season {season}</h2>{#if soon}<p>{soon}</p>{/if}</div>
    {#if unavailable||snapshot?.incomplete}<p class="alert">Some Jellyfin progress is unavailable. <button onclick={()=>refresh()}>Refresh</button></p>{/if}
    {#if notice}<p role="status" class="alert">{notice}</p>{/if}
    {#key item.tmdb+'-'+season}<ol use:ahead class="nights">
      {#each episodes??[] as e (e.number)}
        {@const row=snapshot?.episodes[e.number]}
        {@const future=!e.date||e.date>today}
        <li>
          <span class="pic">
            <span class="ticket"><span>S{season} / E{e.number}</span>
              <em>{future&&!row?.link?(e.date?day(e.date):'To be announced'):'Episode '+e.number}</em>
              {#if future&&e.date&&!row?.link}<span>{countdown(e.date)}</span>{/if}
            </span>
            {#if e.still}<img src={e.still} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={x=>x.currentTarget.setAttribute('hidden','')}/>{/if}
            <Playback done={row?.state==='watched'} progress={row?.progress}/>
          </span>
          <strong>{e.number}. {e.name??'Episode '+e.number}</strong>
          <small>{[day(e.date),e.minutes?runtime(e.minutes):''].filter(Boolean).join(' · ')}</small>
          {#if row?.link}
            <a href={row.link} target="_blank" rel="noreferrer">{status(row)}{row.progress?' · '+Math.round(row.progress*100)+'%':''} ↗</a>
          {:else if future}<b>{e.date?(e.still?countdown(e.date):'Upcoming'):'Date pending'}</b>
          {:else if row}
            {#if row.state==='failed'||row.state==='lost'}
              <button disabled={!!busy} onclick={()=>get(e.number,row)}>{row.other?'Try another copy':'Try again'}</button>
            {:else}<b>{status(row)}</b>{/if}
            {#if row.retry}<small>Next check · {new Date(row.retry*1000).toLocaleString()}</small>{/if}
            {#if row.message}<p>{row.message}</p>{/if}
          {:else if snapshot&&!snapshot.incomplete&&!unavailable}
            {#if waiting}<b>Season requested</b>
            {:else}<button disabled={!!busy} onclick={()=>get(e.number)}>Get missing episode {e.number}</button>{/if}
          {/if}
          {#if e.overview}<details><summary>Synopsis</summary><p>{e.overview}</p></details>{/if}
        </li>
      {:else}{#each Array(6) as _}<li aria-hidden="true"><span class="pic"></span></li>{/each}{/each}
    </ol>{/key}
  </section>
{/if}

<TitleCast {info} {loading} {open}/>
{#if review}<div class="below"><TitleReview {review}/></div>{/if}

<TitleSaga {item} {info} {couch} {open}/>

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
  .pic{position:relative;display:block;aspect-ratio:16/9;overflow:hidden;background:#ffffff12;margin-bottom:10px}
  .ticket{position:absolute;inset:0;display:flex;flex-direction:column;justify-content:space-between;padding:6%;font:800 13px/1 var(--face);letter-spacing:.08em;text-transform:uppercase;background:repeating-linear-gradient(128deg,transparent 0 10px,#ffffff05 10px 12px),linear-gradient(115deg,var(--bg),color-mix(in srgb,var(--hot) 26%,var(--bg)));border:1px solid color-mix(in srgb,var(--hot) 36%,transparent)}
  .ticket em{font:900 clamp(22px,1.8vw,32px)/1 var(--face);color:var(--hot);letter-spacing:-.03em}
  .pic img{position:relative;width:100%;height:100%;object-fit:cover}
  .nights strong{display:block;line-height:1.35}
  .nights small{display:block;font:500 13px/1.6 var(--face)!important;color:inherit!important;letter-spacing:0!important;text-transform:none!important;opacity:.72}
  .alert{margin:10px var(--pad)}
  .nights a,.nights button,.nights b,.alert button,summary{display:inline-flex;align-items:center;min-height:44px;color:var(--hot);font:700 15px var(--face);text-decoration:none;background:none;border:0;padding:0}
  .nights button,.alert button,summary{cursor:pointer}
  .nights a:hover,button:hover,summary:hover{text-decoration:underline}
  summary{color:inherit;font-size:14px}
  summary:after{content:' +';margin-left:5px}
  details[open] summary:after{content:' −'}
  .nights p{font-size:14.5px;line-height:1.45;margin:3px 0 0;opacity:.88;overflow-wrap:anywhere}

  @media(max-width:760px){.nights{grid-auto-columns:62vw}}
</style>
