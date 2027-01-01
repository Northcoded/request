<script lang="ts">
  // The Archive's films that have a page of their own: a shelf for every kind, all of one kind, and those someone has to look at first.
  import { ArrowLeft, Check, ExternalLink, X } from 'lucide-svelte';
  import Chips from './Chips.svelte';
  import Shelf from './Shelf.svelte';
  import { artwork } from './artwork';
  import { appFetch } from './session';
  import type { Card } from './titles';
  let {view=$bindable(''),open}:{/** "noir", "noir.1940.new" or "judge". */view?:string;open:(i:Card)=>void}=$props();
  type Row = {id:string;name:string;total:number;items:Card[]};
  type Case = Card & {tag?:string;ask?:'recent'|'adult'|'propaganda'|null;allowed?:boolean|null;item:string};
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

  let cases=$state.raw<Case[]>([]), which=$state('open');
  $effect(()=>{if(judging)void load()});
  async function load(){try{cases=await ask<Case[]>('/judge')}catch{failed=true}}
  const shown=$derived(cases.filter(c=>which==='open'?c.allowed==null:which==='yes'?c.allowed:c.allowed===false));
  const count=(w:string)=>cases.filter(c=>w==='open'?c.allowed==null:w==='yes'?c.allowed:c.allowed===false).length;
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
  <section aria-label="To judge">
    <div class="head"><button class="fnoutline" onclick={()=>view=''}><ArrowLeft size={16}/> Films</button><h2>To judge</h2></div>
    <Chips label="Decision" bind:value={which} options={[{value:'open',name:'Waiting',count:count('open')},{value:'yes',name:'Allowed',count:count('yes')},{value:'no',name:'Left out',count:count('no')}]}/>
    {#if which==='open'&&shown.length>1}<button class="fnoutline every" disabled={busy} onclick={()=>{if(confirm('Allow all '+shown.length+' films?'))void judge(shown,true)}}>Allow all {shown.length}</button>{/if}
    <ul>{#each shown as c (c.id)}<li>
      <button class="art" aria-label={c.title} onclick={()=>open(c)}><span>{c.title}</span>{#if c.poster}<img src={c.poster} alt="" loading="lazy" referrerpolicy="no-referrer"/>{:else}<img hidden use:artwork={c} alt="" referrerpolicy="no-referrer"/>{/if}</button>
      <div><strong>{c.title}</strong><small>{c.tag}</small>{#if c.ask}<small>{WHY[c.ask]}</small>{/if}
        <a href={'https://archive.org/details/'+c.item} target="_blank" rel="noreferrer">archive.org <ExternalLink size={14}/></a>
        <span class="say">
          {#if c.allowed!==true}<button disabled={busy} onclick={()=>judge([c],true)}><Check size={16}/> Allow</button>{/if}
          {#if c.allowed!==false}<button disabled={busy} onclick={()=>judge([c],false)}><X size={16}/> Leave out</button>{/if}
        </span>
      </div></li>{:else}<li class="none">{cases.length?'Nothing here.':'Looking…'}</li>{/each}</ul>
  </section>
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
  .head h2{margin:0}
  label{margin:0}
  select{min-height:46px;box-sizing:border-box;padding:0 12px;border:2px solid #ffffff4d;border-radius:0;background:#0d0a08b3;color:inherit;font:700 15px/1 var(--face)}
  select:focus-visible{outline:2px solid var(--hot);outline-offset:2px}
  .every{margin:12px var(--pad) 0}
  ul{list-style:none;margin:22px var(--pad) 44px;padding:0;display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,330px),1fr));gap:22px 26px}
  li{display:grid;grid-template-columns:104px 1fr;gap:16px;align-items:start}
  li.none{display:block}
  .art{all:unset;position:relative;display:grid;place-items:center;width:104px;aspect-ratio:2/3;background:#ffffff14;cursor:pointer;overflow:hidden}
  .art span{padding:8px;text-align:center;font-weight:800;font-size:14px;overflow-wrap:anywhere}
  .art img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover}
  .art:focus-visible{outline:3px solid var(--hot);outline-offset:3px}
  li div{display:grid;gap:5px;justify-items:start;min-width:0}
  li strong{font-size:18px;font-weight:800;line-height:1.15;overflow-wrap:anywhere}
  small{font-size:15px;color:inherit;opacity:.78;line-height:1.3}
  a{display:flex;align-items:center;gap:6px;min-height:30px;color:inherit;font-size:15px;font-weight:700}
  .say{display:flex;flex-wrap:wrap;gap:8px}
  .say button{all:unset;box-sizing:border-box;display:flex;align-items:center;gap:6px;min-height:44px;padding:0 12px;border:2px solid #ffffff4d;font-size:15px;font-weight:700;cursor:pointer}
  .say button:hover{border-color:var(--hot)}
  .say button:focus-visible{outline:2px solid var(--hot);outline-offset:2px}
</style>
