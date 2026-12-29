<script lang="ts">
  // The picture quality this household usually wants. One title can still ask for another.
  import { onMount } from 'svelte';
  import { appFetch } from './session';
  import { qualities } from './Picture.svelte';
  let usual=$state(''), busy=$state(false), problem=$state('');
  async function talk(label?:string){
    if(busy)return;
    const before=usual;
    busy=true;problem='';
    if(label)usual=label;
    try{
      const r=await appFetch('/api/v1/quality',{signal:AbortSignal.timeout(12000),
        ...(label?{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({usual:label})}:{})});
      if(!r.ok)throw new Error();
      usual=(await r.json()).usual;
    }catch{usual=before;problem=label?'That wasn’t saved. Try again.':'The current choice couldn’t be loaded.'}
    finally{busy=false}
  }
  onMount(()=>{void talk()});
</script>
<fieldset class="usual">
  <legend><h2>Picture quality</h2></legend>
  <p>What Request looks for first. If there’s no good copy in it, you get the next best. You can pick another one on any movie or season.</p>
  <div class="tiles">
    {#each qualities as q (q.label)}
      <label class="tile" class:on={usual===q.label}>
        <input type="radio" name="usual" value={q.label} checked={usual===q.label} disabled={busy&&!usual} onchange={()=>talk(q.label)}/>
        {#if usual===q.label}<em class="state ok">First choice</em>{/if}<strong>{q.name}</strong><span>{q.about}</span>
      </label>
    {/each}
  </div>
  <p class="chosen">{qualities.find(q=>q.label===usual)?.about??''}</p>
  {#if problem}<p role="alert">{problem}</p>{/if}
</fieldset>
<style>
  .usual{border:0;margin:0;padding:0;min-width:0}
  legend{padding:0}
  p{margin:0 0 16px;font-size:16px;line-height:1.45;max-width:68ch}
  label{position:relative;cursor:pointer;grid-template-rows:auto 1fr;padding-top:16px}
  label strong{font:900 44px/1 var(--face)!important;font-stretch:76%!important;letter-spacing:-.02em!important;text-transform:uppercase;font-variant-numeric:lining-nums}
  label em{position:absolute;right:14px;top:14px;margin:0!important}
  label:hover{background:#ffffff1a}
  label.on{background:#ffffff1f}
  label:has(:focus-visible){outline:2px solid var(--hot);outline-offset:2px}
  .chosen{display:none}
  /* On a phone the three stand side by side, and one line says what the choice means. */
  @media(max-width:619px){
    .tiles{grid-template-columns:repeat(3,1fr);gap:8px}
    label{padding:18px 6px 19px;place-items:center;text-align:center;box-shadow:inset 0 0 0 2px #ffffff26}
    label strong{font-size:clamp(25px,8vw,34px)!important}
    label.on{background:var(--ink);color:var(--bg);box-shadow:none}
    label em{position:absolute;width:1px;height:1px;padding:0!important;overflow:hidden;clip-path:inset(50%)}
    label span{display:none!important}
    .chosen{display:block;margin:12px 0 0}
  }
  input{position:absolute;inset:0;z-index:1;width:100%;height:100%;margin:0;opacity:0;cursor:pointer}
</style>
