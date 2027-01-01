<script lang="ts">
  // The Internet Archive: shelves to walk past, a dial to pick a year, and a search through all of it.
  import { onMount } from 'svelte';
  import { ArrowLeft, Bell, BellRing, Minus, Monitor, Plus, Popcorn, Search, X } from 'lucide-svelte';
  import Banner from './Banner.svelte';
  import Chips from './Chips.svelte';
  import Featured from './Featured.svelte';
  import Finds from './Finds.svelte';
  import Hosts from './Hosts.svelte';
  import Library from './Library.svelte';
  import Serials from './Serials.svelte';
  import Shelf from './Shelf.svelte';
  import { follow, once, type Card } from './titles';
  import { allAt, dayAt, follows, places, progress, saves, searchAt, shelvesAt, yearAt, type Find, type Results, type Shelf as Row } from './archive.svelte';
  let {q=$bindable(''),kind=$bindable(''),view=$bindable(''),open,park,guide,back}:{q?:string;kind?:string;/** Which part of the film library. */view?:string;open:(i:Find|Card)=>void;/** To the drive-in. */park:()=>void;/** To the 90s movie guide. */guide:()=>void;back:()=>void}=$props();
  let rows=$state.raw<Row[]>([]), day=$state.raw<Row[]>([]), problem=$state(false), tries=$state(0), typed=$state(q);
  let found=$state.raw<Results>(), page=$state(1), busy=$state(false), failed=$state(false);
  onMount(()=>{void follows.load();return saves.follow()});
  // Searching and browsing are sorted differently, so each has its own names for `kind`.
  const looking=$derived(!!q.trim()), SEARCH=['taped','video','radio','audio'];
  const year=$derived(/^\d{4}$/.test(kind)?Number(kind):0);
  const sort=$derived(SEARCH.includes(kind)?kind:''), group=$derived(kind&&!SEARCH.includes(kind)&&!year?kind:'movies');
  /** These bring their own shelves. */
  const own=$derived(group==='hosts'||group==='serials'||group==='extras');
  let dialled=$state(1994), settling:ReturnType<typeof setTimeout>|undefined;
  $effect(()=>{if(year)dialled=year});
  function dial(to:number){
    dialled=Math.min(2009,Math.max(1950,to));
    clearTimeout(settling);
    // Not a search for every year on the way.
    settling=setTimeout(()=>{if(year)kind=String(dialled)},450);
  }
  $effect(()=>{
    void tries;
    if(looking)return;
    rows=[];problem=false;
    if(own)return;
    return follow(year?yearAt(year):shelvesAt(group),v=>rows=v,()=>problem=true);
  });
  $effect(()=>{if(!looking)return follow(dayAt(new Date()),v=>day=v,()=>{})});
  $effect(()=>{typed=q});
  $effect(()=>{
    const words=q.trim(), only=sort;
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
    const words=q.trim(), only=sort;
    try{
      const next=await once(searchAt(words,only,page+1));
      if(words!==q.trim()||only!==sort||!found)return;
      const had=new Set(found.items.map(i=>i.id));
      found={...next,items:[...found.items,...next.items.filter(i=>!had.has(i.id))]};page++;
    }catch{failed=true}finally{busy=false}
  }
  const picture=(item:string)=>'https://archive.org/services/img/'+item;
  let lent=$state.raw<string[]>([]);
  /** All of one shelf. */
  const SHELVED=['movies','tv','kids','sound','films'];
  const slug=(s:string)=>s.toLowerCase().replace(/[^\p{L}\d]+/gu,'-').replace(/^-|-$/g,'');
  const chosen=$derived(!year&&!looking&&SHELVED.includes(group)&&view?rows.find(r=>slug(r.name)===view):undefined);
  let whole=$state.raw<Results>(), sheet=1;
  $effect(()=>{
    const name=chosen?.name;
    whole=undefined;sheet=1;
    if(!name)return;
    return follow(allAt(name,1),v=>{if(sheet===1)whole=v},()=>failed=true);
  });
  async function rest(){
    if(!chosen||!whole)return;
    const name=chosen.name;busy=true;
    try{const next=await once(allAt(name,sheet+1));if(name!==chosen?.name||!whole)return;const had=new Set(whole.items.map(i=>i.id));whole={...next,items:[...whole.items,...next.items.filter(i=>!had.has(i.id))]};sheet++}catch{failed=true}finally{busy=false}
  }
  const inside=$derived((own||!!chosen)&&!!view&&!looking);
  const art=$derived(own?lent:rows.flatMap(r=>r.items.slice(0,8).map(i=>i.poster!)).slice(0,24));
  const line=(i:Find)=>({...i,tag:i.find?i.tag:[i.sound?'Audio':'Video',i.sound?'':i.year,i.rights].filter(Boolean).join(' · ')});
  const stopped=$derived(places.all.map((p):Find=>({id:'archive:'+p.item,kind:'archive',title:p.title,poster:picture(p.item),tag:Math.max(1,Math.round((p.of-p.at)/60))+' min left'})));
  // A whole season is one tile.
  const kept=$derived([...new Map(saves.items.map(s=>{const many=s.season==null&&saves.items.some(x=>x.item===s.item&&x.id!==s.id);return [s.item+(many?'#'+s.id:''),{item:s.item,one:many?s:undefined}] as const}))].map(([name,{item,one}]):Find=>{
    const rows=one?[one]:saves.items.filter(s=>s.item===item), p=progress(rows), s=rows[0];
    return {id:'archive:'+name,file:one?.file,kind:'archive',title:s.title,year:s.year??undefined,poster:picture(item),tag:p.line};
  }));
</script>
{#if inside}<div class="roof"></div>{:else}<Banner name="Internet Archive" {art} facts={['Taped off TV','Films','Radio','Concerts']} back={{label:'Video Store',go:back}}>
  <form role="search" onsubmit={e=>{e.preventDefault();q=typed.trim();if(q&&!SEARCH.includes(kind))kind=''}}>
    <input type="search" bind:value={typed} maxlength="120" aria-label="Search the Internet Archive" placeholder="A movie, a show, a host" oninput={()=>{if(!typed.trim())q=''}}/>
    <button class="fnaction" aria-label="Search"><Search size={18}/></button>
  </form>
</Banner>{/if}
{#if looking}
  <Chips label="Kind" bind:value={()=>sort,v=>kind=v} options={[{value:'',name:'Everything'},{value:'taped',name:'Taped off TV'},{value:'video',name:'Video'},{value:'radio',name:'Radio'},{value:'audio',name:'Audio'}]}/>
  <button class="fnoutline follow" aria-pressed={!!follows.of(q,sort)} disabled={follows.busy} onclick={()=>follows.toggle(q,sort)}>{#if follows.of(q,sort)}<BellRing size={17}/> Following{:else}<Bell size={17}/> Follow this search{/if}</button>
  {#if follows.error}<div class="fninfo" role="alert">{follows.error}</div>{/if}
  {#if failed}<div class="fninfo" role="status">The Archive didn’t answer. <button onclick={()=>tries++}>Try again</button></div>
  {:else if !found}<div class="fninfo" role="status">Searching the Archive…</div>
  {:else if !found.items.length}<div class="fninfo" role="status">Nothing by that name in the Archive.</div>{/if}
  {#if found?.items.length}
    <Shelf row={{name:found.total.toLocaleString()+(found.total===1?' result':' results'),items:found.items.map(line),look:'grid'}} {open}/>
    {#if found.more}<div class="fninfo"><button class="fnoutline" disabled={busy} onclick={further}>{busy?'Loading…':'Show more'}</button></div>{/if}
  {/if}
{:else}
  {#if !inside}<Chips label="Section" bind:value={()=>year?'year':group==='movies'?'':group,v=>{view='';kind=v==='year'?String(dialled):v}} options={[{value:'',name:'Movie nights'},{value:'tv',name:'TV'},{value:'kids',name:'Kids'},{value:'year',name:'By year'},{value:'films',name:'Films'},{value:'extras',name:'Movie extras'},{value:'hosts',name:'Horror hosts'},{value:'serials',name:'Serials'},{value:'sound',name:'Radio and music'}]}/>{/if}
  {#if year}<div class="dial">
    <button aria-label="A year earlier" disabled={dialled<=1950} onclick={()=>dial(dialled-1)}><Minus/></button>
    <strong aria-live="polite">{dialled}</strong>
    <button aria-label="A year later" disabled={dialled>=2009} onclick={()=>dial(dialled+1)}><Plus/></button>
    <input type="range" min="1950" max="2009" value={dialled} aria-label="Year" oninput={e=>dial(e.currentTarget.valueAsNumber)}/>
  </div>{/if}
  {#if chosen}
    <div class="head"><button class="fnoutline" onclick={()=>view=''}><ArrowLeft size={16}/> All shelves</button><button class="fnoutline" aria-pressed={!!follows.of(chosen.name,'shelf')} disabled={follows.busy} onclick={()=>follows.toggle(chosen.name,'shelf')}>{#if follows.of(chosen.name,'shelf')}<BellRing size={17}/> Following{:else}<Bell size={17}/> Follow{/if}</button></div>
    <Shelf row={{name:chosen.name+' · '+(whole?.total??chosen.total??chosen.items.length).toLocaleString(),items:(whole?.items??chosen.items).map(line),look:'grid'}} {open}/>
    {#if whole?.more}<div class="fninfo"><button class="fnoutline" disabled={busy} onclick={rest}>{busy?'Loading…':'Show more'}</button></div>{/if}
  {:else if problem&&!rows.length}<div class="fninfo" role="status">The Archive didn’t answer. <button onclick={()=>tries++}>Try again</button></div>
  {:else if !rows.length&&!own}<div class="fninfo" role="status">{year?'Looking through '+year+'…':'Opening the Archive…'}</div>{/if}
  {#if !year&&group==='movies'&&!chosen}
    <Featured {open}/>
    {#if follows.finds.length}<Shelf row={{name:'New since you followed',items:follows.finds.map(line),look:'wide'}} {open}/>{/if}
    {#if follows.all.length}<section class="followed" aria-label="Following"><h2>Following</h2><ul>{#each follows.all as f (f.id)}<li>
      <button onclick={()=>{if(f.kind!=='shelf'){q=f.q;kind=f.kind}}} disabled={f.kind==='shelf'}>{f.q}</button><button aria-label={'Stop following '+f.q} disabled={follows.busy} onclick={()=>follows.toggle(f.q,f.kind)}><X size={16}/></button></li>{/each}</ul></section>{/if}
    {#if stopped.length}<Shelf row={{name:'Keep watching',items:stopped}} {open}/>{/if}
    {#if kept.length}<Shelf row={{name:'Saved',items:kept}} {open}/>{/if}
    {#each day as row (row.name)}<Shelf row={{name:'Taped on '+new Date().toLocaleDateString([],{month:'long',day:'numeric'}),items:row.items.map(line),look:'wide'}} {open}/>{/each}
  {/if}
  {#if !year&&(group==='films'||group==='movies')&&!view}<div class="go"><button class="fnoutline" onclick={park}><Popcorn size={17}/> Drive-in night</button><button class="fnoutline" onclick={guide}><Monitor size={17}/> Cinemania ’95</button></div>{/if}
  {#if !year&&group==='films'&&!chosen}<Library bind:view {open}/>{/if}
  {#if !year&&group==='extras'}<Finds bind:view bind:art={lent} {open}/>{/if}
  {#if !year&&group==='hosts'}<Hosts bind:view bind:art={lent} {open}/>{/if}
  {#if !year&&group==='serials'}<Serials bind:view bind:art={lent}/>{/if}
  {#each !chosen&&(year||group!=='films'||!view)?rows:[] as row (group+year+row.name)}
    <Shelf row={{name:row.name,items:row.items.map(line),look:row.items[0].sound?'square':'wide',...(year||!row.total?{}:{more:{label:'All '+row.total.toLocaleString(),go:()=>{view=slug(row.name);scrollTo({top:0,behavior:'instant'})}}})}} {open}/>
  {/each}
{/if}
<style>
  .head{display:flex;flex-wrap:wrap;gap:10px;margin:18px var(--pad) 22px}
  .roof{height:clamp(66px,7vw,92px)}
  form{display:flex!important;flex-flow:row!important;gap:8px;width:100%!important;max-width:560px!important;margin:0!important;padding:0!important;border:0!important;background:none!important}
  form input{flex:1!important;width:auto!important;margin:0!important;min-width:0;min-height:50px;box-sizing:border-box;padding:0 15px;border:2px solid #ffffff4d;border-radius:0;background:#0d0a08b3;color:inherit;font:600 17px/1 var(--face);appearance:none}
  form input:focus-visible{outline:0;border-color:var(--hot)}
  form button{flex:none!important;min-width:54px;padding:0!important}
  .go{display:flex;flex-wrap:wrap;gap:10px;margin:10px var(--pad) 26px}
  .follow{margin:10px var(--pad) 4px}
  .followed{margin:0 var(--pad) 34px}
  .followed h2{margin:0 0 12px}
  .followed ul{list-style:none;display:flex;flex-wrap:wrap;gap:8px;margin:0;padding:0}
  .followed li{display:flex;border:2px solid #ffffff4d}
  .followed button{all:unset;box-sizing:border-box;display:grid;place-items:center;min-height:42px;padding:0 13px;font-size:15px;font-weight:700;cursor:pointer}
  .followed button+button{padding:0 11px;border-left:2px solid #ffffff4d}
  .followed button:disabled{cursor:default}
  .followed button:not(:disabled):hover{color:var(--hot)}
  .followed button:focus-visible{outline:2px solid var(--hot);outline-offset:2px}
  .dial{display:grid;grid-template-columns:48px auto 48px;justify-content:start;align-items:center;gap:6px 14px;margin:20px var(--pad) 26px;max-width:520px}
  .dial strong{font:900 clamp(74px,12vw,150px)/.8 var(--face);font-stretch:112%;letter-spacing:-.05em;font-variant-numeric:lining-nums tabular-nums;color:var(--hot)}
  .dial button{display:grid;place-items:center;width:48px;height:48px;padding:0;border:2px solid #ffffff4d;background:none;color:inherit;cursor:pointer}
  .dial button:hover{border-color:var(--hot)}
  .dial button:focus-visible,.dial input:focus-visible{outline:2px solid var(--hot);outline-offset:3px}
  .dial input{grid-column:1/-1;width:100%;height:44px;margin:0;padding:0;border:0;background:none;accent-color:var(--hot)}
</style>
