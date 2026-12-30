<script lang="ts">
  import {genres,emptyFilters,describe,active,type Filters} from './filters';
  import {SlidersHorizontal} from 'lucide-svelte';
  import {untrack} from 'svelte';
  let {applied,apply}:{applied:Filters;apply:(f:Filters)=>void}=$props();
  let draft=$state(untrack(()=>structuredClone($state.snapshot(applied)))),open=$state(false);
  const now=new Date().getFullYear();
  function reset(){draft=emptyFilters();apply(emptyFilters());open=false}
  function toggle(g:string){draft.genres=draft.genres.includes(g)?draft.genres.filter(v=>v!==g):[...draft.genres,g]}
</script>
<div class="refine">
  <button class="trigger" aria-expanded={open} onclick={()=>{draft=$state.snapshot(applied);open=!open}}><SlidersHorizontal size={18}/> {active(applied)?describe(applied):'Build a mix'}</button>
  {#if active(applied)}<button class="trigger" onclick={reset}>Reset filters</button>{/if}
  {#if open}
    <form onsubmit={e=>{e.preventDefault();apply($state.snapshot(draft));open=false}}>
      <fieldset><legend>Match all selected genres · up to four</legend>
        {#each Object.keys(genres) as g}
          <button type="button" aria-pressed={draft.genres.includes(g)} disabled={draft.genres.length>=4&&!draft.genres.includes(g)} onclick={()=>toggle(g)}>{g}</button>
        {/each}
      </fieldset>
      <div class="choices">
        <label>Era<select bind:value={draft.decade} onchange={()=>draft.year=0}><option value={true}>Decade</option><option value={false}>Exact year</option></select></label>
        <label>Released<select bind:value={draft.year}><option value={0}>Any year</option>
          {#each Array.from({length:draft.decade?Math.floor(now/10)-188+1:now-1880+1},(_,i)=>draft.decade?Math.floor(now/10)*10-i*10:now-i) as year}
            <option value={year}>{year}{draft.decade?'s':''}</option>
          {/each}
        </select></label>
        <label>Time available<select bind:value={draft.minutes}>
          <option value={0}>Any length</option><option value={30}>30 minutes</option><option value={60}>One hour</option><option value={90}>90 minutes</option><option value={99}>Under 100 min</option><option value={120}>Two hours</option><option value={180}>One evening · 3h</option><option value={720}>Weekend · 12h</option>
        </select></label>
      </div>
      <label class="gems"><input type="checkbox" bind:checked={draft.gems}/> Hidden gems · 7+ on TMDB with 20–1,000 votes</label>
      <small>Time applies to a film, a TV episode or a whole audiobook. Unknown values are skipped. TV combines some genres.</small>
      <div class="actions"><button type="submit" disabled={!active(draft)}>Find matches</button><button type="button" onclick={reset}>Reset</button></div>
    </form>
  {/if}
</div>
<style>
  .refine{margin-top:10px}
  .refine button{display:inline-flex}
  .refine button,select{min-height:44px;font:650 15px var(--face);background:var(--bg);color:var(--ink);border:1px solid #fff5;padding:8px 12px;cursor:pointer;max-width:100%}
  .refine .trigger{color:var(--hot);border:none;padding-left:0;background:none}
  form{display:block;width:100%;color:inherit;padding:16px;border:1px solid #fff3;background:#0003}
  fieldset{border:0;padding:0;min-width:0;margin:0}
  legend{margin-bottom:10px}
  fieldset button{margin:0 6px 6px 0}
  .refine button[aria-pressed=true],.refine button[type=submit]{background:var(--hot);color:var(--bg)}
  .refine button:disabled{opacity:.5}
  .choices,.actions,.gems{display:flex;flex-wrap:wrap;gap:10px;margin-top:14px}
  label{display:grid;gap:6px;font-weight:650}
  .gems{flex-wrap:nowrap;align-items:center;min-height:44px}
  input{width:20px;min-width:20px;height:20px;accent-color:var(--hot)}
</style>
