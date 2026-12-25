<script lang="ts">
  // Who, where, when, how long and for whom: the line under the lettering.
  import type { Info } from './titles';
  let {kind,year,minutes,info,facts:given,onfirst}:{onfirst?:()=>void;facts?:(string|number|undefined)[];kind:string;year?:number;minutes?:number;info?:Info}=$props();
  const short:Record<string,string>={'United States of America':'USA','United States':'USA','United Kingdom':'UK'};
  const counts=['','One','Two','Three','Four','Five','Six','Seven','Eight','Nine','Ten'];
  const time=(m:number)=>{
    const h=Math.floor(m/60),rest=m%60;
    return m<120?m+' minutes':h+' hours'+(rest?' '+rest+(rest===1?' minute':' minutes'):'');
  };
  const when=$derived.by(()=>{
    const ended=info?.facts?.ended?.slice(0,4), began=info?.facts?.released?.slice(0,4)??year;
    return kind==='tv'&&ended&&ended!==String(began)?began+' to '+ended:began?String(began):'';
  });
  const facts=$derived(given?given.filter(Boolean).map(String):[
    (info?.makers??[]).slice(0,2).join(' & '),
    [short[info?.facts?.country??'']??info?.facts?.country,when].filter(Boolean).join(', '),
    kind==='tv'?(info?.seasons?(counts[info.seasons]??info.seasons)+(info.seasons===1?' season':' seasons'):''):(info?.minutes||minutes)?time(info?.minutes||minutes||0):'',
    (kind==='tv'&&info?.facts?.network)||info?.facts?.studio||'',
  ].filter(Boolean));
  // Four facts share one line, or make two even pairs. Never three and a straggler.
  let row=$state<HTMLElement>(), pairs=$state(false);
  $effect(()=>{
    const el=row;void facts;
    if(!el)return;
    const fit=()=>{
      el.classList.remove('pairs');
      const [first,...rest]=el.children as HTMLCollectionOf<HTMLElement>;
      pairs=rest.length>1&&rest.some(x=>x.offsetTop>first.offsetTop+4);
      el.classList.toggle('pairs',pairs);
    };
    const watch=new ResizeObserver(fit);
    watch.observe(el);void document.fonts?.ready.then(fit);
    return ()=>watch.disconnect();
  });
</script>
<ul bind:this={row} class="fnbill" aria-label="Details" class:wait={!info&&!given}>{#each facts as f,n (f)}<li>{#if n===0&&onfirst}<button type="button" onclick={onfirst}>{f}</button>{:else}{f}{/if}</li>{:else}<li>&nbsp;</li>{/each}</ul>
<style>
  .fnbill button{all:unset;cursor:pointer;text-decoration:underline;text-decoration-thickness:2px;text-underline-offset:4px;text-decoration-color:var(--hot)}
  .fnbill button:hover{color:var(--hot)}.fnbill button:focus-visible{outline:2px solid var(--hot);outline-offset:4px}
  .fnbill:global(.pairs){display:grid;grid-template-columns:auto auto;justify-content:space-between}
  .fnbill:global(.pairs) li:nth-child(even){text-align:right}
  @media(max-width:619px){.wait{min-height:53px}}</style>
