<script lang="ts">
  // One video after another over the whole screen.
  import { SkipForward, X } from 'lucide-svelte';
  let {show,playing=$bindable(-1),finished}:{show:{name:string;url:string}[];/** -1 is nothing. */playing?:number;/** This one was watched to the end, or nearly. */finished?:(n:number)=>void}=$props();
  let video=$state<HTMLVideoElement>(), stage=$state<HTMLElement>(), broken=$state(false);
  const now=$derived(show[playing]);
  $effect(()=>{void stage?.requestFullscreen?.().catch(()=>{});video?.focus()});
  $effect(()=>{if(now&&video){broken=false;video.src=now.url;void video.play().catch(()=>{})}});
  const seen=()=>{if(video&&video.duration>0&&video.currentTime>video.duration*.9)finished?.(playing)};
  function end(){seen();playing=-1;if(document.fullscreenElement)void document.exitFullscreen().catch(()=>{})}
  function next(){seen();if(playing+1<show.length)playing++;else end()}
  // One that can't play is passed by, but the only one says so.
  const fail=()=>{if(show.length>1)next();else broken=true};
</script>
<svelte:window onkeydown={e=>{if(e.key==='Escape')end()}}/>
<div class="stage" bind:this={stage} role="dialog" aria-modal="true" aria-label="The show">
  <!-- svelte-ignore a11y_media_has_caption -->
  <video bind:this={video} controls autoplay playsinline onended={next} onerror={fail}></video>
  <div class="bar"><strong>{broken?'The Archive couldn’t play this. Try again in a while.':now?.name}</strong>{#if show.length>1}<button class="fnoutline" onclick={next}><SkipForward size={16}/> {playing+1<show.length?'Skip':'Finish'}</button>{/if}<button class="fnoutline" aria-label="Stop the show" onclick={end}><X size={18}/></button></div>
</div>
<style>
  .stage{position:fixed;inset:0;z-index:90;display:grid;grid-template-rows:1fr auto;background:#000;color:#fff}
  .stage video{width:100%;height:100%;min-height:0;object-fit:contain}
  .bar{display:flex;align-items:center;gap:10px;padding:10px max(16px,env(safe-area-inset-right)) max(12px,env(safe-area-inset-bottom)) max(16px,env(safe-area-inset-left))}
  .bar strong{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
</style>
