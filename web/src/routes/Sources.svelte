<script lang="ts">
  // Where recommendations come from. Every list and blog has a switch, and so does each group.
  import {onMount} from 'svelte';
  import {ChevronDown} from 'lucide-svelte';
  import {appFetch} from './session';
  import {forYou} from './foryou.svelte';
  type Source={id:string;name:string;group:string;on:boolean;site?:string|null;count:number;about?:string|null;problem?:string|null;fresh?:number|null;/** Lists read so far, and how many there are. */read?:number;lists?:number};
  let rows=$state.raw<Source[]>([]), closed=$state.raw<{name:string;site:string;why:string}[]>([]), busy=$state(false), problem=$state('');
  const groups=$derived([...new Set(rows.map(r=>r.group))].map(name=>({name,rows:rows.filter(r=>r.group===name)})));
  async function load(){
    try{
      const r=await appFetch('/api/v1/cinema/sources',{signal:AbortSignal.timeout(12000)});
      if(!r.ok)throw Error();
      const data=await r.json();
      rows=data.sources;closed=data.closed;problem='';
    }catch{problem='The sources couldn’t be loaded.'}
  }
  onMount(()=>void load());
  async function turn(ids:string[],on:boolean){
    if(busy)return;
    const before=rows;
    busy=true;problem='';
    rows=rows.map(r=>ids.includes(r.id)?{...r,on}:r);
    try{
      const r=await appFetch('/api/v1/cinema/sources',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({ids,on}),signal:AbortSignal.timeout(12000)});
      if(!r.ok)throw Error();
      void forYou.load();
    }catch{rows=before;problem='That wasn’t saved. Try again.'}
    finally{busy=false}
  }
  const many=(n:number)=>n.toLocaleString('en-CA');
  const says=(r:Source)=>r.problem??(r.lists?(r.read!<r.lists?many(r.read??0)+' of '+many(r.lists)+' lists read so far':'All '+many(r.lists)+' lists read')+' · '+many(r.count)+' titles':r.count?r.count+(r.count===1?' title':' titles')+(r.about?' · '+r.about:''):r.fresh?'No lists yet':'Not read yet');
</script>
<section class="sources" aria-labelledby="sources">
  <h2 id="sources">What For you reads</h2>
  <p>Turn off whatever you don’t want recommendations from. It counts for everyone at home.</p>
  {#each groups as g (g.name)}
    {@const on=g.rows.filter(r=>r.on).length}
    <details>
      <summary><strong>{g.name}</strong><span>{on===g.rows.length?'All '+on+' on':on?on+' of '+g.rows.length+' on':'Off'}</span><ChevronDown size={20} strokeWidth={2.6}/></summary>
      <div class="all"><button class="fnoutline" disabled={busy} onclick={()=>turn(g.rows.map(r=>r.id),on<g.rows.length)}>{on<g.rows.length?'Turn all on':'Turn all off'}</button></div>
      <ul>{#each g.rows as r (r.id)}
        <li><label><span><strong>{r.name}</strong><small class:bad={!!r.problem}>{says(r)}</small></span>
          <input type="checkbox" role="switch" checked={r.on} disabled={busy} onchange={e=>turn([r.id],e.currentTarget.checked)}/></label></li>
      {/each}</ul>
    </details>
  {/each}
  {#if closed.length}<details>
    <summary><strong>Can’t be read</strong><span>{closed.length} blogs</span><ChevronDown size={20} strokeWidth={2.6}/></summary>
    <ul>{#each closed as c (c.name)}<li><a href={c.site} target="_blank" rel="noreferrer"><strong>{c.name}</strong><small>{c.why}</small></a></li>{/each}</ul>
  </details>{/if}
  {#if problem}<p role="alert">{problem}</p>{/if}
</section>
<style>
  .sources{margin:46px 0 0}
  p{margin:0 0 16px;font-size:16px;line-height:1.45;max-width:68ch}
  details{background:#ffffff0b;margin-top:10px}
  summary{display:flex;align-items:center;gap:13px;min-height:58px;padding:0 16px;cursor:pointer;list-style:none;font-size:16px}
  summary::-webkit-details-marker{display:none}
  summary:hover{background:#ffffff0d}
  summary:focus-visible{outline:2px solid var(--hot);outline-offset:-2px}
  summary strong{font-size:17px;font-weight:800}
  summary span{flex:1;opacity:.82}
  summary :global(svg){flex:none;transition:rotate .18s}
  details[open] summary :global(svg){rotate:180deg}
  .all{padding:2px 16px 12px}
  ul{list-style:none;margin:0;padding:0 16px 14px;display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,400px),1fr));gap:0 34px}
  li{border-top:1px solid #ffffff1f;min-width:0}
  label,a{display:flex;align-items:center;justify-content:space-between;gap:16px;min-height:62px;padding:8px 0;box-sizing:border-box;cursor:pointer;color:inherit;text-decoration:none}
  a{flex-direction:column;align-items:flex-start;justify-content:center;gap:0}
  label>span{min-width:0}
  li strong{display:block;font-size:16px;font-weight:750;line-height:1.3}
  li small{color:inherit!important;font-weight:400!important;display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;font-size:15px;line-height:1.35;opacity:.78}
  li small.bad{color:#ff9d8c!important;opacity:1}
  input{appearance:none;flex:none;position:relative;width:52px!important;height:30px;margin:0;padding:0!important;border:2px solid #ffffff80!important;border-radius:0;background:none;cursor:pointer;transition:background-color .15s}
  input:before{content:"";position:absolute;top:4px;left:4px;width:18px;height:18px;background:var(--ink);transition:left .15s,background-color .15s}
  input:checked{background:var(--hot);border-color:var(--hot)!important}
  input:checked:before{left:26px;background:var(--bg)}
  input:focus-visible{outline:2px solid var(--ink);outline-offset:3px}
</style>
