<script lang="ts">
  // Five stars over a cover. Picking some closes it.
  import {X} from 'lucide-svelte';
  import MovieStars from './MovieStars.svelte';
  import {quick} from './quick.svelte';
  import {keyOf} from './foryou.svelte';
  const W=272;
  let panel=$state<HTMLElement>(), tall=$state(150);
  const place=$derived.by(()=>{
    const r=quick.at;
    if(!r)return '';
    const left=Math.max(10,Math.min(innerWidth-W-10,r.left+r.width/2-W/2)), top=Math.max(10,Math.min(innerHeight-tall-(innerWidth<760?92:10),r.top+Math.min(r.height,innerHeight)*.5-tall/2));
    return `left:${left}px;top:${top}px;width:${W}px`;
  });
  $effect(()=>{if(quick.item&&panel)(panel.querySelector<HTMLElement>('.stars [aria-pressed=true]')??panel.querySelector<HTMLElement>('.stars button'))?.focus({preventScroll:true})});
  // It belongs to a cover, so it goes when that moves.
  const moved=()=>{if(quick.item)quick.close()};
</script>
<svelte:window onscroll={moved} onresize={moved}
  onkeydowncapture={e=>{if(quick.item&&e.key==='Escape'){e.preventDefault();e.stopImmediatePropagation();quick.close(true)}}}
  onpointerdowncapture={e=>{if(quick.item&&!panel?.contains(e.target as Node))quick.close()}}/>
{#if quick.item}{@const i=quick.item}<div class="quick" bind:this={panel} bind:clientHeight={tall} style={place} role="dialog" aria-label={'Rate '+i.title}>
  <div class="top"><strong>{i.title}</strong><button type="button" aria-label="Close" onclick={()=>quick.close(true)}><X size={19}/></button></div>
  {#key keyOf(i)}<MovieStars item={i} after={()=>setTimeout(()=>{if(quick.item===i)quick.close(true)},420)}/>{/key}
</div>{/if}
<style>
  .quick{position:fixed;z-index:90;box-sizing:border-box;padding:12px 14px 8px;background:var(--bg);color:var(--ink);border:2px solid var(--hot);box-shadow:0 16px 50px #000c;animation:pop .14s ease-out}
  @keyframes pop{from{opacity:0;scale:.94}}
  .top{display:flex;gap:10px;align-items:start;justify-content:space-between}
  strong{font-size:17px;line-height:1.15;font-weight:800;display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
  .top button{all:unset;display:grid;place-items:center;flex:none;width:44px;height:44px;margin:-12px -14px -8px 0;cursor:pointer}
  .top button:focus-visible{outline:2px solid var(--hot);outline-offset:-4px}
  .quick :global(.rating){margin-top:4px}
  @media(prefers-reduced-motion:reduce){.quick{animation:none}}
</style>
