<script lang="ts">
  // Awards the way a film poster shows them: what, from whom and for what, between two laurel branches.
  import { Trophy } from 'lucide-svelte';
  import type { Honour, Scores } from './titles';
  let {scores,honours=[]}:{scores?:Scores;honours?:Honour[]}=$props();
  const many=(n:number,s:string)=>n===1||/[’']/.test(s)?s:s+'s';
  // OMDb sends one sentence: "Won 2 Oscars. 20 wins & 40 nominations total".
  const said=$derived(scores?.awards??'');
  const count=(what:string)=>Number(new RegExp('(\\d+) '+what+'s?\\b','i').exec(said)?.[1]??0);
  const wins=$derived(count('win')), nods=$derived(count('nomination'));
  const laurels=$derived.by(()=>{
    // The big awards, or whatever was won. An obscure nomination is left to the tally.
    if(honours.length)return honours.slice(0,2).map(h=>h.won
      ?{won:true,top:'Winner',main:(h.won>1?h.won+'\u00a0':'')+many(h.won,h.body),sub:h.best}
      :{won:false,top:h.nominated>1?h.nominated+' nominations':'Nominee',main:many(h.nominated,h.body),sub:h.best});
    const [,verb,n,name]=/\b(won|nominated for) (\d+) ([^.]+)/i.exec(said)??[];
    if(!n)return [];
    const body=name.replace(/^Primetime /,'').replace(/ Awards?$/,'').replace(/ Film$/,'').trim(), won=/^won/i.test(verb);
    return [{won,top:won?'Winner':n==='1'?'Nominee':n+' nominations',main:won&&n!=='1'?n+' '+body:body,sub:null}];
  });
  const tally=$derived([wins?wins+(wins===1?' win':' wins'):'',nods?nods+(nods===1?' nomination':' nominations'):''].filter(Boolean).join(', '));
  // One branch: leaves in pairs up a curve. The other side is its mirror image.
  const leaf='M0 0C3.6-2.6 3.8-7.4 0-11.6C-3.8-7.4-3.6-2.6 0 0Z';
  const branch=[...Array(8)].flatMap((_,n)=>{
    const f=n/7, x=22-17*Math.sin(Math.PI*(.12+f*.74)), y=70-f*58, lean=-46+f*84, size=1-f*.22;
    return [lean-34,lean+38].map(a=>`translate(${x.toFixed(1)} ${y.toFixed(1)}) rotate(${a.toFixed(0)}) scale(${size.toFixed(2)})`);
  });
</script>
{#snippet side(flip:boolean)}<svg viewBox="0 0 26 78" class:flip aria-hidden="true">{#each branch as t (t)}<path d={leaf} transform={t}/>{/each}</svg>{/snippet}
{#if laurels.length||tally}
  <div class="honours" role="group" aria-label="Awards">
    {#if laurels.length}<ul>{#each laurels as l (l.top+l.main)}
      <li class:won={l.won}>{@render side(false)}<span class="words"><em>{l.top}</em><strong>{l.main}</strong>{#if l.sub}<span>{l.sub}</span>{/if}</span>{@render side(true)}</li>
    {/each}</ul>{/if}
    {#if tally}<p class="tally"><Trophy size={18}/><span>{#if laurels.length}{tally}<span class="all">{" in all"}</span>{:else}{tally.replace(/(win|nomination)/,'award $1')}{/if}</span></p>{/if}
  </div>
{/if}
<style>
  .honours{margin-top:16px;container-type:inline-size;display:flex;flex-direction:column;justify-content:center}
  ul{list-style:none;margin:0;padding:0;display:flex;gap:7px}
  li{flex:0 1 auto;max-width:160px;min-width:min-content;display:flex;align-items:center;justify-content:center;gap:3px;text-align:center}
  svg{flex:none;width:20px;height:62px;overflow:visible;fill:none;stroke:var(--ink);stroke-width:1.1;opacity:.85}
  .flip{scale:-1 1}
  .won svg{fill:var(--hot);stroke:none;opacity:1}
  .words{min-width:0;overflow-wrap:normal;display:grid;gap:2px;justify-items:center}
  em{font-style:normal;font-size:12px;font-weight:700;font-stretch:88%;line-height:1.1}
  .won em{color:var(--hot)}
  strong{font-weight:900;font-stretch:74%;font-size:20px;line-height:.95;letter-spacing:-.01em}
  .words>span{display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;font-size:12.5px;font-weight:500;font-stretch:88%;line-height:1.15;text-wrap:balance}
  .tally{display:flex;align-items:center;gap:8px;margin:0!important;font-size:15px!important;font-weight:700;opacity:1!important}
  ul+.tally{margin-top:9px!important;font-size:14px!important;font-weight:500}
  .tally :global(svg){all:unset;flex:none;width:18px;height:18px;color:var(--hot);fill:none;stroke:currentColor;stroke-width:2}
  /* Two side by side need room for their words. In a narrow column they stack. */
  @media(min-width:620px){li:not(:only-child) svg{width:16px;height:50px}@container(max-width:255px){ul{flex-direction:column;align-items:flex-start}.all{display:none}}}
  @media(max-width:619px){svg{width:18px;height:54px}strong{font-size:19px}li{flex:0 1 170px}ul+.tally{display:none}}
  @media(min-width:620px) and (max-height:760px){li:nth-child(2){display:none}}
</style>
