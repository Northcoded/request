<script lang="ts">
  // Pick one. The chosen one is never out of sight.
  type Option = {value:string;name:string;count?:number};
  let {label,options,value=$bindable('')}:{label:string;options:Option[];value?:string}=$props();
  const id=$props.id();
  let row=$state<HTMLElement>();
  $effect(()=>{
    void value;
    const on=row?.querySelector<HTMLElement>('.on');
    if(row&&on)row.scrollTo({left:on.offsetLeft-row.clientWidth/2+on.clientWidth/2,behavior:'smooth'});
  });
</script>
<fieldset class="chips">
  <legend class="fnunseen">{label}</legend>
  <div bind:this={row}>
    {#each options as o (o.value)}<label class:on={value===o.value}><input type="radio" name={id} checked={value===o.value} onchange={()=>value=o.value}/>{o.name}{#if o.count}<small>{o.count}</small>{/if}</label>{/each}
  </div>
</fieldset>
<style>
  .chips{border:0;margin:6px 0 4px;padding:0;min-width:0}
  .chips div{position:relative;display:flex;gap:7px;overflow-x:auto;scrollbar-width:none;padding:3px var(--pad)}
  .chips div::-webkit-scrollbar{display:none}
  label{position:relative;flex:none;display:flex;align-items:center;gap:8px;min-height:44px;padding:0 14px;box-sizing:border-box;border:2px solid #ffffff4d;font-size:15px;font-weight:700;white-space:nowrap;cursor:pointer;transition:background-color .2s,border-color .2s,color .2s}
  label:hover{border-color:var(--hot)}
  small{all:unset;font-weight:900;font-stretch:78%;font-size:17px;opacity:.7}
  .on{background:var(--ink);border-color:var(--ink);color:var(--bg)}
  label:has(:focus-visible){outline:2px solid var(--hot);outline-offset:2px}
  input{position:absolute;inset:0;width:100%;height:100%;opacity:0;margin:0;cursor:pointer}
</style>
