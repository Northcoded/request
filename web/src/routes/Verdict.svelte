<script lang="ts">
  // What someone thinks of a recommendation. It changes the next ones.
  import {Eye,ThumbsDown,ThumbsUp} from 'lucide-svelte';
  import {forYou} from './foryou.svelte';
  import {hidden,entry} from './hidden.svelte';
  let {item}:{item:Parameters<typeof entry>[0]}=$props();
  const said=$derived(forYou.taste[entry(item).key]), busy=$derived(forYou.busy||hidden.busy);
</script>
<div class="verdict" role="group" aria-label={'What you think of '+item.title}>
  <button aria-pressed={said==='more'} disabled={busy} onclick={()=>forYou.say(item,'more')}><ThumbsUp size={17}/> More like this</button>
  <button disabled={busy} onclick={()=>forYou.say(item,'seen')}><Eye size={17}/> Seen it</button>
  <button disabled={busy} title={forYou.viewer===1?'Hides it everywhere. Bring it back in Settings.':'Skip for this profile. Undo in Feedback.'} onclick={()=>forYou.never(item)}><ThumbsDown size={17}/> Not for me</button>
</div>
{#if forYou.error||hidden.error}<small role="alert">{forYou.error||hidden.error}</small>{/if}
<style>
  .verdict{display:flex;flex-wrap:wrap;gap:0 18px;margin-top:8px}
  .verdict button{display:inline-flex;align-items:center;gap:7px;min-height:44px;padding:0;background:none;border:0;color:inherit;font:700 15px var(--face);cursor:pointer}
  .verdict button:hover,.verdict [aria-pressed=true]{color:var(--hot)}
</style>
