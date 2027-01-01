<script lang="ts">
  // What the Archive has that goes with films: a tile for each kind, shelves inside it, and all of one shelf.
  import { ArrowLeft } from 'lucide-svelte';
  import Judge, { type Case } from './Judge.svelte';
  import Shelf from './Shelf.svelte';
  import { appFetch } from './session';
  import { KINDS, lookOf, type Find, type Goods } from './archive.svelte';
  let {view=$bindable(''),art=$bindable([]),open}:{/** A kind, and after a dot one of its shelves or "judge". */view?:string;/** For the banner. */art?:string[];open:(i:Find)=>void}=$props();
  type Row = {id:string;name:string;total:number;items:Find[];more?:boolean};
  type Tile = {kind:Goods;total:number;art:string[]};
  const kind=$derived(view.split('.')[0] as Goods|''), shelf=$derived(view.slice(kind.length+1));
  let tiles=$state.raw<Tile[]>([]), rows=$state.raw<Row[]>([]), of=$state(''), waiting=$state(0), whole=$state.raw<Row>(), cases=$state.raw<Case[]>([]);
  let failed=$state(false), busy=$state(false), tries=$state(0), page=0, typed=$state(''), q=$state('');
  let later:ReturnType<typeof setTimeout>|undefined;
  async function ask<T>(path:string):Promise<T>{
    const r=await appFetch('/api/v1/archive/finds/'+path);
    if(!r.ok)throw new Error(String(r.status));
    return r.json();
  }
  const sheet=(n:number)=>ask<Row>(kind+'/shelf/'+encodeURIComponent(shelf)+'?'+new URLSearchParams({page:String(n),q}));
  $effect(()=>{void view;typed='';q=''});
  $effect(()=>{
    void tries;
    const k=kind, s=shelf, words=q;
    let live=true;
    failed=false;page=0;
    const load=!k?ask<Tile[]>('all').then(v=>{if(live){tiles=v;art=v.flatMap(t=>t.art).slice(0,24)}})
      :s==='judge'?ask<Case[]>(k+'/judge').then(v=>{if(live)cases=v})
      :s?sheet(0).then(v=>{if(live&&q===words)whole=v})
      :ask<{rows:Row[];waiting:number}>(k).then(v=>{if(live){rows=v.rows;of=k;waiting=v.waiting;art=v.rows.flatMap(r=>r.items.slice(0,4).map(i=>i.poster!)).filter(Boolean).slice(0,24)}});
    load.catch(()=>{if(live)failed=true});
    return ()=>{live=false};
  });
  async function rest(){
    if(!whole)return;
    busy=true;
    const was=view, words=q;
    try{const next=await sheet(page+1);if(view===was&&q===words){page++;whole={...next,items:[...whole.items,...next.items]}}}catch{failed=true}finally{busy=false}
  }
  const go=(to:string)=>{view=to;scrollTo({top:0,behavior:'instant'})};
  const WHY={clip:'Shorter than the whole thing',mention:'The film is only mentioned, so it may be a trailer or an ad',name:'It may only share its name with the film',home:'This may be the studio’s own page'};
  async function judge(list:Case[],allowed:boolean){
    busy=true;failed=false;
    const before=cases, ids=new Set(list.map(c=>c.id));
    cases=cases.map(c=>ids.has(c.id)?{...c,allowed}:c);
    try{
      const r=await appFetch('/api/v1/archive/finds/judge',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({items:list.map(c=>c.item),allowed})});
      if(!r.ok)throw new Error();
    }catch{cases=before;failed=true}finally{busy=false}
  }
</script>
{#if failed}<div class="fninfo" role="status">That didn’t work. <button onclick={()=>tries++}>Try again</button></div>{/if}
{#if !kind}
  <ul class="kinds">{#each tiles.filter(t=>t.kind in KINDS) as t (t.kind)}<li><button onclick={()=>go(t.kind)}>
    <span>{#each t.art.slice(0,3) as src (src)}<img {src} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.remove()}/>{/each}</span>
    <strong>{KINDS[t.kind].name}</strong><small>{t.total.toLocaleString()}</small></button></li>{/each}</ul>
{:else if shelf==='judge'}
  <Judge {cases} back={KINDS[kind]?.name??'Back'} noun="finds" why={WHY} {busy} {judge} open={i=>open(i as unknown as Find)} leave={()=>go(kind)}/>
{:else if shelf}
  <div class="head"><button class="fnoutline" onclick={()=>go(kind)}><ArrowLeft size={16}/> {KINDS[kind]?.name}</button>
    <input type="search" bind:value={typed} oninput={()=>{clearTimeout(later);later=setTimeout(()=>q=typed.trim(),250)}} aria-label="Find a title" placeholder="Find a title"/></div>
  {#if whole?.id===shelf}<Shelf row={{name:whole.name+' · '+whole.total.toLocaleString(),items:whole.items,look:'grid'}} {open}/>
    {#if whole.more}<div class="fninfo"><button class="fnoutline" disabled={busy} onclick={rest}>{busy?'Loading…':'Show more'}</button></div>{/if}{/if}
{:else}
  <div class="head"><button class="fnoutline" onclick={()=>go('')}><ArrowLeft size={16}/> Movie extras</button><h2>{KINDS[kind]?.name}</h2>
    {#if waiting&&of===kind}<button class="fnoutline" onclick={()=>go(kind+'.judge')}>{waiting.toLocaleString()} to judge</button>{/if}</div>
  {#each of===kind?rows:[] as r (r.id)}<Shelf row={{name:r.name,items:r.items,look:lookOf(kind),more:{label:'All '+r.total.toLocaleString(),go:()=>go(kind+'.'+r.id)}}} {open}/>{/each}
{/if}
<style>
  .head{display:flex;flex-wrap:wrap;align-items:center;gap:10px 16px;margin:18px var(--pad) 22px}
  h2{margin:0;flex:1}
  input{flex:1;max-width:340px;min-width:180px;min-height:46px;box-sizing:border-box;margin:0;padding:0 14px;border:2px solid #ffffff4d;border-radius:0;background:#0d0a08b3;color:inherit;font:600 16px/1 var(--face);appearance:none}
  input:focus-visible{outline:0;border-color:var(--hot)}
  .kinds{list-style:none;margin:20px var(--pad) 50px;padding:0;display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,clamp(158px,24vw,330px)),1fr));gap:clamp(10px,1.2vw,18px)}
  .kinds button{all:unset;box-sizing:border-box;position:relative;display:flex;flex-direction:column;justify-content:flex-end;width:100%;aspect-ratio:4/3;padding:clamp(10px,1.2vw,18px);overflow:hidden;background:#1a120d;cursor:pointer}
  .kinds button:is(:hover,:focus-visible){outline:3px solid var(--hot);outline-offset:2px}
  .kinds span{position:absolute;inset:0;display:grid;grid-auto-flow:column;grid-auto-columns:1fr}
  .kinds span:after{content:"";position:absolute;inset:0;background:linear-gradient(#0000 20%,#000000d9 88%)}
  .kinds img{width:100%;height:100%;min-width:0;object-fit:cover;transition:transform .5s}
  .kinds button:hover img{transform:scale(1.05)}
  .kinds strong{position:relative;font:900 clamp(21px,2.3vw,36px)/1 var(--face);font-stretch:82%;overflow-wrap:anywhere}
  .kinds small{position:relative;margin-top:5px;font-size:15px;color:inherit!important;font-variant-numeric:tabular-nums}
  @media(max-width:700px){h2{order:3;flex:1 0 100%}}
  @media(prefers-reduced-motion:reduce){.kinds img{transition:none}}
</style>
