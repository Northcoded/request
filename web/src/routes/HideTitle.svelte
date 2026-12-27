<script lang="ts">
  import {EyeOff,Undo2} from 'lucide-svelte';
  import {hidden,entry} from './hidden.svelte';
  let {item}:{item:Parameters<typeof entry>[0]}=$props();
  const shown=$derived(hidden.visible(item));
  let error=$state('');
  async function change(){
    await hidden.set(entry(item),shown);
    error=hidden.error;
  }
</script>
<button class="fnoutline" disabled={hidden.busy} onclick={change} title="Hide from discovery on all household devices. Restore in Settings.">
  {#if shown}<EyeOff size={18}/> Don’t show again{:else}<Undo2 size={18}/> Undo hide{/if}
</button>
{#if error}<small role="alert">{error}</small>{/if}
