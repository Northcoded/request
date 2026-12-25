<script lang="ts">
  // The same bar on every screen, so audiobooks never feel like another app.
  import { AudioLines, Download, Heart, Library, Search, Settings } from 'lucide-svelte';
  let {current,go,search,leave}:{current:string;go:(tab:string)=>void;search:()=>void;leave:(to:string)=>void}=$props();
  const tabs=['Home','Movies','TV Shows','Audiobooks','Video Store'];
</script>
<div class="fnbar" role="navigation" aria-label="Discovery">
  <button class="fnlogo" onclick={()=>go('Home')}><AudioLines/>Request</button>
  <div class="fntabs">{#each tabs as t (t)}
    <button aria-current={current===t?'page':undefined} onclick={()=>go(t)}>{t}{#if current===t}<i class="fntabmark"></i>{/if}</button>
  {/each}</div>
  <div class="fntools">
    <button aria-label="Search everything" onclick={search}><Search/></button>
    <button aria-label="My list" aria-current={current==='My list'?'page':undefined} onclick={()=>go('My list')}><Heart/></button>
    <button aria-label="Audiobook library" onclick={()=>leave('Library')}><Library/></button>
    <button aria-label="Downloads" aria-current={current==='Downloads'?'page':undefined} onclick={()=>leave('Downloads')}><Download/></button>
    <button aria-label="Settings" aria-current={current==='Settings'?'page':undefined} onclick={()=>go('Settings')}><Settings/></button>
  </div>
</div>
