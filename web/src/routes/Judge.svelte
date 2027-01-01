<script module lang="ts">
  import type { Card } from './titles';
  export type Case = Card & {tag?:string;/** Why someone has to look first. */ask?:string|null;allowed?:boolean|null;/** At archive.org. */item:string};
</script>
<script lang="ts">
  // Things from the Archive that only join a shelf once someone here says so.
  import { ArrowLeft, Check, ExternalLink, X } from 'lucide-svelte';
  import Chips from './Chips.svelte';
  import { artwork } from './artwork';
  let {cases,back,noun,why,busy,judge,open,leave}:{cases:Case[];back:string;noun:string;why:Record<string,string>;busy:boolean;judge:(list:Case[],allowed:boolean)=>void;open:(i:Case)=>void;leave:()=>void}=$props();
  let which=$state('open'), many=$state(60);
  $effect(()=>{void which;many=60});
  const of=(w:string)=>cases.filter(c=>w==='open'?c.allowed==null:w==='yes'?c.allowed:c.allowed===false);
  const shown=$derived(of(which));
</script>
<section aria-label="To judge">
  <div class="head"><button class="fnoutline" onclick={leave}><ArrowLeft size={16}/> {back}</button><h2>To judge</h2></div>
  <Chips label="Decision" bind:value={which} options={[{value:'open',name:'Waiting',count:of('open').length},{value:'yes',name:'Allowed',count:of('yes').length},{value:'no',name:'Left out',count:of('no').length}]}/>
  {#if which==='open'&&shown.length>1}<button class="fnoutline every" disabled={busy} onclick={()=>{if(confirm('Allow all '+shown.length+' '+noun+'?'))judge(shown,true)}}>Allow all {shown.length}</button>{/if}
  <ul>{#each shown.slice(0,many) as c (c.id)}<li>
    <button class="art" class:wide={c.kind==='archive'} aria-label={c.title} onclick={()=>open(c)}><span>{c.title}</span>{#if c.poster}<img src={c.poster} alt="" loading="lazy" referrerpolicy="no-referrer"/>{:else}<img hidden use:artwork={c} alt="" referrerpolicy="no-referrer"/>{/if}</button>
    <div><strong>{c.title}</strong><small>{c.tag}</small>{#if c.ask}<small>{why[c.ask]}</small>{/if}
      <a href={'https://archive.org/details/'+c.item} target="_blank" rel="noreferrer">archive.org <ExternalLink size={14}/></a>
      <span class="say">
        {#if c.allowed!==true}<button disabled={busy} onclick={()=>judge([c],true)}><Check size={16}/> Allow</button>{/if}
        {#if c.allowed!==false}<button disabled={busy} onclick={()=>judge([c],false)}><X size={16}/> Leave out</button>{/if}
      </span>
    </div></li>{:else}<li class="none">{cases.length?'Nothing here.':'Looking…'}</li>{/each}</ul>
  {#if shown.length>many}<div class="fninfo"><button class="fnoutline" onclick={()=>many+=60}>Show more</button></div>{/if}
</section>
<style>
  .head{display:flex;flex-wrap:wrap;align-items:center;gap:10px;margin:18px var(--pad) 22px}
  .head h2{margin:0}
  .every{margin:12px var(--pad) 0}
  ul{list-style:none;margin:22px var(--pad) 44px;padding:0;display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,330px),1fr));gap:22px 26px}
  li{display:grid;grid-template-columns:104px 1fr;gap:16px;align-items:start}
  li.none{display:block}
  .art{all:unset;position:relative;display:grid;place-items:center;width:104px;aspect-ratio:2/3;background:#ffffff14;cursor:pointer;overflow:hidden}
  .art.wide{aspect-ratio:4/3}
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
