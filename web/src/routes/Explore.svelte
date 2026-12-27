<script lang="ts">
  import Refine from './Refine.svelte';
  import {emptyFilters,type Filters} from './filters';
  import type {Category} from './categories';
  import {Shuffle} from 'lucide-svelte';
  import type {Discovery} from './explore';
  let {applied=$bindable(),mixStatus,categories,lists,listStatus,fetchStatus,retry,rows,formats=$bindable(),topic=$bindable(),visible}:{applied:Filters;mixStatus:string;categories:Category[];lists:Category[];listStatus:string;fetchStatus:string;retry:()=>void;rows:{name:string;note:string;items:Discovery[]}[];formats:string[];topic:string;visible:number}=$props();
  let search=$state('');
  let expanded=$state(false);
  let group=$state('Standard Genres'),limit=$state(60);
  const groups=$derived([...new Set(lists.map(l=>l.group))]);
  const results=$derived(categories.filter(c=>search.trim().toLowerCase().split(/\s+/).every(q=>c.name.toLowerCase().includes(q)||c.code.includes(q))));
  const selected=$derived([...lists,...categories].find(c=>c.code===topic));
  const choices=[['movie','Movies'],['tv','TV shows'],['book','Audiobooks']];
  const current=$derived(rows.find(r=>r.name===topic));
  const matches=$derived(rows.filter(r=>r.items.some(i=>!formats.length||formats.includes(i.kind))));
  const related=$derived(matches.flatMap(r=>{
    if(!current||r===current)return [];
    const common=current.items.find(i=>(!formats.length||formats.includes(i.kind))&&r.items.some(j=>i.id===j.id));
    return common?[{name:r.name,via:common.title}]:[];
  }));
  let close=$state(false);
  function choose(id:string){applied=emptyFilters();topic=id;expanded=false;search=''}
  function shuffle(){
    const next=matches.filter(r=>r.name!==topic&&(!close||!related.length||related.some(link=>link.name===r.name)));
    applied=emptyFilters();
    topic=next[Math.floor(Math.random()*next.length)]?.name??'';
  }
</script>
<section aria-label="Explore filters">
  <div class="heading"><h1>Explore</h1><button class="random" onclick={shuffle} disabled={!matches.length}><Shuffle size={18}/> Surprise me</button></div>
  <p>Pick a mood. Mix movies, shows and audiobooks.</p>
  <div class="filters">
    <button aria-pressed={!formats.length} onclick={()=>formats=[]}>All media</button>
    {#each choices as [key,label]}
      <button aria-pressed={formats.includes(key)} onclick={()=>formats=formats.includes(key)?formats.filter(f=>f!==key):[...formats,key]}>{label}</button>
    {/each}
    <select aria-label="Choose a mood" value={selected?'':topic} onchange={e=>choose(e.currentTarget.value)}>
      <option value="">All moods</option>
      {#each rows as r}<option value={r.name}>{r.name}</option>{/each}
    </select>
  </div>
  {#if related.length}<label><input style="width:auto" type="checkbox" bind:checked={close}/> Keep surprises connected to this mood</label>{/if}
  <Refine {applied} apply={f=>{applied=f;topic='';expanded=false}}/>
  <details bind:open={expanded}>
    <summary>Browse {categories.length.toLocaleString('en-CA')} categories &amp; MDBList</summary>
  <div class="source">
    <label>MDBList <select aria-label="List group" bind:value={group}>
      {#each groups as g}<option>{g}</option>{/each}
    </select></label>
    <select aria-label="MDBList collection" value={selected?.path?topic:''} onchange={e=>choose(e.currentTarget.value)}>
      <option value="">Choose a list</option>
      {#each lists.filter(l=>l.group===group) as l}<option value={l.code}>{l.name}</option>{/each}
    </select>
    <a href="https://github.com/JahsiasWhite/mdblist-movie-tv-lists" target="_blank" rel="noreferrer">List credits ↗</a>
  </div>
  {#if listStatus}<small>{listStatus}</small>{/if}
    <input type="search" aria-label="Search categories" placeholder="Try noir, 1970s, vampires or 1402" bind:value={search} oninput={()=>limit=60}/>
    <div class="directory">
      {#each results.slice(0,limit) as r}<button onclick={()=>choose(r.code)}>{r.name} <small>{r.code}</small></button>{:else}<p>No matching categories.</p>{/each}
      {#if results.length>limit}<button onclick={()=>limit+=60}>Show more ({results.length-limit})</button>{/if}
    </div>
  </details>
  {#if mixStatus}<p role="status">{mixStatus}</p>
  {:else if selected}
    <p>{selected.name} · {selected.path?'MDBList':selected.code} <button onclick={()=>choose('')}>Clear category</button></p>
    {#if fetchStatus}<p role="status">{fetchStatus} {#if !fetchStatus.startsWith('Loading')}<button onclick={retry}>Retry</button>{/if}</p>
    {:else if !visible}<p>No matches in the loaded catalogue for these filters. {#if formats.length}<button onclick={()=>formats=[]}>Show all media</button>{/if}</p>{/if}
  {:else if !visible}<p>No titles in this mix. <button onclick={()=>formats=[]}>Show all media</button></p>
  {:else if current}
    <p>{current.note}</p>
    {#each related as link}<button class="thread" onclick={()=>topic=link.name}>{link.via} → {link.name}</button>{/each}
    <button class="thread" onclick={()=>topic=''}>All moods</button>
  {/if}
</section>
<style>
  section{padding:calc(var(--bar) + 32px) var(--pad) 36px;background:radial-gradient(ellipse at 88% 0%,color-mix(in srgb,var(--hot) 18%,transparent),transparent 68%)}
  .source{display:flex;align-items:center;gap:10px;flex-wrap:wrap;margin-top:14px}
  .source select{margin:0;min-width:0;max-width:100%}
  .source label{display:flex;align-items:center;gap:14px;max-width:100%;color:var(--hot);font-weight:750}
  .source a{font-size:14px;text-decoration:underline}
  summary{cursor:pointer;font-weight:750;color:var(--hot);padding:12px 0}
  input{width:100%;padding:12px;background:#ffffff10;color:inherit;border:1px solid #fff6;font-size:16px}
  .directory{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,260px),1fr));gap:6px;max-height:42vh;overflow:auto;padding:6px}
  .directory button{justify-content:space-between;text-align:left}
  .directory small{color:var(--hot)}
  .heading,.filters{display:flex;gap:9px;align-items:center;flex-wrap:wrap}
  .heading{justify-content:space-between}
  section h1{font:900 clamp(42px,7vw,108px)/1 var(--face);letter-spacing:-.045em;text-transform:uppercase;color:var(--hot);margin:0}
  p{font-size:clamp(16px,1.5vw,21px);margin:12px 0 22px}
  section button,select{border:1px solid #ffffff64;padding:8px 14px;min-height:46px;font-weight:700;color:var(--ink);background:var(--bg);cursor:pointer}
  button[aria-pressed=true],section .random{background:var(--hot);color:var(--bg);border-color:var(--hot)}
  section .thread{color:var(--hot);margin:0 10px 10px 0}
  select{margin-left:auto;max-width:100%;font:inherit}
  @media(max-width:460px){section{padding-top:calc(var(--bar) + 18px);padding-bottom:8px}section h1{font-size:clamp(26px,8.6vw,38px)}section .random{padding:6px 9px;font-size:13px}p{margin:6px 0 14px}details{margin:6px 0}}
  @media(max-width:720px){.filters{display:grid;grid-template-columns:repeat(2,minmax(0,1fr))}select{grid-column:1/-1;width:100%}.filters button{padding:6px}}
</style>
