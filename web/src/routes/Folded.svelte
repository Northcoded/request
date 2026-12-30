<script lang="ts">
  // What is fine takes one line, so trouble stands out. Opening it says more about each.
  import { ChevronDown } from 'lucide-svelte';
  let {word,rows,tone=''}:{word:string;tone?:'ok'|'';rows:{name:string;about:string}[]}=$props();
</script>
{#if rows.length}
  <details>
    <summary><em class="state {tone}">{word}</em><span>{rows.map(r=>r.name).join(', ')}</span><ChevronDown size={20} strokeWidth={2.6}/></summary>
    <ul>{#each rows as r (r.name)}<li><strong>{r.name}</strong><span>{r.about}</span></li>{/each}</ul>
  </details>
{/if}
<style>
  details{background:#ffffff0b;margin-top:10px}
  summary{display:flex;align-items:center;gap:13px;min-height:58px;padding:0 16px;cursor:pointer;list-style:none;font-size:16px;font-weight:600}
  summary::-webkit-details-marker{display:none}
  summary:hover{background:#ffffff0d}
  summary:focus-visible{outline:2px solid var(--hot);outline-offset:-2px}
  .state{flex:none;margin:0}
  summary>span{flex:1;min-width:0;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;opacity:.82}
  summary :global(svg){flex:none;transition:rotate .18s}
  details[open] summary :global(svg){rotate:180deg}
  details[open] summary>span{visibility:hidden}
  ul{list-style:none;margin:0;padding:2px 16px 14px;display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,400px),1fr));gap:0 34px}
  li{display:grid;gap:2px;padding:11px 0;border-top:1px solid #ffffff1f;overflow-wrap:anywhere}
  strong{font-size:16px;font-weight:750}
  li span{font-size:15px;line-height:1.4;opacity:.78}
</style>
