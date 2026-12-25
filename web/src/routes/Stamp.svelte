<script lang="ts">
  // The verdict at the foot of the dark box: one big word edge to edge, then up to two facts.
  import type { Snippet } from 'svelte';
  import { fit } from './fit';
  export type Fact = {label:string;value:string};
  let {name,label,word,mood='open',facts=[],children}:{name:string;label:string;word:string;mood?:'up'|'down'|'open'|'plain';facts?:Fact[];children?:Snippet}=$props();
</script>
<div class="office {mood}" role="group" aria-label={name}>
  <p class="verdict"><span class="label">{label}</span><strong use:fit>{word}</strong></p>
  {#each facts as f (f.label)}<p class:alone={facts.length===1}><span class="label">{f.label}</span><b style="--n:{f.value.length}">{f.value}</b></p>{/each}
  {@render children?.()}
</div>
<style>
  .office{--stamp:var(--hot);display:grid;grid-template-columns:1fr 1fr;container-type:inline-size;margin-top:18px;text-transform:uppercase}
  .up{--stamp:#4fd685}.down{--stamp:#ff6a55}.plain{--stamp:var(--ink)}
  .office p{margin:0!important;padding:10px var(--gap,14px) 12px;min-width:0;max-width:none!important;line-height:1!important;opacity:1!important}
  .office .verdict{grid-column:1/-1;background:var(--stamp);color:var(--bg);padding:8px calc(var(--gap,14px) - 1px) 11px}
  .office p+p+p{border-left:1px solid #f6f3ec38}
  .alone{grid-column:1/-1}
  .label{display:block;font-size:10.5px;font-weight:800;font-stretch:112%;letter-spacing:.02em;line-height:1.35;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  strong{display:block;font-weight:900;line-height:.86;letter-spacing:-.02em;word-spacing:.09em;white-space:nowrap;margin-top:3px;overflow:visible;font-size:44px;font-stretch:72%}
  b{all:unset;display:block;font-weight:900;font-stretch:78%;font-size:min(clamp(25px,11cqw,34px),calc(72cqw/var(--n)));line-height:.95;letter-spacing:-.02em;word-spacing:.12em;white-space:nowrap;color:var(--stamp)}
  p+p+p b{color:var(--ink)}
  @media(max-width:619px){
    .office:has(p+p+p){grid-template-columns:minmax(118px,1.1fr) 1fr 1fr}
    .office:has(p+p+p) .verdict{grid-column:auto}
    .office .verdict{padding:5px 10px 7px 9px}
    .office p{padding:5px 10px 6px}
    b{font-size:min(clamp(19px,6cqw,25px),calc(46cqw/var(--n)))}
    .label{font-size:10px}
  }
</style>
