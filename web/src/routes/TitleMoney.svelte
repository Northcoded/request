<script lang="ts">
  // One banknote is the whole budget. The second row shows how many of them the film brought back.
  import { TrendingDown, TrendingUp } from 'lucide-svelte';
  import type { Info, Scores } from './titles';
  let {info,scores}:{info?:Info;scores?:Scores}=$props();
  const cost=$derived(info?.facts?.budget??0);
  const took=$derived(info?.facts?.takings||Number((scores?.box_office??'').replace(/[^\d]/g,''))||0);
  const times=$derived(cost&&took?took/cost:0);
  // Cinemas keep about half of every ticket, so a film needs roughly twice its budget to pay for itself.
  const paid=$derived(times>=2);
  const early=$derived.by(()=>{const d=info?.facts?.released;return !!d&&Date.now()-new Date(d+'T12:00:00').getTime()<60*864e5});
  const mood=$derived(paid?'up':early?'open':'down');
  const money=(n:number)=>new Intl.NumberFormat('en-US',{style:'currency',currency:'USD',notation:'compact',maximumFractionDigits:n<1e7||n>=1e9?1:0}).format(n);
  const size=$derived(times<.995?Math.round(times*100)+'%':(times<10?Number(times.toFixed(1)):new Intl.NumberFormat('en-US').format(Math.round(times)))+'×');
  // Past sixteen they are only a full pile. The number says the rest.
  const notes=$derived.by(()=>{const n=Math.min(times,16);return [...Array(Math.ceil(n-.04))].map((_,i)=>Math.min(1,n-i))});
  const today=new Date(Date.now()-new Date().getTimezoneOffset()*60000).toISOString().slice(0,10);
  const opens=$derived(info?.facts?.released&&info.facts.released>today?new Date(info.facts.released+'T12:00:00').toLocaleDateString('en-CA',{month:'long',day:'numeric',year:'numeric'}):'');
</script>
{#snippet note(part:number,ghost=false)}
  <i class="note"><svg viewBox="0 0 34 18" aria-hidden="true">
    {#if ghost}<rect class="ghost" x="1" y="1" width="32" height="16"/>{/if}
    <g style="clip-path:inset(0 {(1-part)*100}% 0 0)"><rect class="paper" x=".5" y=".5" width="33" height="17"/><circle cx="17" cy="9" r="4.6"/><path d="M4 4h3M4 14h3M27 4h3M27 14h3"/></g>
  </svg></i>
{/snippet}
{#if opens}<p class="opens">Opens {opens}</p>{/if}
{#if times}
  <div class="money {mood}" role="group" aria-label="Box office">
    <p class="verdict"><strong>{size}</strong>{#if paid}<TrendingUp size={24}/>{:else if !early}<TrendingDown size={24}/>{/if}<span>{times<.995?'of ':''}its budget{early?' so far':times<.995?' back':''}</span><b class="sum">{money(cost)} cost, {money(took)} earned</b></p>
    <dl>
      <div><dt>Cost</dt><dd class="pile">{@render note(1)}</dd><dd>{money(cost)}</dd></div>
      <div class="took"><dt>Earned</dt><dd class="pile">{#each notes as part,n (n)}{@render note(part,n===0&&times<1)}{/each}</dd><dd>{money(took)}</dd></div>
    </dl>
  </div>
{:else if cost||took}<p class="opens">{cost?money(cost)+' to make':money(took)+' earned'}</p>{/if}
<style>
  .money{--tone-of-money:var(--ink);margin-top:16px;max-width:300px}
  .up{--tone-of-money:#4fd685}.down{--tone-of-money:#ff6a55}
  .verdict{display:flex;align-items:center;gap:8px;margin:0 0 7px!important;font-size:15.5px!important;font-weight:700;line-height:1.1!important;opacity:1!important}
  .verdict strong{font-weight:900;font-stretch:80%;font-size:clamp(30px,2.3vw,42px);line-height:.95;letter-spacing:-.03em}
  .verdict strong,.verdict :global(svg){color:var(--tone-of-money);flex:none}
  .verdict :global(svg){stroke-width:3}
  .sum{display:none}
  dl{margin:0;display:grid;gap:5px}
  dl div{display:grid;grid-template-columns:52px minmax(0,1fr) auto;align-items:center;gap:8px;font-size:14px;line-height:1}
  dt,dd{margin:0}
  dd:last-child{font-weight:800;font-size:15px}
  .took dd:last-child{color:var(--tone-of-money)}
  .pile{display:flex}
  .note{flex:0 1 36px;min-width:0;height:18px}
  .note:last-child{flex:0 0 34px}
  .note svg{display:block;width:34px;height:18px;overflow:visible}
  .paper{fill:var(--ink);stroke:var(--bg);stroke-width:1}
  .took .paper{fill:var(--tone-of-money)}
  circle{fill:none;stroke:var(--bg);stroke-width:1.6}
  path{stroke:var(--bg);stroke-width:1.6}
  .ghost{fill:none;stroke:var(--tone-of-money);stroke-width:1;stroke-dasharray:3 2}
  .opens{margin:12px 0 0!important;font-size:15px!important;font-weight:700}
  @media(max-width:619px){.money{margin-top:10px;max-width:none}dl{display:none}.verdict{margin:0!important;flex-wrap:wrap;gap:3px 8px!important}.sum{all:unset;display:block;flex:1 0 100%;font-weight:500;font-size:14px}}
</style>
