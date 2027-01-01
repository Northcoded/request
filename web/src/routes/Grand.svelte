<script lang="ts">
  // A title as a wide card: its picture, its own lettering and one line. While it is on its way, its disc spins in front.
  import Playback from './Playback.svelte';
  import QuickStar from './QuickStar.svelte';
  import {keyed,tapped} from './quick.svelte';
  import Disc from './Disc.svelte';
  import TitleName from './TitleName.svelte';
  import {cardSources} from './shelfWindow';
  import { arrive } from './motion';
  import { canDetail, follow, infoAt } from './titles';
  import type { Shown } from './Shelf.svelte';
  let {item:i,line,age,open,near,away}:{item:Shown;line:string;age?:number;open:()=>void;near:()=>void;away:()=>void}=$props();
  let ask=$state(false), wide=$state<string>();
  const paper=$derived(i.kind==='book'), src=$derived(i.backdrop||wide||i.poster), part=$derived(i.share??(i.book?.finished?0:i.book?.progress)??0);
  // What is on its way often comes with a poster only.
  const bare=$derived(i.backdrop||!canDetail(i)?undefined:infoAt(i));
  $effect(()=>{
    const at=bare;
    wide=undefined;
    return at?follow(at,v=>wide=v.card?.backdrop??undefined):undefined;
  });
</script>
<button class="fntile grand" class:paper data-id={i.id} onclick={e=>tapped(e,i,open)} onkeydown={e=>keyed(e,i)} onpointerenter={near} onpointerleave={away} onfocus={near}>
  <span class="fnart">
    {#if src}{#key src}<img use:arrive class:haze={paper||src===i.poster} srcset={cardSources(src)} sizes="(max-width: 700px) 100vw, 52vw" {src} decoding="async" alt="" loading="lazy" referrerpolicy="no-referrer" onload={()=>ask=true} onerror={e=>{ask=true;e.currentTarget.setAttribute('hidden','')}}/>{/key}{/if}
    {#if i.poster&&(paper||src===i.poster)}<img class="cover" src={i.poster} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/if}
    {#if i.going}<span class="tray"><Disc kind={i.kind} tmdb={i.tmdb} poster={i.poster} share={i.share}/></span>{/if}
    <span class="said"><TitleName small title={i.title} kind={i.kind} tmdb={i.tmdb} ask={ask||!src}/><span class="sub">{line}</span></span>
    {#if age&&!i.going}<b class="fnage" title="Common Sense Media: age {age} and up">{age}+</b>{/if}
    {#if i.going}<span class="fnprogress" class:busy={i.going&&!part} style:width={part?part*100+'%':null}></span>{:else}<Playback done={i.book?.finished||i.watched} progress={i.book?.progress??i.progress} book={paper}/><QuickStar item={i}/>{/if}
  </span>
</button>
<style>
  .fntile.grand .fnart{opacity:1;white-space:normal;font-size:inherit;display:flex;align-items:flex-end;justify-content:flex-start;text-align:left;margin:0;aspect-ratio:auto;height:var(--tall);isolation:isolate}
  .fnart>img{z-index:-2;object-position:50% 26%}
  .fnart:before{content:"";position:absolute;inset:0;z-index:-1;background:linear-gradient(0deg,oklch(var(--dim)/.8),oklch(var(--dim)/.44) 40%,oklch(var(--dim)/0) 80%),linear-gradient(90deg,oklch(var(--dim)/.6),oklch(var(--dim)/0) 62%)}
  .haze{filter:blur(26px) saturate(1.2) brightness(.62);scale:1.25}
  .fnart>.cover{inset:auto;right:clamp(16px,2vw,34px);top:9%;width:auto;height:82%;max-width:42%;object-fit:contain;object-position:100% 50%;z-index:0;filter:drop-shadow(0 12px 22px #000a)}
  .said{display:grid;gap:9px;width:min(66%,480px);min-width:0;padding:0 0 clamp(14px,1.4vw,24px) clamp(14px,1.4vw,26px);--k:clamp(118px,11.5vw,205px)}
  .paper .said{width:58%}
  .said :global(.fncall){position:relative;display:block;margin:0;overflow:visible;white-space:normal;outline:0}
  .said :global(.fncall span){display:block;font:900 clamp(23px,2.3vw,42px)/.94 var(--face);font-stretch:112%;letter-spacing:-.03em;text-transform:uppercase;text-wrap:balance;transition:opacity .35s ease}
  .said :global(.fncall.long span){font-size:clamp(18px,1.75vw,32px)}
  .said :global(.fncall:is(.waiting,.lettered) span){opacity:0;position:absolute;inset:auto 0 0}
  .said :global(.fnletters){width:min(100%,var(--k)*sqrt(var(--r)),var(--tall)*.46*var(--r))}
  .sub{font-size:clamp(14px,1.05vw,17px);font-weight:600;line-height:1.3;text-wrap:balance}
  .sub:empty{display:none}
  .fnage{left:auto;right:0}
  .tray{position:absolute;right:clamp(12px,3vw,60px);top:50%;translate:0 -50%;height:78%;aspect-ratio:1;pointer-events:none}
  .busy{width:34%;animation:along 1.5s ease-in-out infinite}
  @keyframes along{from{translate:-110%}to{translate:310%}}
  @media(max-width:619px){.said{--k:clamp(112px,33vw,150px)}}
  @media(prefers-reduced-motion:reduce){.busy{animation:none;width:100%;opacity:.5}}
</style>
