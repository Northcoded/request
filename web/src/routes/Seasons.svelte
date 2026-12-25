<script lang="ts">
  import type { Season } from './titles';
  // One season at a time, because each finished season is requested and cleared on its own.
  let {seasons,chosen=$bindable(),ready}:{seasons:Season[];chosen:number;ready:number[]}=$props();
  const about=(s:Season)=>[s.episodes?s.episodes+(s.episodes===1?' episode':' episodes'):'',
    ready.includes(s.season)?'in Jellyfin':s.finished?'':'on the air'].filter(Boolean).join(' · ');
</script>
{#if seasons.length===1}
  <p class="only"><strong>Season {seasons[0].season}</strong> · {about(seasons[0])}</p>
{:else}
  <fieldset><legend>Season</legend>
    <div class="row">
      {#each seasons as s (s.season)}
        <label class:on={chosen===s.season}><input type="radio" name="season" value={s.season} bind:group={chosen} aria-label={'Season '+s.season+(about(s)?' · '+about(s):'')}/>
          <b>{s.season}</b>{#if chosen===s.season}<span>{about(s)}</span>{:else if !s.finished}<i title="On the air"></i>{/if}</label>
      {/each}
    </div>
  </fieldset>
{/if}
<style>
  .only{margin:16px 0 0;font-size:16px}
  fieldset{border:0;padding:0;margin:16px 0 0;min-width:0}
  legend{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)}
  .row{display:flex;flex-wrap:wrap;gap:7px}
  i{width:8px;height:8px;border-radius:50%;background:#4fd685}
  label{position:relative;flex:none;display:flex;align-items:center;gap:9px;justify-content:center;min-width:46px;min-height:46px;padding:0 13px;border:2px solid #ffffff4d;background:#00000040;cursor:pointer;transition:background-color .2s,border-color .2s,color .2s}
  label:hover{border-color:var(--hot)}
  label b{all:unset;font-variant-numeric:lining-nums;font:900 22px/1 var(--face)}
  label span{font-size:13px;opacity:.85;white-space:nowrap}
  label.on{background:var(--ink);border-color:var(--ink);color:var(--bg)}
  label:has(:focus-visible){outline:2px solid var(--hot);outline-offset:2px}
  input{position:absolute;inset:0;width:100%;height:100%;opacity:0;margin:0;cursor:pointer;z-index:1}
</style>
