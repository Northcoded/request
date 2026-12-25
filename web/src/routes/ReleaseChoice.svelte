<script lang="ts" module>
  export type Choice = {
    name:string; source:string; quality:string; size:number;
    seeders:number|null; matched:string; cached:boolean; checked:boolean; via?:string; wait?:boolean;
  };
</script>
<script lang="ts">
  import { called } from './Picture.svelte';
  let {choice=undefined,next=undefined,notes=[],replaceable=false,busy=false,ontry}:
    {choice?:Choice;next?:Choice;notes?:string[];replaceable?:boolean;busy?:boolean;ontry:()=>void}=$props();
  let sure=$state(false);
  const gb=(n:number)=>n>0?(n/1e9).toFixed(1)+' GB':'';
  const facts=(c:Choice)=>[called(c.quality)??c.quality,gb(c.size),c.via==='usenet'?'Usenet':c.wait?'':c.cached?'cached':'not cached'].filter(Boolean).join(' · ');
</script>
{#if choice||next||replaceable||notes.length}
  <div class="why">
    {#if choice?.name}
      <p><b>{facts(choice)}</b> · {choice.source}</p>
      <details>
        <summary>Why this copy</summary>
        <ul>
          <li>Matched by {choice.matched.replace(/^[A-Z](?=[a-z])/,c=>c.toLowerCase())}</li>
          <li>{choice.via==='usenet'?'TorBox downloads it from Usenet first. Its files are checked before it reaches Jellyfin':choice.checked?choice.matched.includes('season')?'File list checked: the season’s episodes, no programs':'File list checked: one full-length video, no programs':'File list wasn’t available before it was added'}</li>
          {#if choice.seeders!=null}<li>{choice.seeders} {choice.seeders===1?'person was':'people were'} sharing it</li>{/if}
          {#if choice.wait}<li>TorBox didn’t have it, so it downloads it first</li>{/if}
          <li class="name">{choice.name}</li>
        </ul>
      </details>
    {/if}
    {#each notes as note}<p>{note}</p>{/each}
    {#if next}
      <p>Next best: <b>{facts(next)}</b> · {next.source}{next.wait?'. TorBox has to download it first.':''}</p>
      <button class="fnoutline" disabled={busy} onclick={ontry}>Try next best</button>
    {:else if replaceable}
      {#if sure}
        <p>Request will replace this copy and won’t pick it again.</p>
        <button class="fnoutline" disabled={busy} onclick={()=>{sure=false;ontry()}}>Replace it</button>
        <button class="fnoutline" onclick={()=>sure=false}>Keep it</button>
      {:else}
        <button class="fnoutline" disabled={busy} onclick={()=>sure=true}>Bad copy?</button>
      {/if}
    {/if}
  </div>
{/if}
<style>
  .why{display:block;margin-top:.8rem;max-width:36rem;font-size:.92rem;overflow-wrap:anywhere}
  .why p{margin:.35rem 0;font-size:inherit}
  summary{cursor:pointer;padding:.35rem 0}
  ul{margin:.2rem 0 .6rem;padding-left:1.1rem}
  .name{opacity:.8}
  .why button{margin:.3rem .4rem .3rem 0}
</style>
