<script lang="ts">
  import {Star} from 'lucide-svelte';
  import {forYou,keyOf,type Rateable} from './foryou.svelte';
  import {genres as ids} from './filters';
  let {item,genres=[],after}:{item:Rateable;genres?:string[];after?:()=>void}=$props();
  const current=$derived(forYou.scores.get(keyOf(item))??0);
  let preview=$state(0),failed=$state(false);
  async function save(n:number){
    preview=0;
    const genreIds=item.genreIds?.length?item.genreIds:(genres??[]).map(g=>ids[g]).filter(Boolean);
    failed=!await forYou.rate({...item,genreIds},n);
    if(!failed)after?.();
  }
</script>
<div class="rating">
  <div class="label">{forYou.name} rating <strong aria-live="polite">{forYou.saving?'Saving…':preview||current?(preview||current)/2+' / 5':'Unrated'}</strong></div>
  <div class="controls">
    <div class="stars" role="group" aria-label="Rate this {item.kind}">
      {#each [1,2,3,4,5,6,7,8,9,10] as n}
        <button type="button" aria-label={n/2+(n===2?' star':' stars')} aria-pressed={current===n}
          disabled={forYou.saving||forYou.switching} onpointerenter={e=>{if(e.pointerType==='mouse')preview=n}} onpointerleave={()=>preview=0}
          onclick={()=>save(n)} class:right={n%2===0} class:lit={n<=(preview||current)}>
          <Star size={34} strokeWidth={1.6} fill={n<=(preview||current)?'currentColor':'none'}/>
        </button>
      {/each}
    </div>
    {#if current}<button type="button" class="clear" disabled={forYou.saving||forYou.switching} onclick={()=>save(0)}>Clear rating</button>{/if}
  </div>
  {#if failed}<small role="alert">Couldn’t save your rating. Try again.</small>{/if}
</div>
<style>
  .rating{margin-top:14px;align-self:flex-start;max-width:100%}
  .label,.controls,.stars{display:flex;align-items:center}
  .label{gap:12px;font:700 14px var(--face)}
  strong,.lit{color:var(--hot)}
  .controls{flex-wrap:wrap;gap:0 12px}
  button{display:flex;align-items:center;justify-content:flex-end;background:transparent;border:0;padding:0;height:44px;color:inherit;cursor:pointer}
  /* Two buttons share one star, and each shows its own half of it. */
  .stars button{position:relative;width:21px;min-width:0;overflow:hidden}
  .stars button :global(svg){position:absolute;top:5px;left:4px;width:34px!important;height:34px!important;margin:0!important;max-width:none}
  .stars .right :global(svg){left:-17px}
  .clear{font:700 14px var(--face);text-decoration:underline;text-underline-offset:4px}
  button:focus-visible{outline:2px solid var(--hot);outline-offset:-2px}
</style>
