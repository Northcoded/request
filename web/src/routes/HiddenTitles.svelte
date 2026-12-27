<script lang="ts">
  import {hidden} from './hidden.svelte';
</script>
<details>
  <summary>Hidden titles ({hidden.rows.length})</summary>
  <p>Hidden from discovery for the whole household. Search, downloads and subscriptions still work.</p>
  {#if hidden.error}<p role="alert">{hidden.error} <button class="fnoutline" onclick={()=>hidden.load()}>Reload</button></p>{/if}
  {#each hidden.rows as row (row.key)}
    <div><span><small>{row.key.startsWith('tv:')?'TV show':row.key.startsWith('movie:')?'Movie':'Audiobook'}</small>{row.title}</span>
      <button class="fnoutline" aria-label={'Restore '+row.title} disabled={hidden.busy} onclick={()=>hidden.set(row,false)}>Restore</button>
    </div>
  {/each}
</details>
<style>
  details{margin:28px 0}
  summary{font-size:1.2rem;font-weight:800;cursor:pointer;padding:12px 0}
  div{display:flex;gap:16px;justify-content:space-between;align-items:center;border-top:1px solid #fff3;padding:10px 0;overflow-wrap:anywhere}
  small{display:block;color:var(--hot)}
</style>
