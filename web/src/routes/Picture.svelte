<script lang="ts" module>
  /** Sharpest first. The labels are the server's. */
  export const qualities=[
    {label:'2160p',name:'4K',about:'The sharpest picture. Big files.'},
    {label:'1080p',name:'1080p',about:'Looks great on any TV.'},
    {label:'720p',name:'720p',about:'Small files for slow internet.'}
  ] as const;
  /** What people call it, or nothing when the copy never said. */
  export const called=(label?:string|null)=>qualities.find(q=>q.label===label)?.name;
  export type Option={quality:string;size:number;via?:string;wait?:boolean};
</script>
<script lang="ts">
  // The right end of the main button: which picture quality to get. Opens a small sheet above it.
  import { ChevronDown } from 'lucide-svelte';
  let {value,options=[],note='',disabled=false,pick}:{value?:string|null;options?:Option[];note?:string;disabled?:boolean;pick:(label:string)=>void}=$props();
  let open=$state(false), box=$state<HTMLElement>(), knob=$state<HTMLButtonElement>();
  const id=$props.id();
  const known=(label:string)=>options.find(o=>o.quality===label);
  const size=(label:string)=>{const n=known(label)?.size??0;return n>0?(n/1e9).toFixed(1)+' GB':''};
  function choose(label:string){pick(label)}
  function keys(e:KeyboardEvent){
    if(e.key==='Escape'){e.stopPropagation();open=false;knob?.focus()}
    if(e.key==='Enter'){e.preventDefault();open=false;knob?.focus()}
  }
  $effect(()=>{
    if(!open)return;
    box?.querySelector<HTMLInputElement>('input:checked,input')?.focus({preventScroll:true});
    const away=(e:Event)=>{if(!box?.contains(e.target as Node)&&!knob?.contains(e.target as Node))open=false};
    document.addEventListener('pointerdown',away);
    return ()=>document.removeEventListener('pointerdown',away);
  });
</script>
<div class="fnpicture">
  <button bind:this={knob} type="button" class="fnaction fncut" class:open {disabled} aria-expanded={open} aria-controls={id}
    aria-label={'Picture quality'+(called(value)?', '+called(value):'')} onclick={()=>open=!open}><b>{called(value)??'Quality'}</b><ChevronDown size={16} strokeWidth={3}/></button>
  {#if open}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <fieldset {id} class="sheet" bind:this={box} onkeydown={keys}>
      <legend>Picture quality</legend>
      {#each qualities as q (q.label)}
        <label class:on={q.label===value}>
          <input type="radio" name={id+'q'} value={q.label} checked={q.label===value} onchange={()=>choose(q.label)} onclick={e=>{if(e.detail>0)setTimeout(()=>open=false,160)}}/>
          <b>{q.name}</b><span>{known(q.label)?.wait&&q.label!==value?'TorBox has to download this one first.':q.about}</span>{#if size(q.label)}<em>{size(q.label)}</em>{/if}
        </label>
      {/each}
      {#if note}<p>{note}</p>{/if}
    </fieldset>
  {/if}
</div>
<style>
  /* The sheet lines up with the whole button, not only with this end of it. */
  .fnpicture{display:flex;flex:none}
  .sheet{position:absolute;z-index:8;left:0;bottom:calc(100% + 8px);width:max(100%,min(372px,calc(100vw - 2*var(--pad))));box-sizing:border-box;margin:0;padding:6px;border:0;border-top:3px solid var(--hot);background:#0c0a08;box-shadow:0 18px 40px #000a;animation:lift .16s ease-out}
  @keyframes lift{from{opacity:0;transform:translateY(8px)}}
  legend{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)}
  label{position:relative;display:grid;grid-template-columns:78px minmax(0,1fr) auto;align-items:center;gap:10px;min-height:54px;padding:4px 12px;cursor:pointer;color:var(--ink)}
  label:hover{background:#ffffff1a}
  label.on{background:var(--ink);color:var(--bg)}
  label:has(:focus-visible){outline:2px solid var(--hot);outline-offset:-2px}
  label b{all:unset;font:900 27px/1 var(--face);font-stretch:76%;letter-spacing:-.02em;text-transform:uppercase;font-variant-numeric:lining-nums}
  label span{font-size:14px;line-height:1.25;opacity:.9}
  label em{font-style:normal;font-weight:800;font-size:14px;white-space:nowrap}
  input{position:absolute;inset:0;z-index:1;width:100%;height:100%;margin:0;opacity:0;cursor:pointer}
  .sheet p{margin:0!important;padding:9px 12px 8px;font-size:13.5px!important;line-height:1.35!important;opacity:.8!important}
  @media(prefers-reduced-motion:reduce){.sheet{animation:none}}
</style>
