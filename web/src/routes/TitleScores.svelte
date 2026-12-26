<script lang="ts">
  import imdb from 'simple-icons/icons/imdb.svg?raw';
  import tomatoes from 'simple-icons/icons/rottentomatoes.svg?raw';
  import metacritic from 'simple-icons/icons/metacritic.svg?raw';
  import tmdb from 'simple-icons/icons/themoviedatabase.svg?raw';
  import letterboxd from './letterboxd.svg?raw';
  import type { Info, Scores } from './titles';
  type Row = {value:string;name:string;mark:string;ink:string;said:string};
  let {info,scores,loading,given}:{info?:Info;scores?:Scores;loading:boolean;given?:Row[]}=$props();
  // Each source keeps its own scale.
  const rows=$derived.by(():Row[]=>{
    if(given)return given;
    const found:Row[]=[
      ...(scores?.imdb!=null?[{value:scores.imdb.toFixed(1),name:'IMDb',mark:imdb,ink:'#f5c518',said:' out of 10'}]:[]),
      ...(scores?.critics!=null?[{value:scores.critics+'%',name:'Rotten Tomatoes',mark:tomatoes,ink:'#fa320a',said:''}]:[]),
      ...(scores?.metacritic!=null?[{value:String(scores.metacritic),name:'Metacritic',mark:metacritic,ink:'var(--ink)',said:' out of 100'}]:[]),
      ...(scores?.letterboxd!=null?[{value:scores.letterboxd.toFixed(1),name:'Letterboxd',mark:letterboxd,ink:'',said:' out of 5'}]:[]),
    ];
    // A series rarely has more than IMDb's score, so TMDB's stands beside it.
    if(found.length<2&&!loading&&info?.score!=null)found.push({value:info.score.toFixed(1),name:'TMDB',mark:tmdb,ink:'#01b4e4',said:' out of 10'});
    return found;
  });
</script>
<ul class="marks" aria-label="Ratings" aria-busy={loading}>
  {#each rows as r (r.name)}
    <li><strong>{r.value}<span class="fnunseen">{r.said}</span></strong>{#if r.mark}<i style:color={r.ink||null} aria-hidden="true">{@html r.mark.replace(/<title>.*?<\/title>/,'')}</i>{/if}<span class="src">{r.name}</span></li>
  {:else}{#if loading}{#each [1,2,3] as n (n)}<li class="blank" aria-hidden="true"><strong>&nbsp;</strong><span class="src">&nbsp;</span></li>{/each}{/if}{/each}
</ul>
<style>
  ul{list-style:none;margin:0;padding:0}
  .marks li{display:flex;align-items:center;gap:10px;line-height:1}
  strong{white-space:nowrap;font-size:clamp(34px,2.8vw,50px);font-weight:900;font-stretch:80%;letter-spacing:-.03em;line-height:.98;min-width:1.95em;color:var(--hot)}
  i{flex:none;width:clamp(26px,1.9vw,34px);line-height:0}
  i :global(svg){width:100%;fill:currentColor}
  .src{font-size:clamp(15px,1.08vw,18px);font-weight:700;font-stretch:88%;letter-spacing:-.01em;line-height:1.05}
  .blank strong{background:#ffffff14;height:.8em;margin:.09em 0}
  /* Four take the height of three. */
  .marks:has(li:nth-child(4)) strong{font-size:clamp(28px,2.1vw,38px)}
  .marks:has(li:nth-child(4)) i{width:clamp(23px,1.6vw,28px)}
  .marks:has(li:nth-child(4)) .src{white-space:nowrap}
  /* Two stand side by side, three or more stack. */
  @media(min-width:620px){
    .marks:has(li:nth-child(2):last-child){display:grid;grid-template-columns:auto auto;justify-content:space-between;gap:12px}
    .marks:has(li:nth-child(2):last-child) li{display:grid;grid-template-columns:auto auto;justify-content:start;gap:3px 9px}
    .marks:has(li:nth-child(2):last-child) strong{min-width:0}
    .marks:has(li:nth-child(2):last-child) .src{grid-column:1/-1;font-size:15px;white-space:nowrap}
  }
  @media(max-width:860px){strong{font-size:38px}}
  @media(max-width:619px){
    .marks{display:flex;gap:6px clamp(12px,6vw,26px);min-height:55px}
    .marks li{display:grid;grid-template-columns:auto 1fr;gap:3px 8px;align-content:start}
    strong{min-width:0;font-size:34px}i{width:25px}
    .src{grid-column:1/-1;line-height:1.3;white-space:nowrap}
    .marks:has(li:nth-child(4)){gap:6px;justify-content:space-between}
    .marks:has(li:nth-child(4)) li{gap:3px 6px}
    .marks:has(li:nth-child(4)) strong{font-size:clamp(24px,7.7vw,31px)}
    .marks:has(li:nth-child(4)) i{width:clamp(18px,5.6vw,22px)}
    .marks:has(li:nth-child(4)) .src{font-size:clamp(11px,3.3vw,13px)}
    .blank{width:74px}
    /* In a phone's banner they share one slim row, and the marks say whose they are. */
    :global(.slide) .marks,:global(.slide) .marks:has(li:nth-child(4)){min-height:26px;gap:0 clamp(9px,3.4vw,17px);justify-content:flex-start;align-items:center}
    :global(.slide) .marks li,:global(.slide) .marks:has(li:nth-child(4)) li{display:flex;gap:6px}
    :global(.slide) .marks strong,:global(.slide) .marks:has(li:nth-child(4)) strong{font-size:25px}
    :global(.slide) .marks i,:global(.slide) .marks:has(li:nth-child(4)) i{width:19px}
    :global(.slide) .marks .src{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)}
    :global(.slide) .marks .blank{width:52px}
  }
</style>
