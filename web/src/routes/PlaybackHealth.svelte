<script lang="ts">
  import {onMount} from 'svelte';
  import {appFetch} from './session';
  type Health={linked:number;issues:[string,string,number|null,number|null][]};
  let status=$state.raw<Health>(),busy=$state(false),failed=$state(false);
  async function refresh(){
    if(busy)return;
    busy=true;
    try{
      const response=await appFetch('/api/v1/cinema/playback-health',{signal:AbortSignal.timeout(10000)});
      if(!response.ok)throw Error();
      status=await response.json();failed=false;
    }catch{failed=true}finally{busy=false}
  }
  onMount(()=>{void refresh()});
</script>
<section aria-label="Playback health">
  <h2>Playback health</h2>
  <p aria-live="polite">{failed?'Couldn’t refresh playback health.':busy?'Checking playback records…':status?status.linked+' linked in Jellyfin · '+status.issues.length+' need attention':''}</p>
  {#if status?.issues.length}
    <ul>{#each status.issues as [title,state,season,episode]}
      <li><strong>{title} {season?'S'+season:''}{episode?' E'+episode:''}</strong><span>{state}</span></li>
    {/each}</ul>
  {:else if status&&!failed}<p>No known stream problems or missing episodes.</p>{/if}
  <button class="fnoutline" onclick={refresh} disabled={busy}>Refresh playback health</button>
</section>
<style>
  section{margin:2rem 0}ul{max-height:20rem;overflow:auto;padding:0}
  li{display:flex;flex-wrap:wrap;justify-content:space-between;gap:.5rem;padding:.8rem 0;border-bottom:1px solid #fff3}
  span{color:#ffb580}p{margin:.8rem 0}
</style>
