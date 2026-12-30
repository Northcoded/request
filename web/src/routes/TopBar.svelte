<script lang="ts">
  import { onMount } from 'svelte';
  // The static shell can be visible before any click handler is attached.
  let interactive=$state(false);
  onMount(()=>{interactive=true});
  // The same menu on every screen, so audiobooks never feel like another app. On a phone it sits under the thumb.
  import { AudioLines, CassetteTape, Compass, Clapperboard, Download, Headphones, Heart, House, Search, Settings, Sparkles, Tv } from 'lucide-svelte';
  let {current,go,search,leave}:{current:string;go:(tab:string)=>void;search:()=>void;leave:(to:string)=>void}=$props();
  const tabs=[{name:'Home',icon:House},{name:'Movies',icon:Clapperboard},{name:'TV Shows',short:'TV',icon:Tv},{name:'Audiobooks',short:'Books',icon:Headphones},{name:'Video Store',short:'Store',icon:CassetteTape}];
</script>
<div class="fnbar" inert={!interactive} role="navigation" aria-label="Discovery">
  <button class="fnlogo" aria-label="Request" onclick={()=>go('Home')}><AudioLines/><span>Request</span></button>
  <div class="fntabs">{#each tabs as {name,short,icon:Icon} (name)}
    <button aria-label={name} aria-current={current===name?'page':undefined} onclick={()=>go(name)}><Icon aria-hidden="true"/><span data-short={short}><span>{name}</span></span>{#if current===name}<i class="fntabmark"></i>{/if}</button>
  {/each}</div>
  <div class="fntools">
    <button class="explore-link" aria-label="For you" title="For you" aria-current={current==='For you'?'page':undefined} onclick={()=>go('For you')}><Sparkles/><span>For you</span></button>
    <button class="explore-link" aria-label="Explore" title="Explore" aria-current={current==='Explore'?'page':undefined} onclick={()=>go('Explore')}><Compass/><span>Explore</span></button>
    <button aria-label="Search everything" onclick={search}><Search/></button>
    <button aria-label="My list" aria-current={current==='My list'?'page':undefined} onclick={()=>go('My list')}><Heart/></button>
    <button aria-label="Downloads" aria-current={current==='Downloads'?'page':undefined} onclick={()=>leave('Downloads')}><Download/></button>
    <button aria-label="Settings" aria-current={current==='Settings'?'page':undefined} onclick={()=>go('Settings')}><Settings/></button>
  </div>
</div>
