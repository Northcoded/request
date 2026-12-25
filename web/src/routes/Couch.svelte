<script lang="ts">
  // Who is watching, by the age of the youngest. The shelves below then hold only what suits them.
  let {age=$bindable(0)}:{age:number}=$props();
  const years=[2,3,4,5,6,7,8,9,10,11,12,13,14,15,16];
  let row=$state<HTMLElement>();
  // The chosen age is never out of sight.
  $effect(()=>{
    const on=age?row?.querySelector<HTMLElement>('.on'):row?.firstElementChild as HTMLElement;
    if(row&&on)row.scrollTo({left:on.offsetLeft-row.clientWidth/2+on.clientWidth/2,behavior:'smooth'});
  });
</script>
<fieldset class="couch">
  <legend><h2>Youngest on the couch</h2></legend>
  <div class="row" bind:this={row}>
    <label class:on={!age}><input type="radio" name="couch" checked={!age} onchange={()=>age=0}/><b>Anyone</b></label>
    {#each years as n (n)}<label class:on={age===n}><input type="radio" name="couch" checked={age===n} aria-label="{n} years old" onchange={()=>age=n}/><b>{n}</b></label>{/each}
  </div>
</fieldset>
<style>
  .couch{border:0;margin:0 0 clamp(26px,2.6vw,42px);padding:0;min-width:0}
  legend{margin:0 var(--pad) 6px;padding:0}
  h2{white-space:nowrap}
  .row{position:relative;display:flex;gap:7px;min-width:0;overflow-x:auto;scrollbar-width:none;padding:3px var(--pad)}
  .row::-webkit-scrollbar{display:none}
  label{position:relative;flex:none;display:flex;align-items:center;justify-content:center;min-width:46px;min-height:46px;padding:0 13px;box-sizing:border-box;border:2px solid #ffffff4d;cursor:pointer;transition:background-color .2s,border-color .2s,color .2s}
  label:hover{border-color:var(--hot)}
  b{all:unset;font:900 22px/1 var(--face);font-variant-numeric:lining-nums tabular-nums;white-space:nowrap}
  .on{background:var(--ink);border-color:var(--ink);color:var(--bg)}
  label:has(:focus-visible){outline:2px solid var(--hot);outline-offset:2px}
  input{position:absolute;inset:0;width:100%;height:100%;opacity:0;margin:0;cursor:pointer}
</style>
