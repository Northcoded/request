<script lang="ts">
  import {onMount} from 'svelte';
  import {currentChapter,visibleFacts,type PlaybackInfo} from './playbackTimeline';
  let {info, fallback, shut}:{info:PlaybackInfo;fallback:string;shut:()=>void}=$props();
  let dialog=$state<HTMLDialogElement>(), video=$state<HTMLVideoElement>();
  let detail=$state(false), credits=$state(false), trouble=$state(false), position=$state(0);
  let chapter=$derived(currentChapter(info.chapterStartsMs,position));
  let facts=$derived(visibleFacts(info.sceneFacts,position));
  onMount(()=>{dialog?.showModal();return ()=>video?.pause()});
  function toggle(){detail=!detail;if(!detail)credits=false}
  function keys(e:KeyboardEvent){
    if(e.key==='Info'||e.key==='ContextMenu'){
      e.preventDefault();toggle();
    }else if(e.key==='Escape'&&detail){
      e.preventDefault();toggle();
    }
  }
</script>
<dialog bind:this={dialog} aria-label={'Playing '+info.title} onclose={shut} onkeydown={keys}
  oncancel={e=>{if(detail){e.preventDefault();toggle()}}}>
  <header><strong>{info.title}</strong><div class="buttons">
    <button aria-expanded={detail} onclick={toggle}>Behind the Scene</button>
    <button onclick={()=>dialog?.close()}>Close player</button>
  </div></header>
  <div class="stage">
    <!-- Caption selection will be supplied by playback negotiation in the next phase. -->
    <!-- svelte-ignore a11y_media_has_caption -->
    <video bind:this={video} src={info.mediaPath} controls autoplay playsinline preload="metadata"
      ontimeupdate={()=>position=(video?.currentTime??0)*1000} onseeking={()=>position=(video?.currentTime??0)*1000}
      onerror={()=>trouble=true}></video>
    {#if detail}
      <aside aria-label="Behind the Scene">
        <h2>Behind the Scene</h2>
        {#if chapter!==null}<p class="chapter">Chapter {chapter}</p>{/if}
        {#each facts as fact}<p>{fact.label}<small>{fact.source}</small></p>{:else}
          <p>Scene-specific information isn’t available for this moment yet.</p>
        {/each}
        {#if info.credits.length}
          <button aria-expanded={credits} onclick={()=>credits=!credits}>{credits?'Hide':'Show'} title credits</button>
          {#if credits}
            <h3>Credited cast and crew</h3><small>Not confirmed to be in this scene · Jellyfin credits</small>
            <ul>{#each info.credits as person}<li><b>{person.name}</b> <small>{person.type}</small></li>{/each}</ul>
          {/if}
        {/if}
        <button onclick={toggle}>Return to video</button>
      </aside>
    {/if}
  </div>
  {#if trouble}<p role="alert">This copy could not play directly on this device. Open it in Jellyfin for transcoding and other playback options.</p>{/if}
  <footer><a href={fallback} target="_blank" rel="noreferrer">Open in Jellyfin</a><span>Direct playback preview</span></footer>
</dialog>
<style>
  dialog{box-sizing:border-box;position:fixed;inset:0;width:100%;height:100%;max-width:none;max-height:none;border:0;margin:0;padding:clamp(12px,2vw,28px);background:#110e0c;color:#f4ede5;overflow:auto}
  dialog::backdrop{background:#000}
  header,footer{display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap}
  header{margin-bottom:12px}header strong{font-size:clamp(18px,2vw,28px)}
  .buttons{display:flex;gap:10px;flex-wrap:wrap}
  button,a{background:#29231f;color:#fff;border:1px solid #ffffff30;border-radius:6px;padding:12px 16px;min-height:44px;font:inherit;text-decoration:none;box-sizing:border-box;cursor:pointer}
  button:focus-visible,a:focus-visible{outline:3px solid #fff;outline-offset:3px}
  .stage{position:relative;background:black;display:grid;grid-template-columns:minmax(0,1fr);align-items:start}
  video{width:100%;max-height:calc(100dvh - 180px);display:block}
  aside{position:absolute;right:12px;top:12px;width:min(390px,90%);box-sizing:border-box;padding:20px;background:#201a16f5;border:1px solid #ffffff30;border-radius:10px;max-height:80%;overflow:auto;z-index:2}
  h2{margin:0;font-size:22px} h3{font-size:16px}p{line-height:1.5} small{display:block;opacity:.75;font-size:13px}
  ul{list-style:none;padding:0}li{padding:8px 0;border-bottom:1px solid #ffffff20}
  footer{margin-top:12px;font-size:14px;color:#c2b9af}
  .chapter{color:#f5a477;font-weight:700}
  @media(max-width:600px){aside{position:static;width:100%;max-height:45vh}video{max-height:50vh}}
</style>
