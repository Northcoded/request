<script lang="ts" generics="T extends {key:string;title:string}">
  // The titles a tab opens with, side by side. A thumb slides them, a mouse has arrows. Nothing moves by itself.
  import { onMount, type Snippet } from 'svelte';
  import { ChevronLeft, ChevronRight } from 'lucide-svelte';
  let {items,at=$bindable(0),slide}:{items:T[];at?:number;slide:Snippet<[T,number]>}=$props();
  let row=$state<HTMLElement>();
  const place=()=>row?Math.min(items.length-1,Math.max(0,Math.round(row.scrollLeft/Math.max(1,row.clientWidth)))):0;
  function slid(){const n=place();if(n!==at)at=n}
  function go(n:number){
    const calm=matchMedia('(prefers-reduced-motion:reduce)').matches;
    row?.scrollTo({left:((n+items.length)%items.length)*row.clientWidth,behavior:calm?'instant':'smooth'});
  }
  onMount(()=>{
    if(at)row?.scrollTo({left:at*row.clientWidth,behavior:'instant'});
    if(!row)return;
    // Turning the phone keeps the same title in front.
    let wide=row.clientWidth;
    const watch=new ResizeObserver(()=>{
      if(!row||row.clientWidth===wide)return;
      wide=row.clientWidth;row.scrollTo({left:at*wide,behavior:'instant'});
    });
    watch.observe(row);
    return ()=>watch.disconnect();
  });
</script>
<div class="deck" role="region" aria-label="Spotlight">
  <div class="slides" bind:this={row} onscroll={slid}>
    {#each items as item,n (item.key)}{@render slide(item,n)}{/each}
  </div>
  {#if items.length>1}
    <div class="pips">
      <button class="turn" aria-label="Previous spotlight" onclick={()=>go(at-1)}><ChevronLeft/></button>
      {#each items as item,n (item.key)}<button class="pip" aria-label={'Show '+(n+1)+' of '+items.length} aria-current={n===at} onclick={()=>go(n)}></button>{/each}
      <button class="turn" aria-label="Next spotlight" onclick={()=>go(at+1)}><ChevronRight/></button>
    </div>
  {/if}
</div>
<style>
  .deck{position:relative;margin-bottom:clamp(22px,2.6vw,44px)}
  .slides{position:relative;display:flex;overflow:auto hidden;overscroll-behavior-x:contain;scroll-snap-type:x mandatory;scrollbar-width:none}
  .slides::-webkit-scrollbar{display:none}
  .slides>:global(.fnhero){flex:0 0 100%;box-sizing:border-box;min-width:0;margin:0!important;scroll-snap-align:start;scroll-snap-stop:always}
  .pips{position:absolute;z-index:1;right:calc(var(--pad) - 9px);bottom:clamp(20px,3.6vh,42px);display:flex;align-items:center}
  .pips .pip{width:24px;height:32px;padding:0;transition:none}
  .pip:before{content:"";width:9px;height:9px;background:var(--ink);opacity:.5;transition:width .28s cubic-bezier(.2,.8,.2,1),background-color .28s,opacity .28s}
  .pip:hover:before{opacity:1}
  .pip[aria-current=true]{width:46px}
  .pip[aria-current=true]:before{width:34px;background:var(--hot);opacity:1}
  .turn{width:44px;height:44px;padding:0!important}
  .turn :global(svg){width:28px;height:28px}
  @media(max-width:860px){
    .pips{left:0;right:0;bottom:2px;justify-content:center}
    .pips .pip{height:24px;width:18px}.pip:before{width:7px;height:7px}
    .pip[aria-current=true]{width:34px}.pip[aria-current=true]:before{width:24px}
  }
  @media(max-width:860px),(hover:none){.turn{display:none!important}}
  @media(prefers-reduced-motion:reduce){.pip:before{transition:none}}
</style>
