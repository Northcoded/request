<script lang="ts">
  import {Play} from 'lucide-svelte';
  import {appFetch} from './session';
  import RequestPlayer from './RequestPlayer.svelte';
  import type {PlaybackInfo} from './playbackTimeline';
  let {href,label}:{href:string;label:string}=$props();
  let status=$state('checking'),attempt=$state(0);
  let info=$state<PlaybackInfo>(), playing=$state(false);
  $effect(()=>{
    const id=/[?&]id=([0-9a-f]{32})(?:&|$)/i.exec(href)?.[1];
    const revision=attempt;
    info=undefined;playing=false;
    if(!id)return;
    const stop=new AbortController();
    void fetch('/api/v1/playback/jellyfin/'+id,{signal:AbortSignal.any([stop.signal,AbortSignal.timeout(13000)])})
      .then(async r=>r.ok?await r.json() as PlaybackInfo:undefined)
      .then(value=>{if(!stop.signal.aborted)info=value}).catch(()=>{});
    return ()=>stop.abort();
  });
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
{#if info}
  <button class="fnaction" onclick={()=>playing=true}><Play size={16} fill="currentColor"/> Watch in Request</button>
  {#if playing}<RequestPlayer {info} fallback={href} shut={()=>playing=false}/>{/if}
{/if}
{#if status==='checking'}
  <button class="fnaction" disabled>Checking playback…</button>
{:else}
  <a class={info?"fnoutline":"fnaction"} {href} target="_blank" rel="noreferrer" title={status==='ready'?'Playback verified':'Open in Jellyfin'}><Play size={16} fill="currentColor"/> {status==='failed'?'Open in Jellyfin':label}</a>
  {#if status==='failed'}<button class="fnoutline" onclick={()=>attempt++}>Unverified · Retry</button>{/if}
{/if}
