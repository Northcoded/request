<script lang="ts">
  import type { Season } from './titles';
  // One season at a time, because each finished season is requested and cleared on its own.
  let {seasons,chosen=$bindable(),ready}:{seasons:Season[];chosen:number;ready:number[]}=$props();
  const label=(s:Season)=>['Season '+s.season,s.episodes?s.episodes+(s.episodes===1?' episode':' episodes'):'',
    ready.includes(s.season)?'in Jellyfin':s.finished?'':'still airing'].filter(Boolean).join(' · ');
</script>
<label class="season">Season
  <select bind:value={chosen}>
    {#each seasons as s (s.season)}<option value={s.season}>{label(s)}</option>{/each}
  </select>
</label>
<style>
  .season{display:flex;flex-direction:column;gap:5px;font-size:13px;font-weight:600;margin:16px 0 0;max-width:340px}
  select{font:600 16px/1.3 inherit;font-family:inherit;color:inherit;background:#8c878533;border:1px solid #9998;border-radius:12px;padding:12px 14px;width:100%;min-height:48px}
  option{color:#201a18;background:#fff7e8}
  select:focus-visible{outline:2px solid var(--hot);outline-offset:2px}
</style>
