<script lang="ts">
  import { Play } from 'lucide-svelte';
  let {trailer,title}:{trailer:{key:string;name:string|null};title:string}=$props();
  let box=$state<HTMLDialogElement>(), playing=$state(false);
  function show(){playing=true;box?.showModal()}
</script>
<button class="fnoutline" onclick={show}><Play size={16}/> Trailer</button>
<dialog bind:this={box} aria-label={'Trailer for '+title} onclose={()=>playing=false} onclick={e=>{if(e.target===box)box?.close()}}>
  {#if playing}
    <iframe title={trailer.name??'Trailer for '+title} src={'https://www.youtube-nocookie.com/embed/'+trailer.key+'?autoplay=1&rel=0'}
      allow="autoplay; encrypted-media; fullscreen; picture-in-picture" referrerpolicy="strict-origin-when-cross-origin" allowfullscreen></iframe>
  {/if}
  <div><a href={'https://www.youtube.com/watch?v='+trailer.key} target="_blank" rel="noreferrer">Open on YouTube</a>
    <button onclick={()=>box?.close()}>Close</button></div>
</dialog>
<style>
  /* In the middle, just as tall as the film. Other panels in Request slide in from the side. */
  dialog{width:min(94vw,1280px,calc((100dvh - 110px)*16/9));height:fit-content;max-width:none;margin:auto;overflow-wrap:normal;padding:0;border:0;border-radius:0;background:#0b0b0e;color:#fff7e8;overflow:hidden}
  dialog[open]{animation:lift .25s ease-out}
  @keyframes lift{from{opacity:0;transform:translateY(14px)}}
  dialog::backdrop{background:#000d}
  iframe{display:block;width:100%;aspect-ratio:16/9;border:0}
  dialog div{display:flex;justify-content:space-between;padding:6px 10px}
</style>
