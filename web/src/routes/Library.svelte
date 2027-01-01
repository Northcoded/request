<script lang="ts">
  // The Archive's films that have a page of their own: a shelf for every kind, all of one kind, and those someone has to look at first.
  import { ArrowLeft } from 'lucide-svelte';
  import Judge, { type Case } from './Judge.svelte';
  import Shelf from './Shelf.svelte';
  import { appFetch } from './session';
  import type { Card } from './titles';
  let {view=$bindable(''),open}:{/** "noir", "noir.1940.new" or "judge". */view?:string;open:(i:Card)=>void}=$props();
  type Row = {id:string;name:string;total:number;items:Card[]};
  let rows=$state.raw<Row[]>([]), waiting=$state(0), failed=$state(false), tries=$state(0);
  const parts=$derived(view.split('.')), genre=$derived(parts[0]==='all'?'':parts[0]), decade=$derived(Number(parts[1])||0), sort=$derived(parts[2]??'');
  const judging=$derived(view==='judge'), grid=$derived(!!view&&!judging);
  async function ask<T>(path:string):Promise<T>{
    const r=await appFetch('/api/v1/archive/library'+path);
    if(!r.ok)throw new Error(String(r.status));
    return r.json();
  }
  $effect(()=>{
    void tries;
    if(view&&rows.length)return;
    let live=true;
    failed=false;
    ask<{rows:Row[];waiting:number}>('').then(v=>{if(live){rows=v.rows;waiting=v.waiting}},()=>{if(live)failed=true});
    return ()=>{live=false};
  });
  let found=$state.raw<{total:number;more:boolean;decades:number[];items:Card[]}>(), page=$state(1), busy=$state(false);
  const query=(n:number)=>'/browse?'+new URLSearchParams({genre,...(decade?{decade:String(decade)}:{}),...(sort?{sort}:{}),page:String(n)});
  $effect(()=>{
    void tries;
    if(!grid)return;
    let live=true;
    failed=false;page=1;
    ask<NonNullable<typeof found>>(query(1)).then(v=>{if(live)found=v},()=>{if(live)failed=true});
    return ()=>{live=false};
  });
  async function further(){
    busy=true;
    const was=view;
    try{const v=await ask<NonNullable<typeof found>>(query(page+1));if(view===was&&found){found={...v,items:[...found.items,...v.items]};page++}}catch{failed=true}finally{busy=false}
  }
  const go=(g=genre||'all',d=decade,s=sort)=>view=[g||'all',d||'',s].join('.').replace(/\.+$/,'');
  const name=$derived(rows.find(r=>r.id===genre)?.name??(genre?'':'All films'));

  let cases=$state.raw<Case[]>([]);
  $effect(()=>{if(judging)void load()});
  async function load(){try{cases=await ask<Case[]>('/judge')}catch{failed=true}}
  const WHY={recent:'Came out after 1977, without an open licence',adult:'Adult',propaganda:'Nazi propaganda'};
  async function judge(list:Case[],allowed:boolean|null){
    busy=true;failed=false;
    const before=cases, ids=new Set(list.map(c=>c.id));
    cases=cases.map(c=>ids.has(c.id)?{...c,allowed}:c);
    try{
      const r=await appFetch('/api/v1/archive/library/judge',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({tmdb:list.map(c=>Number(c.tmdb)),allowed})});
      if(!r.ok)throw new Error();
      rows=[];waiting=cases.filter(c=>c.allowed==null).length;
    }catch{cases=before;failed=true}finally{busy=false}
  }
</script>
{#if failed}<div class="fninfo" role="status">That didn’t work. <button onclick={()=>{tries++;if(judging)void load()}}>Try again</button></div>{/if}
{#if judging}
  <Judge cases={cases} back="Films" noun="films" why={WHY} {busy} {judge} {open} leave={()=>view=''}/>
{:else if grid}
  <div class="head"><button class="fnoutline" onclick={()=>view=''}><ArrowLeft size={16}/> All kinds</button>
    <label><span class="fnunseen">Kind</span><select value={genre} onchange={e=>go(e.currentTarget.value||'all')}>{#each rows as r (r.id)}<option value={r.id}>{r.id?r.name:'All films'}</option>{/each}</select></label>
    <label><span class="fnunseen">Decade</span><select value={decade} onchange={e=>go(undefined,Number(e.currentTarget.value))}><option value={0}>Any decade</option>{#each found?.decades??[] as d (d)}<option value={d}>{d}s</option>{/each}</select></label>
    <label><span class="fnunseen">Order</span><select value={sort} onchange={e=>go(undefined,undefined,e.currentTarget.value)}><option value="">Best known</option><option value="seen">Most watched at the Archive</option><option value="old">Oldest first</option><option value="new">Newest first</option></select></label>
  </div>
  {#if found}
    <Shelf row={{name:name+' · '+found.total.toLocaleString(),items:found.items,look:'grid'}} {open}/>
    {#if found.more}<div class="fninfo"><button class="fnoutline" disabled={busy} onclick={further}>{busy?'Loading…':'Show more'}</button></div>{/if}
  {/if}
{:else}
  {#if waiting}<div class="head"><button class="fnoutline" onclick={()=>view='judge'}>{waiting} to judge</button></div>{/if}
  {#each rows as r (r.id)}<Shelf row={{name:r.name,items:r.items,more:{label:'All '+r.total.toLocaleString(),go:()=>go(r.id||'all',0,'')}}} {open}/>{/each}
{/if}
<style>
  .head{display:flex;flex-wrap:wrap;align-items:center;gap:10px;margin:18px var(--pad) 22px}
  label{margin:0}
  select{min-height:46px;box-sizing:border-box;padding:0 12px;border:2px solid #ffffff4d;border-radius:0;background:#0d0a08b3;color:inherit;font:700 15px/1 var(--face)}
  select:focus-visible{outline:2px solid var(--hot);outline-offset:2px}
</style>
