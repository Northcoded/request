<script lang="ts">
  // Who, where, when, how long and for whom: the line under the lettering.
  import type { Info } from './titles';
  let {kind,year,minutes,info}:{kind:string;year?:number;minutes?:number;info?:Info}=$props();
  const short:Record<string,string>={'United States of America':'USA','United Kingdom':'UK'};
  const counts=['','One','Two','Three','Four','Five','Six','Seven','Eight','Nine','Ten'];
  const time=(m:number)=>{
    const h=Math.floor(m/60),rest=m%60;
    return m<120?m+' minutes':h+' hours'+(rest?' '+rest+(rest===1?' minute':' minutes'):'');
  };
  const when=$derived.by(()=>{
    const ended=info?.facts?.ended?.slice(0,4), began=info?.facts?.released?.slice(0,4)??year;
    return kind==='tv'&&ended&&ended!==String(began)?began+' to '+ended:began?String(began):'';
  });
  const facts=$derived([
    (info?.makers??[]).slice(0,2).join(' & '),
    [short[info?.facts?.country??'']??info?.facts?.country,when].filter(Boolean).join(', '),
    kind==='tv'?(info?.seasons?(counts[info.seasons]??info.seasons)+(info.seasons===1?' season':' seasons'):''):(info?.minutes||minutes)?time(info?.minutes||minutes||0):'',
    (kind==='tv'&&info?.facts?.network)||info?.facts?.studio||'',
  ].filter(Boolean));
</script>
<ul class="fnbill" aria-label="Details" class:wait={!info}>{#each facts as f (f)}<li>{f}</li>{:else}<li>&nbsp;</li>{/each}</ul>
<style>@media(max-width:619px){.wait{min-height:53px}}</style>
