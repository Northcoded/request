<script lang="ts">
  // One season as a row of bars, an episode each: taller is better liked, an outline hasn't aired yet.
  import { loadEpisodes, type Episode } from './titles';
  let {tmdb,season}:{tmdb:string;season:number}=$props();
  let episodes=$state.raw<Episode[]>([]);
  $effect(()=>{
    let current=true;
    loadEpisodes(tmdb,season).then(e=>{if(current)episodes=e},()=>{if(current)episodes=[]});
    return ()=>{current=false};
  });
  const today=new Date(Date.now()-new Date().getTimezoneOffset()*60000).toISOString().slice(0,10);
  const out=(e:Episode)=>!!e.date&&e.date<=today;
  const scored=$derived(episodes.filter(e=>e.score&&out(e)));
  const best=$derived(scored.length>1?scored.reduce((a,b)=>(b.score??0)>(a.score??0)?b:a):undefined);
  // The scale starts just below the weakest episode, so the differences show.
  const low=$derived(Math.min(...scored.map(e=>e.score??10))-.7), top=$derived(Math.max(...scored.map(e=>e.score??0)));
  const tall=(e:Episode)=>out(e)&&e.score?Math.round(24+76*(e.score-low)/Math.max(top-low,.1)):24;
</script>
{#if scored.length>1}
  <div class="run" role="img" aria-label="Season {season}, {episodes.length} episodes.{best?` Episode ${best.number} is the best liked, ${best.score?.toFixed(1)} out of 10.`:''}">
    <p><b>Season {season}</b>{#if best}<span>Best: episode {best.number}, <em>{best.score?.toFixed(1)}</em></span>{/if}</p>
    <div class="bars" class:many={episodes.length>16}>{#each episodes as e (e.number)}<i class:best={e===best} class:later={!out(e)} style="height:{tall(e)}%" title="{e.number}. {e.name??''}{out(e)&&e.score?' · '+e.score.toFixed(1):''}"></i>{/each}</div>
  </div>
{/if}
<style>
  .run{flex:1;display:flex;flex-direction:column;gap:9px;padding:calc(var(--gap)*.75) var(--gap);border-top:1px solid #f6f3ec38}
  p{display:flex;justify-content:space-between;gap:10px;margin:0!important;font-size:14px!important;line-height:1.2!important;font-weight:600;opacity:1!important;white-space:nowrap}
  p b{all:unset;font-weight:800}
  em{font-style:normal;font-weight:900;color:var(--hot)}
  .bars{flex:1;min-height:54px;max-height:120px;display:flex;align-items:end;gap:4px}
  .many{gap:2px}
  i{flex:1;min-width:0;max-width:34px;background:#f6f3ec52;transform-origin:50% 100%;animation:grow .5s cubic-bezier(.2,.7,.1,1) both}
  .best{background:var(--hot)}
  .later{background:none;box-shadow:inset 0 0 0 1.5px #f6f3ec52}
  @keyframes grow{from{transform:scaleY(0)}}
  @media(max-width:619px){.bars{flex:none;height:54px}}
  @media(prefers-reduced-motion:reduce){i{animation:none}}
</style>
