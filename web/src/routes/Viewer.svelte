<script lang="ts">
  import {forYou} from './foryou.svelte';
  let adding=$state(false),name=$state('');
  const busy=$derived(forYou.switching||forYou.saving||forYou.busy);
  async function create(e:SubmitEvent){
    e.preventDefault();
    if(!name.trim()||busy)return;
    await forYou.select(0,name.trim());
    if(!forYou.problem){adding=false;name=''}
  }
</script>
<div class="viewer">
  <label>Profile
    <select value={forYou.viewer} disabled={busy} onchange={e=>{const id=Number(e.currentTarget.value);e.currentTarget.value=String(forYou.viewer);void forYou.select(id)}}>
      {#each forYou.profile.viewers as [id,name]}<option value={id}>{name}</option>{/each}
    </select>
  </label>
  <button onclick={()=>adding=!adding}>{adding?'Cancel':'+ Add profile'}</button>
  {#if adding}
    <form onsubmit={create}><input placeholder="First name" aria-label="Profile name" maxlength="40" required bind:value={name}/><button disabled={busy}>Create</button></form>
    <small>Anyone in this household can switch profiles.</small>
  {/if}
  {#if forYou.problem}<small role="alert">{forYou.problem}</small>{/if}
</div>
<style>
  .viewer,form,label{display:flex;align-items:center;flex-wrap:wrap;gap:10px;font-weight:700}
  .viewer{margin:0 var(--pad) 12px}
  button,input,select{background:var(--bg);color:inherit;min-height:44px;border:1px solid #fff5;padding:0 .65rem;font:inherit;max-width:45vw}
  button{color:var(--hot);cursor:pointer;border:none}form{max-width:100%}
</style>
