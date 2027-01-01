<script lang="ts">
  let {done,progress,book=false}:{done?:boolean;progress?:number|null;book?:boolean}=$props();
</script>
{#if done}
  <span class="finished">✓ {book?'Finished':'Watched'}</span>
{:else if progress&&progress>0}
  <progress aria-label={book?'Listening progress':'Playback progress'} value={Math.min(progress,1)} max="1"></progress>
{/if}
<style>
  .finished{position:absolute;bottom:0;right:0;background:#12110fed;color:#fff;padding:5px 8px 6px;font:750 13px/1 var(--face);z-index:2}
  progress{position:absolute;inset:auto 0 0;z-index:2;width:100%;height:6px;appearance:none;background:#181716cc;border:0;accent-color:var(--hot)}
  progress::-webkit-progress-bar{background:#181716cc}
  progress::-webkit-progress-value{background:var(--hot)}
  progress::-moz-progress-bar{background:var(--hot)}
</style>
