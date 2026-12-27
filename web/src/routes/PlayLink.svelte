<script lang="ts">
  import {Play} from 'lucide-svelte';
  import {appFetch} from './session';
  let {href,label}:{href:string;label:string}=$props();
  let status=$state('checking'),attempt=$state(0);
  $effect(()=>{
    const id=/[?&]id=([0-9a-f]{32})(?:&|$)/i.exec(href)?.[1],revision=attempt;
    if(!id){status='unknown';return}
    status='checking';
    const stop=new AbortController();
    void appFetch('/api/v1/cinema/playable/'+id,{signal:AbortSignal.any([stop.signal,AbortSignal.timeout(6500)])})
      .then(async r=>r.ok&&(await r.json()).verified).catch(()=>false)
      .then(ok=>{if(!stop.signal.aborted)status=ok?'ready':'failed'});
    return ()=>stop.abort();
  });
</script>
{#if status==='checking'}
  <button class="fnaction" disabled>Checking playback…</button>
{:else}
  <a class="fnaction" {href} target="_blank" rel="noreferrer" title={status==='ready'?'Playback verified':'Open in Jellyfin'}><Play size={16} fill="currentColor"/> {status==='failed'?'Open in Jellyfin':label}</a>
  {#if status==='failed'}<button class="fnoutline" onclick={()=>attempt++}>Unverified · Retry</button>{/if}
{/if}
