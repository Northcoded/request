<script lang="ts">
  // One stamp: the verdict, then what the film earned and what it cost.
  import type { Info, Scores } from './titles';
  let {info,scores}:{info?:Info;scores?:Scores}=$props();
  const cost=$derived(info?.facts?.budget??0);
  const took=$derived(info?.facts?.takings||Number((scores?.box_office??'').replace(/[^\d]/g,''))||0);
  const early=$derived.by(()=>{const d=info?.facts?.released;return !!d&&Date.now()-new Date(d+'T12:00:00').getTime()<60*864e5});
  // Cinemas keep about half of every ticket, so a film needs roughly twice its budget to pay for itself.
  const verdict=$derived.by(()=>{
    if(!cost||!took)return undefined;
    const times=took/cost;
    return times>=5?{word:'Smash hit',mood:'up',size:'s9'}:times>=2?{word:'Hit',mood:'up',size:'s3'}
      :early?{word:'In theatres',mood:'open',size:'s11'}:times>=1?{word:'Fell short',mood:'down',size:'s10'}:{word:'Flop',mood:'down',size:'s4'};
  });
  const money=(n:number)=>new Intl.NumberFormat('en-US',{style:'currency',currency:'USD',notation:'compact',maximumFractionDigits:n<1e7||n>=1e9?1:0}).format(n);
  const today=new Date(Date.now()-new Date().getTimezoneOffset()*60000).toISOString().slice(0,10);
  const opens=$derived(info?.facts?.released&&info.facts.released>today?new Date(info.facts.released+'T12:00:00').toLocaleDateString('en-CA',{month:'long',day:'numeric',year:'numeric'}):'');
</script>
{#if opens}<p class="opens">Opens {opens}</p>{/if}
{#if verdict}
  <div class="office {verdict.mood}" role="group" aria-label="Box office">
    <p class="verdict"><span class="label">Box office</span><strong class={verdict.size}>{verdict.word}</strong></p>
    <p><span class="label">{early?'So far':'Earned'}</span><b>{money(took)}</b></p>
    <p><span class="label">Cost</span><b>{money(cost)}</b></p>
  </div>
{:else if cost||took}<p class="opens">{cost?money(cost)+' to make':money(took)+' earned'}</p>{/if}
<style>
  .office{--stamp:var(--hot);display:grid;grid-template-columns:1fr 1fr;container-type:inline-size;margin-top:18px;text-transform:uppercase}
  .up{--stamp:#4fd685}.down{--stamp:#ff6a55}
  .office p{margin:0!important;padding:10px var(--gap,14px) 12px;min-width:0;max-width:none!important;line-height:1!important;opacity:1!important}
  .office .verdict{grid-column:1/-1;background:var(--stamp);color:var(--bg);padding:8px calc(var(--gap,14px) - 1px) 11px}
  .office p:last-child{border-left:1px solid #f6f3ec38}
  .label{display:block;font-size:10.5px;font-weight:800;font-stretch:112%;letter-spacing:.02em;line-height:1.35;white-space:nowrap}
  strong{display:block;font-weight:900;line-height:.86;letter-spacing:-.02em;word-spacing:.09em;white-space:nowrap;margin-top:3px}
  /* Each word is drawn as wide as the box. */
  .s3{font-size:30.3cqw;font-stretch:125%}.s4{font-size:28.7cqw;font-stretch:108%}.s9{font-size:19.2cqw;font-stretch:72%}.s10{font-size:19.2cqw;font-stretch:68%}.s11{font-size:19.2cqw;font-stretch:62%}
  b{all:unset;display:block;font-weight:900;font-stretch:78%;font-size:clamp(27px,11.8cqw,36px);line-height:.95;letter-spacing:-.02em;white-space:nowrap;color:var(--stamp)}
  p:last-child b{color:var(--ink)}
  .opens{margin:12px 0 0!important;font-size:15px!important;font-weight:700}
  @media(max-width:619px){
    .office{grid-template-columns:auto 1fr 1fr}
    .office .verdict{grid-column:auto;padding:5px 10px 6px 9px}
    .office p{padding:5px 10px 6px}
    strong{font-size:27px!important;font-stretch:74%!important;margin-top:1px}
    b{font-size:25px}
    .label{font-size:10px}
  }
</style>
