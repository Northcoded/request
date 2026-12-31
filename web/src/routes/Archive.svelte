<script lang="ts">
  // The Internet Archive: shelves to walk past, and a search through all of it.
  import { onMount } from 'svelte';
  import { Search } from 'lucide-svelte';
  import Banner from './Banner.svelte';
  import Chips from './Chips.svelte';
  import Shelf from './Shelf.svelte';
  import { follow, once } from './titles';
  import { saves, searchAt, shelvesAt, type Find, type Results, type Shelf as Row } from './archive.svelte';
  let {q=$bindable(''),kind=$bindable(''),open,back}:{q?:string;kind?:string;open:(i:Find)=>void;back:()=>void}=$props();
  let rows=$state.raw<Row[]>([]), problem=$state(false), tries=$state(0), typed=$state(q);
  let found=$state.raw<Results>(), page=$state(1), busy=$state(false), failed=$state(false);
  onMount(()=>void saves.load());
  $effect(()=>{void tries;problem=false;return follow(shelvesAt,v=>rows=v,()=>problem=true)});
  $effect(()=>{typed=q});
  $effect(()=>{
    const words=q.trim(), only=kind;
    void tries;
    found=undefined;page=1;failed=false;
    if(!words)return;
    let live=true;
    busy=true;
    once(searchAt(words,only,1)).then(v=>{if(live)found=v},()=>{if(live)failed=true}).finally(()=>{if(live)busy=false});
    return ()=>{live=false;busy=false};
  });
  async function further(){
    busy=true;
    const words=q.trim(), only=kind;
    try{
      const next=await once(searchAt(words,only,page+1));
      if(words!==q.trim()||only!==kind||!found)return;
      const had=new Set(found.items.map(i=>i.id));
      found={...next,items:[...found.items,...next.items.filter(i=>!had.has(i.id))]};page++;
    }catch{failed=true}finally{busy=false}
  }
  const art=$derived(rows.filter(r=>r.taped).flatMap(r=>r.items.map(i=>i.poster!)).slice(0,24));
  const line=(i:Find)=>({...i,tag:[i.sound?'Audio':'Video',i.sound?'':i.year,i.rights].filter(Boolean).join(' · ')});
  const kept=$derived(saves.items.map((s):Find=>({id:'archive:'+s.item,kind:'archive',title:s.title,year:s.year??undefined,poster:'https://archive.org/services/img/'+s.item,tag:'Saved'})));
</script>
<Banner name="Internet Archive" {art} facts={['Taped off TV','Films','Cartoons','Radio']} back={{label:'Video Store',go:back}}>
  <form role="search" onsubmit={e=>{e.preventDefault();q=typed.trim()}}>
    <input type="search" bind:value={typed} maxlength="120" aria-label="Search the Internet Archive" placeholder="A movie, a show, a host" oninput={()=>{if(!typed.trim())q=''}}/>
    <button class="fnaction" aria-label="Search"><Search size={18}/></button>
  </form>
</Banner>
<Chips label="Kind" bind:value={kind} options={[{value:'',name:'Everything'},{value:'taped',name:'Taped off TV'},{value:'video',name:'Video'},{value:'radio',name:'Radio'},{value:'audio',name:'Audio'}]}/>
{#if q.trim()}
  {#if failed}<div class="fninfo" role="status">The Archive didn’t answer. <button onclick={()=>tries++}>Try again</button></div>
  {:else if !found}<div class="fninfo" role="status">Searching the Archive…</div>
  {:else if !found.items.length}<div class="fninfo" role="status">Nothing by that name in the Archive.</div>{/if}
  {#if found?.items.length}
    <Shelf row={{name:found.total.toLocaleString()+(found.total===1?' result':' results'),items:found.items.map(line),look:'grid'}} {open}/>
    {#if found.more}<div class="fninfo"><button class="fnoutline" disabled={busy} onclick={further}>{busy?'Loading…':'Show more'}</button></div>{/if}
  {/if}
{:else}
  {#if problem&&!rows.length}<div class="fninfo" role="status">The Archive didn’t answer. <button onclick={()=>tries++}>Try again</button></div>
  {:else if !rows.length}<div class="fninfo" role="status">Opening the Archive…</div>{/if}
  {#if kept.length&&!kind}<Shelf row={{name:'Saved',items:kept}} {open}/>{/if}
  {#each rows.filter(r=>!kind||(kind==='taped'?r.taped:kind==='video'?!r.items[0].sound:r.items[0].sound)) as row (row.name)}
    <Shelf row={{name:row.name,items:row.items.map(line),look:row.items[0].sound?'square':'wide'}} {open}/>
  {/each}
{/if}
<style>
  form{display:flex!important;flex-flow:row!important;gap:8px;width:100%!important;max-width:560px!important;margin:0!important;padding:0!important;border:0!important;background:none!important}
  input{flex:1!important;width:auto!important;margin:0!important;min-width:0;min-height:50px;box-sizing:border-box;padding:0 15px;border:2px solid #ffffff4d;border-radius:0;background:#0d0a08b3;color:inherit;font:600 17px/1 var(--face);appearance:none}
  input:focus-visible{outline:0;border-color:var(--hot)}
  form button{flex:none!important;min-width:54px;padding:0!important}
</style>
