<script lang="ts">
  // Awards in laurels, and what the film cost next to what it took in.
  import type { Info, Scores } from './titles';
  let {info,scores}:{info?:Info;scores?:Scores}=$props();
  // OMDb sends one sentence: "Won 2 Oscars. 20 wins & 40 nominations total".
  const laurels=$derived.by(()=>{
    const said=scores?.awards??'';
    const top=/\b(won|nominated for) (\d+) ([^.]+)/i.exec(said), wins=/(\d+) wins?\b/i.exec(said)?.[1], nods=/(\d+) nominations?\b/i.exec(said)?.[1];
    const prize=top?.[3].replace(/^Primetime /,'').replace(/ Awards?$/,'').replace(/ Film$/,'').trim();
    const won=/^won/i.test(top?.[1]??'');
    return [
      ...(top?[{n:top[2],name:won?prize:prize!.replace(/s$/,'')+(top[2]==='1'?' nomination':' nominations'),full:won}]:[]),
      ...(wins?[{n:wins,name:wins==='1'?'win':'wins',full:true}]:[]),
      ...(nods?[{n:nods,name:nods==='1'?'nomination':'nominations',full:false}]:[]),
    ];
  });
  // A branch: leaves in pairs along a curve, mirrored for the other side.
  const leaf='M0 0C4.2-3 4.4-8.6 0-13.4C-4.4-8.6-4.2-3 0 0Z';
  const branch=[...Array(7)].map((_,n)=>{
    const turn=(158-n*22)*Math.PI/180, x=50+37*Math.sin(turn), y=40-35*Math.cos(turn), along=158-n*22-90, size=1.12-n*.05;
    return [`translate(${x.toFixed(1)} ${y.toFixed(1)}) rotate(${(along+62).toFixed(0)}) scale(${size.toFixed(2)})`,`translate(${x.toFixed(1)} ${y.toFixed(1)}) rotate(${(along-22).toFixed(0)}) scale(${size.toFixed(2)})`];
  }).flat();
  const money=(n:number)=>new Intl.NumberFormat('en-US',{style:'currency',currency:'USD',notation:'compact',maximumFractionDigits:n<1e7?1:0}).format(n);
  const cost=$derived(info?.facts?.budget??0);
  const took=$derived(info?.facts?.takings||Number((scores?.box_office??'').replace(/[^\d]/g,''))||0);
  const today=new Date(Date.now()-new Date().getTimezoneOffset()*60000).toISOString().slice(0,10);
  const opens=$derived(info?.facts?.released&&info.facts.released>today?new Date(info.facts.released+'T12:00:00').toLocaleDateString('en-CA',{month:'long',day:'numeric',year:'numeric'}):'');
</script>
{#if laurels.length}
  <ul class="laurels" aria-label="Awards">{#each laurels as l (l.name)}
    <li><span class="wreath" class:full={l.full}>
      <svg viewBox="0 0 100 82" aria-hidden="true">{#each [1,-1] as side (side)}<g transform={side<0?'translate(100 0) scale(-1 1)':undefined}>{#each branch as t (t)}<path d={leaf} transform={t}/>{/each}</g>{/each}</svg>
      <strong class:three={l.n.length>2}>{l.n}</strong></span>
      <span class="what">{l.name}</span></li>
  {/each}</ul>
{/if}
{#if opens}<p class="opens">Opens {opens}</p>{/if}
{#if cost||took}
  <div class="money">
    {#if cost&&took}<span class="bar" aria-hidden="true"><i class="took" style="width:{took/Math.max(cost,took)*100}%"></i><i class="cost" class:over={cost>took} style="width:{cost/Math.max(cost,took)*100}%"></i></span>{/if}
    {#if cost}<span><strong>{money(cost)}</strong> to make</span>{/if}
    {#if took}<span><strong>{money(took)}</strong> earned</span>{/if}
  </div>
{/if}
<style>
  strong{font-weight:800}
  .laurels{list-style:none;margin:14px 0 0;padding:0;display:flex;gap:6px clamp(4px,.8vw,14px)}
  li{display:grid;justify-items:center;align-content:start;gap:3px;flex:0 1 78px;min-width:0;text-align:center}
  .wreath{position:relative;display:grid;place-items:center;width:100%;max-width:74px;aspect-ratio:100/82}
  svg{position:absolute;inset:0;width:100%;height:100%;overflow:visible;fill:none;stroke:var(--ink);stroke-width:1.3;opacity:.8}
  .full svg{fill:var(--hot);stroke:none;opacity:1}
  .wreath strong{position:relative;font-weight:900;font-stretch:78%;font-size:29px;line-height:1;letter-spacing:-.03em;margin-top:-4px}
  .wreath .three{font-size:23px}
  .what{font-size:13.5px;font-weight:700;font-stretch:88%;line-height:1.15}
  .money{display:flex;flex-wrap:wrap;justify-content:space-between;gap:0 12px;margin-top:14px;max-width:270px;font-size:14px;line-height:1.35}
  .bar{position:relative;flex:1 0 100%;height:7px;margin-bottom:6px}
  .bar i{position:absolute;inset:0 auto 0 0}
  .took{background:color-mix(in oklab,var(--hot) 45%,var(--bg))}
  .cost{background:var(--ink)}
  .cost.over{z-index:-1}.over{background:var(--ink)}.bar:has(.over){isolation:isolate}.bar:has(.over) .took{background:var(--hot)}
  .opens{margin:12px 0 0!important;font-size:15px!important;font-weight:700}
  @media(max-width:619px){
    .laurels{margin-top:12px;gap:6px}
    li{grid-template-columns:auto auto;align-items:center;align-content:center;width:auto;gap:7px;text-align:left}
    li{flex:none}.wreath{width:50px}.wreath strong{font-size:20px}.wreath .three{font-size:16px}
    .laurels{gap:6px 16px;flex-wrap:wrap}
    .money{display:none}
  }
</style>
