<script lang="ts">
  // The star in a cover's corner. It carries the rating once there is one. The cover itself takes the tap.
  import {Star} from 'lucide-svelte';
  import {forYou,keyOf,type Rateable} from './foryou.svelte';
  import {rateable} from './quick.svelte';
  let {item}:{item:{id:string;kind:string;title:string;tmdb?:string}}=$props();
  const can=$derived(rateable(item)), halves=$derived(can?forYou.scores.get(keyOf(item as unknown as Rateable))??0:0);
</script>
{#if can}<i class="qr" class:rated={halves>0} aria-hidden="true" title="Rate or hide"><span><Star size={17} strokeWidth={2.4} fill={halves?'currentColor':'none'}/>{#if halves}{halves/2}{/if}</span></i>{/if}
<style>
  /* The corner is big enough for a thumb, and the star in it isn't. */
  .qr{position:absolute;top:0;right:0;z-index:3;display:flex;justify-content:flex-end;align-items:flex-start;width:52px;height:52px;cursor:pointer;font-style:normal;transition:opacity .15s}
  .qr span{display:flex;align-items:center;gap:4px;padding:6px 7px;background:#0d0a08c4;color:#f6f3ec;font:900 16px/1 var(--face);font-stretch:78%;font-variant-numeric:lining-nums}
  .qr.rated span{color:var(--hot)}
  .qr:hover span{background:var(--hot);color:var(--bg)}
  @media(hover:hover) and (pointer:fine){
    .qr:not(.rated){opacity:0}
    :global(.fntile:is(:hover,:focus-visible)) .qr{opacity:1}
  }
</style>
