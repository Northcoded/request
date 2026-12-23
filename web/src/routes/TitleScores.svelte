<script lang="ts">
  import type { Info, Scores } from './titles';
  let {info,scores,loading}:{info?:Info;scores?:Scores;loading:boolean}=$props();
  const votes=(n:number|null|undefined)=>n?new Intl.NumberFormat('en-CA',{notation:'compact'}).format(n)+' votes':'Audience';
  // Every source on one scale, so the dials compare at a glance. The number keeps the source's own.
  const rows=$derived([
    ...(scores?.imdb!=null?[{full:scores.imdb*10,value:scores.imdb.toFixed(1),unit:'',name:'IMDb',note:votes(scores.imdb_votes),said:scores.imdb.toFixed(1)+' out of 10'}]:[]),
    ...(scores?.critics!=null?[{full:scores.critics,value:String(scores.critics),unit:'%',name:'Rotten Tomatoes',note:'Critics',said:scores.critics+' percent'}]:[]),
    ...(scores?.metacritic!=null?[{full:scores.metacritic,value:String(scores.metacritic),unit:'',name:'Metacritic',note:'Critics, of 100',said:scores.metacritic+' out of 100'}]:[]),
    ...(info?.score!=null?[{full:info.score*10,value:info.score.toFixed(1),unit:'',name:'TMDB',note:votes(info.votes),said:info.score.toFixed(1)+' out of 10'}]:[]),
  ]);
  const mood=(n:number)=>n>=70?'high':n>=50?'mid':'low';
</script>
{#if rows.length||loading}<dl class="scores" aria-label="Ratings" aria-busy={loading}>
  {#each rows as r,n (r.name)}
    <div class="score {mood(r.full)}" style="--n:{n}">
      <dd>
        <svg viewBox="0 0 64 64" aria-hidden="true">
          <circle cx="32" cy="32" r="28"/>
          <circle class="arc" cx="32" cy="32" r="28" pathLength="100" stroke-dasharray="{r.full} 100"/>
        </svg>
        <strong aria-hidden="true">{r.value}{#if r.unit}<i>{r.unit}</i>{/if}</strong>
        <span class="said">{r.said}</span>
      </dd>
      <dt>{r.name}<span>{r.note}</span></dt>
    </div>
  {:else}{#if loading}{#each [1,2,3] as n (n)}<div class="score"><div class="wait"></div></div>{/each}{/if}{/each}
</dl>{/if}
<style>
  .scores{display:flex;overflow-x:auto;scrollbar-width:none;gap:clamp(16px,2vw,30px);height:60px;margin:6px 0 12px;align-items:center}
  .scores::-webkit-scrollbar{display:none}
  .score{flex:none;display:flex;align-items:center;gap:11px;--tint:#fff7e8}
  .high{--tint:#86d9a4}.mid{--tint:#f4c65a}.low{--tint:#ff8a63}
  dd,dt{margin:0;white-space:nowrap}
  dd{position:relative;display:grid;place-items:center;width:54px;height:54px;border-radius:50%;background:#0a0a0e8c;backdrop-filter:blur(8px)}
  svg{position:absolute;inset:0;rotate:-90deg}
  circle{fill:none;stroke:#ffffff26;stroke-width:4}
  .arc{stroke:var(--tint);stroke-linecap:round;animation:sweep .9s cubic-bezier(.2,.8,.2,1) backwards;animation-delay:calc(var(--n)*90ms)}
  @keyframes sweep{from{stroke-dasharray:0 100}}
  strong{font:700 17px/1 'DM Sans',sans-serif;letter-spacing:-.03em;font-variant-numeric:tabular-nums;color:#fff7e8}
  i{font-style:normal;font-size:11px;font-weight:600;margin-left:1px;opacity:.8}
  dt{font-size:14px;font-weight:700;line-height:1.3}
  dt span{display:block;font-weight:500;opacity:.72;font-size:12.5px}
  .said{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)}
  .wait{width:54px;height:54px;border-radius:50%;background:#ffffff12}
  @media(prefers-reduced-motion:reduce){.arc{animation:none}}
</style>
