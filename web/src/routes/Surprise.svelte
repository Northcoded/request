<script lang="ts" generics="T extends Shown & {minutes?:number;genres?:string[];genreIds?:number[]}">
  import {Shuffle} from 'lucide-svelte';
  import {tags} from './daily';
  import type {Shown} from './Shelf.svelte';
  let {items,open}:{items:T[];open:(item:T)=>void}=$props();
  let mood=$state(''),limit=$state(0),last=$state('');
  const options=$derived(items.filter(i=>(!limit||i.minutes&&i.minutes<=limit)&&(!mood||tags(i).some(t=>mood.split(',').includes(t)))));
  function pick(){
    const rest=options.filter(i=>i.id!==last);
    const pool=rest.length?rest:options;
    const item=pool[Math.floor(Math.random()*pool.length)];
    if(item){last=item.id;open(item)}
  }
</script>
{#if items.length}
  <div class="surprise">
    <button class="fnaction" disabled={!options.length} onclick={pick}><Shuffle size={19}/>Surprise me</button>
    <select aria-label="Mood" bind:value={mood}>
      <option value="">Any mood</option><option value="35,10751,16">Lighthearted</option>
      <option value="53,9648,80">Suspenseful</option><option value="27">Scary</option>
      <option value="10749">Romantic</option><option value="28,12,10759">Adventurous</option>
      <option value="14,878,10765">Otherworldly</option>
    </select>
    <select aria-label="Maximum runtime" bind:value={limit}>
      <option value={0}>Any length</option>
      {#each [30,60,90,120,180] as minutes}<option value={minutes}>Up to {minutes} min</option>{/each}
    </select>
    <span aria-live="polite">{options.length?options.length+' ready now':'No matches. Try another mood or length.'}</span>
  </div>
{/if}
<style>
  .surprise{margin:1rem var(--pad,3vw) 2rem;display:flex;flex-wrap:wrap;align-items:center;gap:.6rem}
  select{min-height:46px;color:inherit;font:inherit;padding:0 .7rem;border:1px solid #fff6;background:#181410}
  span{opacity:.78;font-size:.9rem}
  @media(max-width:540px){select{flex:1;min-width:0;font-size:16px}button{width:100%;justify-content:center}span{width:100%}}
</style>
