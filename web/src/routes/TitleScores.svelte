<script lang="ts">
  import type { Info, Scores } from './titles';
  let {info,scores,loading}:{info?:Info;scores?:Scores;loading:boolean}=$props();
  const votes=(n:number|null|undefined)=>n?new Intl.NumberFormat('en-CA',{notation:'compact'}).format(n)+' votes':'';
  const rows=$derived([
    ...(scores?.imdb!=null?[{value:scores.imdb.toFixed(1),of:'/10',name:'IMDb',note:votes(scores.imdb_votes)}]:[]),
    ...(scores?.critics!=null?[{value:String(scores.critics),of:'%',name:'Rotten Tomatoes',note:'critics'}]:[]),
    ...(scores?.metacritic!=null?[{value:String(scores.metacritic),of:'/100',name:'Metacritic',note:''}]:[]),
    ...(info?.score!=null?[{value:info.score.toFixed(1),of:'/10',name:'TMDB',note:votes(info.votes)}]:[]),
  ]);
</script>
<dl class="scores" aria-label="Ratings" aria-busy={loading}>
  {#each rows as r (r.name)}
    <div><dd><strong>{r.value}</strong><i>{r.of}</i></dd><dt>{r.name}{#if r.note}<span>{r.note}</span>{/if}</dt></div>
  {:else}{#if loading}<div class="wait"></div><div class="wait"></div><div class="wait"></div>{/if}{/each}
</dl>
<style>
  .scores{display:flex;flex-wrap:nowrap;overflow-x:auto;scrollbar-width:none;gap:clamp(18px,2.2vw,38px);height:92px;margin:6px 0 10px;align-items:flex-start}
  .scores div{flex:none}
  dd,dt{margin:0;white-space:nowrap}
  strong{font:italic 800 clamp(28px,2.4vw,40px)/1.1 var(--face);letter-spacing:-.02em}
  i{font-style:normal;font-size:13px;opacity:.72;margin-left:3px}
  dt{font-size:13px;font-weight:600;margin-top:2px}
  dt span{display:block;font-weight:400;opacity:.72;font-size:12px}
  .wait{width:74px;height:46px;border-radius:8px;background:#ffffff14}
</style>
