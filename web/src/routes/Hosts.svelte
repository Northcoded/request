<script lang="ts">
  // Films as the horror hosts showed them: a shelf for each host, all of one host, and recordings someone has to look at first.
  import { ArrowLeft } from 'lucide-svelte';
  import Judge, { type Case } from './Judge.svelte';
  import Shelf from './Shelf.svelte';
  import { appFetch } from './session';
  import type { Find } from './archive.svelte';
  let {view=$bindable(''),art=$bindable([]),open}:{/** A host, or "judge". */view?:string;/** For the banner. */art?:string[];open:(i:Find)=>void}=$props();
  type Row = {id:string;name:string;total:number;items:Find[]};
  let rows=$state.raw<Row[]>([]), waiting=$state(0), whole=$state.raw<Row>(), cases=$state.raw<Case[]>([]), failed=$state(false), busy=$state(false), tries=$state(0), many=$state(96), find=$state('');
  async function ask<T>(path=''):Promise<T>{
    const r=await appFetch('/api/v1/archive/hosts'+path);
    if(!r.ok)throw new Error(String(r.status));
    return r.json();
  }
  $effect(()=>{
    void tries;
    const at=view;
    let live=true;
    failed=false;many=96;find='';
    const load=at==='judge'?ask<Case[]>('/judge').then(v=>{if(live)cases=v}):at?ask<Row>('/'+at).then(v=>{if(live)whole=v}):ask<{rows:Row[];waiting:number}>().then(v=>{if(live){rows=v.rows;waiting=v.waiting;art=v.rows.flatMap(r=>r.items.slice(0,4).map(i=>i.poster!)).slice(0,24)}});
    load.catch(()=>{if(live)failed=true});
    return ()=>{live=false};
  });
  const WHY={clip:'Shorter than a film',about:'Seems to be an opening, an interview or something else around the show',locked:'Can’t be played from here. The Archive lends it out'};
  const items=$derived(whole?.items.filter(i=>!find.trim()||i.title.toLowerCase().includes(find.trim().toLowerCase()))??[]);
  async function judge(list:Case[],allowed:boolean){
    busy=true;failed=false;
    const before=cases, ids=new Set(list.map(c=>c.id));
    cases=cases.map(c=>ids.has(c.id)?{...c,allowed}:c);
    try{
      const r=await appFetch('/api/v1/archive/hosts/judge',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({items:list.map(c=>c.item),allowed})});
      if(!r.ok)throw new Error();
    }catch{cases=before;failed=true}finally{busy=false}
  }
</script>
{#if failed}<div class="fninfo" role="status">That didn’t work. <button onclick={()=>tries++}>Try again</button></div>{/if}
{#if view==='judge'}
  <Judge {cases} back="Hosts" noun="recordings" why={WHY} {busy} {judge} open={i=>open(i as unknown as Find)} leave={()=>view=''}/>
{:else if view}
  <div class="head"><button class="fnoutline" onclick={()=>view=''}><ArrowLeft size={16}/> All hosts</button>
    <input type="search" bind:value={find} aria-label="Find a film" placeholder="Find a film"/></div>
  {#if whole?.id===view}<Shelf row={{name:whole.name+' · '+items.length.toLocaleString(),items:items.slice(0,many),look:'grid'}} {open}/>
    {#if items.length>many}<div class="fninfo"><button class="fnoutline" onclick={()=>many+=96}>Show more</button></div>{/if}{/if}
{:else}
  {#if waiting}<div class="head"><button class="fnoutline" onclick={()=>view='judge'}>{waiting.toLocaleString()} to judge</button></div>{/if}
  {#each rows as r (r.id)}<Shelf row={{name:r.name,items:r.items,look:'wide',more:{label:'All '+r.total.toLocaleString(),go:()=>{view=r.id;scrollTo({top:0,behavior:'instant'})}}}} {open}/>{/each}
{/if}
<style>
  .head{display:flex;flex-wrap:wrap;align-items:center;gap:10px;margin:18px var(--pad) 22px}
  input{flex:1;max-width:340px;min-width:180px;min-height:46px;box-sizing:border-box;margin:0;padding:0 14px;border:2px solid #ffffff4d;border-radius:0;background:#0d0a08b3;color:inherit;font:600 16px/1 var(--face);appearance:none}
  input:focus-visible{outline:0;border-color:var(--hot)}
</style>
