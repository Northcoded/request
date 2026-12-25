<script lang="ts">
  // Where a series stands. It takes the place that box office has on a film's page.
  import Stamp, { type Fact } from './Stamp.svelte';
  import type { Info } from './titles';
  let {info}:{info?:Info}=$props();
  const day=(d:string)=>new Date(d+'T12:00:00');
  const said=(d:string)=>{
    const away=Math.round((day(d).getTime()-new Date().setHours(12,0,0,0))/864e5);
    return away===0?'Today':away===1?'Tomorrow':away>1&&away<7?day(d).toLocaleDateString('en-CA',{weekday:'long'})
      :day(d).toLocaleDateString('en-CA',{month:'short',day:'numeric',...(day(d).getFullYear()!==new Date().getFullYear()?{year:'numeric'}:{})});
  };
  const stands=$derived.by(():{word:string;mood:'up'|'down'|'open'|'plain';facts:Fact[]}|undefined=>{
    const a=info?.facts?.airing;
    if(!a)return undefined;
    const run=[...(info?.seasons?[{label:info.seasons===1?'Season':'Seasons',value:String(info.seasons)}]:[]),...(info?.facts?.episodes?[{label:'Episodes',value:String(info.facts.episodes)}]:[])];
    if(a.state==='ended')return {word:'Complete',mood:'plain',facts:run};
    if(a.state==='cancelled')return {word:'Cancelled',mood:'down',facts:run};
    if(a.state==='between')return {word:'Between seasons',mood:'open',facts:[...run.slice(0,1),...(a.last?[{label:'Last aired',value:day(a.last).toLocaleDateString('en-CA',{month:'short',year:'numeric'}).replace('.','')}]:[])]};
    const next=a.next?[{label:a.episode===1?(a.season===1?'Starts':'Season '+a.season):'Next episode',value:said(a.next)}]:[];
    if(a.state==='coming'||a.episode===1&&a.season===1)return {word:'Coming soon',mood:'open',facts:next};
    if(a.episode===1)return {word:'Coming back',mood:'open',facts:[...next,...run.slice(1)]};
    return {word:'On the air',mood:'up',facts:[...next,...(a.of&&a.out!=null?[{label:'Out so far',value:a.out+' of '+a.of}]:[])]};
  });
</script>
{#if stands}<Stamp name="On television" label="On television" word={stands.word} mood={stands.mood} facts={stands.facts}/>{/if}
