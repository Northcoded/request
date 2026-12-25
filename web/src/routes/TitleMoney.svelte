<script lang="ts">
  // One stamp: the verdict, then what the film earned and what it cost.
  import Stamp from './Stamp.svelte';
  import type { Info, Scores } from './titles';
  let {info,scores}:{info?:Info;scores?:Scores}=$props();
  const cost=$derived(info?.facts?.budget??0);
  const took=$derived(info?.facts?.takings||Number((scores?.box_office??'').replace(/[^\d]/g,''))||0);
  const early=$derived.by(()=>{const d=info?.facts?.released;return !!d&&Date.now()-new Date(d+'T12:00:00').getTime()<60*864e5});
  // Cinemas keep about half of every ticket, so a film needs roughly twice its budget to pay for itself.
  const verdict=$derived.by(()=>{
    if(!cost||!took)return undefined;
    const times=took/cost;
    return times>=5?{word:'Smash hit',mood:'up'}:times>=2?{word:'Hit',mood:'up'}
      :early?{word:'In theatres',mood:'open'}:times>=1?{word:'Fell short',mood:'down'}:{word:'Flop',mood:'down'};
  });
  const money=(n:number)=>new Intl.NumberFormat('en-US',{style:'currency',currency:'USD',notation:'compact',maximumFractionDigits:n<1e7||n>=1e9?1:0}).format(n);
  const today=new Date(Date.now()-new Date().getTimezoneOffset()*60000).toISOString().slice(0,10);
  const opens=$derived(info?.facts?.released&&info.facts.released>today?new Date(info.facts.released+'T12:00:00').toLocaleDateString('en-CA',{month:'long',day:'numeric',year:'numeric'}):'');
</script>
{#if opens}<p class="opens">Opens {opens}</p>{/if}
{#if verdict}
  <Stamp name="Box office" label="Box office" word={verdict.word} mood={verdict.mood as 'up'|'down'|'open'} facts={[{label:early?'So far':'Earned',value:money(took)},{label:'Cost',value:money(cost)}]}/>
{:else if cost||took}<p class="opens">{cost?money(cost)+' to make':money(took)+' earned'}</p>{/if}
<style>
  .opens{margin:12px 0 0!important;font-size:15px!important;font-weight:700}
</style>
