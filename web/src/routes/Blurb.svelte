<script lang="ts">
  import { untrack } from 'svelte';
  // Three lines, and the rest on request.
  let {text,full}:{text:string;full:boolean}=$props();
  let open=$state(false), longer=$state(false), words=$state<HTMLElement>();
  $effect(()=>{
    void text;open=false;
    const el=words;
    if(!el)return;
    const measure=()=>{if(!untrack(()=>open))longer=el.scrollHeight>el.clientHeight+3};
    const watch=new ResizeObserver(measure);
    watch.observe(el);measure();
    return ()=>watch.disconnect();
  });
</script>
<p class="cut" class:open bind:this={words}>{text}</p>
{#if full&&longer}<button class="more" aria-expanded={open} onclick={()=>open=!open}>{open?'Less':'More'}</button>{/if}
<style>
  .open{display:block!important;overflow:visible!important}
  .more{padding:2px 0!important;min-height:32px;font-weight:600;text-decoration:underline;text-underline-offset:4px;opacity:.85}
</style>
