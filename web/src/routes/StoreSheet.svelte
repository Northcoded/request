<script module lang="ts">
  export type Panel = 'ask'|'bring'|'mine'|'decor'|'frame';
</script>
<script lang="ts">
  // What comes up over the store: somebody who wants a film, the film you bring in, paint, and pictures for the walls.
  import { Search, Star, X } from 'lucide-svelte';
  import { printable } from './shelfWindow';
  import { dayOf, shop, type Bring, type Decor, type Known, type Mood } from './shop.svelte';
  let {panel=$bindable(),frame,home,advise}:{panel:Panel|undefined;frame:number;home:Known[];advise:(id:number)=>void}=$props();
  const s=$derived(shop.now!);
  const MOODS:Record<Mood,string>={old:'something from before 1988',new:'something from the last fifteen years',loved:'one that everybody agrees on',odd:'one nobody else has heard of'};
  const VERDICT={smash:'Smash',hit:'Hit',steady:'Fine',flop:'Flop'};
  let films=$state.raw<Bring[]>(), failed=$state(false), q=$state(''), pick=$state.raw<Bring>(), many=$state(60);
  $effect(()=>{
    if(panel!=='bring'||films)return;
    failed=false;
    shop.bringable(home).then(f=>films=f,()=>failed=true);
  });
  $effect(()=>{void panel;q='';pick=undefined;many=60});
  const found=$derived((films??[]).filter(f=>!q.trim()||f.title.toLowerCase().includes(q.trim().toLowerCase())));
  const tapes=$derived(s.tapes.filter(t=>!q.trim()||t.title.toLowerCase().includes(q.trim().toLowerCase())).sort((a,b)=>Number(b.pick)-Number(a.pick)||b.demand-a.demand));
  const KINDS:[Decor['kind'],string][]=[['walls','Walls'],['carpet','Floor'],['sign','Sign'],['thing','Things']];
  let kind=$state<Decor['kind']>('walls');
  const on=(d:Decor)=>d.kind==='thing'?d.own:s.look[d.kind]===d.id;
  const cover=(p:string|null,size='w185')=>printable(p??undefined,size), missing=(e:Event)=>(e.currentTarget as HTMLElement).setAttribute('hidden','');
  async function bring(){
    const f=pick!;
    if(await shop.act({do:'bring',id:f.id,title:f.title,year:f.year,poster:f.poster,genres:f.genres})){panel=undefined;films=undefined}
  }
  const tally=$derived((['smash','hit','steady','flop'] as const).map(v=>[v,s.brought.filter(b=>b.verdict===v).length] as const));
</script>
{#snippet box(p:string|null,title:string)}<span class="box"><b>{title}</b>{#if cover(p)}<img src={cover(p)} alt="" loading="lazy" onerror={missing}/>{/if}</span>{/snippet}
<svelte:window onkeydown={e=>{if(e.key==='Escape')panel=undefined}}/>
<div class="sheet" class:tall={panel==='bring'||panel==='frame'} role="dialog" aria-label={panel==='ask'?s.ask?.who:panel==='decor'?'Decorate':panel==='frame'?'Pick a picture':'Your film'}>
  <button class="shut" aria-label="Close" onclick={()=>panel=undefined}><X size={20}/></button>
  {#if panel==='ask'&&s.ask}
    <h2>{s.ask.who}</h2>
    <p>{s.aisles[s.ask.loves]}, please. And {MOODS[s.ask.mood]}.</p>
    <div class="three">{#each s.ask.options as o (o.id)}<button disabled={shop.busy} onclick={()=>advise(o.id)}>{@render box(o.poster,o.title)}<strong>{o.title}</strong></button>{/each}</div>
  {:else if panel==='mine'&&s.mine}
    <h2>{s.mine.title}</h2>
    <p>Out {s.mine.rented===1?'once':s.mine.rented+' times'} so far. The verdict comes on {dayOf(s.mine.until)}.</p>
  {:else if panel==='bring'&&pick}
    <div class="chosen">{@render box(pick.poster,pick.title)}<div><h2>{pick.title}</h2><p>{pick.year} · {s.aisles[pick.aisle]} · {pick.lists===1?'On 1 list':pick.lists?'On '+pick.lists+' lists':'On no list'}</p><b class="hunch">{pick.hunch}</b>
      <div class="go"><button class="fnaction" disabled={shop.busy} onclick={bring}>Put it on the stand</button><button class="fnoutline" onclick={()=>pick=undefined}>Another one</button></div></div></div>
  {:else if panel==='bring'}
    <h2>Bring a film</h2>
    {#if s.brought.length}<p class="tally">{#each tally as [v,n] (v)}{#if n}<span class={v}>{n} {VERDICT[v].toLowerCase()}</span>{/if}{/each}</p>{/if}
    {@render find()}
    {#if failed}<p>Your films can’t be reached right now.</p>{:else if !films}<p role="status">Looking through your films…</p>
    {:else if !films.length}<p>Rate or watch a film first. Anything you’ve rated, watched or have at home can go on the stand.</p>
    {:else}<ul>{#each found.slice(0,many) as f (f.id)}<li><button onclick={()=>pick=f}>{@render box(f.poster,f.title)}<strong>{f.title}</strong><small>{#if f.halves}<Star size={12} fill="currentColor"/>{f.halves/2}{' · '}{/if}{f.hunch}</small></button></li>{/each}</ul>
      {#if found.length>many}<button class="fnoutline" onclick={()=>many+=120}>Show more</button>{/if}{/if}
  {:else if panel==='frame'}
    <h2>For this frame</h2>{@render find()}
    <ul>{#if s.look.posters[frame]}<li><button onclick={async()=>{if(await shop.act({do:'hang',frame,id:0}))panel=undefined}}><span class="box none"><X size={30}/></span><strong>Take it down</strong></button></li>{/if}
      {#each tapes.slice(0,many) as t (t.id)}<li><button disabled={shop.busy} onclick={async()=>{if(await shop.act({do:'hang',frame,id:t.id}))panel=undefined}}>{@render box(t.poster,t.title)}<strong>{t.title}</strong></button></li>{/each}</ul>
    {#if tapes.length>many}<button class="fnoutline" onclick={()=>many+=120}>Show more</button>{/if}
  {:else if panel==='decor'}
    <div class="tabs" role="tablist">{#each KINDS as [k,n] (k)}<button role="tab" aria-selected={kind===k} onclick={()=>kind=k}>{n}</button>{/each}<b>${s.cash.toLocaleString('en')}</b></div>
    <div class="row">{#each s.decor.filter(d=>d.kind===kind) as d (d.id)}<button class="swatch {d.kind}-{d.id}" class:on={on(d)} disabled={shop.busy||!d.own&&s.cash<d.price||d.kind==='thing'&&d.own} onclick={()=>shop.act({do:'decorate',kind:d.kind,name:d.id})}><i></i><strong>{d.name}</strong><small>{on(d)?'In the store':d.own?'Yours':'$'+d.price}</small></button>{/each}</div>
  {/if}
  {#if shop.error}<p class="oops" role="alert">{shop.error}</p>{/if}
</div>
{#snippet find()}<label class="find"><Search size={18}/><input bind:value={q} maxlength="80" placeholder="Find a film" aria-label="Find a film"/></label>{/snippet}
<style>
  .sheet{position:absolute;z-index:6;left:50%;translate:-50% 0;bottom:0;box-sizing:border-box;width:min(100%,680px);max-height:min(74svh,640px);overflow:auto;overscroll-behavior:contain;padding:20px var(--edge) calc(20px + env(safe-area-inset-bottom));background:#120e18f5;color:#fff6ea;animation:rise .28s cubic-bezier(.2,.9,.3,1) both}
  .sheet.tall{height:min(82svh,760px);max-height:none}
  @keyframes rise{from{translate:-50% 40px;opacity:0}}
  .shut{all:unset;cursor:pointer;position:sticky;float:right;top:0;z-index:2;display:grid;place-items:center;width:44px;height:44px;margin:-8px -8px 0 8px;background:#120e18}
  .sheet button:focus-visible{outline:3px solid #ffb24d;outline-offset:2px}
  .sheet :is(h2,p,strong,small,b){background:none;padding:0;color:inherit;margin:0;text-transform:none}
  .sheet h2{font:900 clamp(25px,6.4vw,34px)/1 var(--face)!important;font-stretch:96%!important;letter-spacing:-.02em;color:#ffb24d!important;background:none!important;padding:0!important}
  .sheet p{margin:8px 0 14px;font-size:17px;line-height:1.4;font-weight:600}
  .box{position:relative;display:grid;place-items:center;aspect-ratio:2/3;overflow:hidden;background:#3a1f33}
  .box b{font-size:12px;font-weight:800;line-height:1.05;padding:5px;text-align:center;overflow-wrap:anywhere}.box img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover}.none{background:#ffffff14}
  .three{display:grid;grid-template-columns:repeat(3,1fr);gap:12px;max-width:460px}
  .three button,ul button{all:unset;box-sizing:border-box;width:100%;cursor:pointer;display:grid;gap:6px;align-content:start;min-width:0}
  .three button:hover .box,ul button:hover .box{outline:3px solid #ffb24d}
  .three strong,ul strong{font-size:15px;font-weight:800;line-height:1.15;overflow-wrap:anywhere}
  .sheet button:disabled{opacity:.45;cursor:default}
  .sheet ul{list-style:none;margin:0;padding:0;display:grid;grid-template-columns:repeat(auto-fill,minmax(96px,1fr));gap:16px 11px}
  .sheet small{display:block;font-size:13px;font-weight:650;line-height:1.25;opacity:.85}.sheet ul small :global(svg){vertical-align:-1px;margin-right:3px;color:#ffb24d}
  .tall h2{min-height:38px}.find{clear:both;display:flex;align-items:center;gap:9px;min-height:46px;margin:12px 0 16px;padding-left:12px;border:2px solid #ffffff4d;font-size:16px}.find:focus-within{border-color:#ffb24d}
  .find input{all:unset;flex:1;min-width:0;height:46px;font-size:17px}
  .chosen{display:grid;grid-template-columns:minmax(96px,170px) 1fr;gap:18px;align-items:start}
  .hunch{display:inline-block;background:#ff4f93!important;color:#180a14!important;padding:7px 11px 8px!important;font-size:18px;font-weight:900;font-stretch:86%}
  .go{display:flex;flex-wrap:wrap;gap:8px;margin-top:18px}
  .tally{display:flex;flex-wrap:wrap;gap:6px}.tally span{padding:5px 9px 6px;color:#120e18;font-weight:800;font-size:15px;line-height:1}
  .smash{background:#ff4f93}.hit{background:#4fd685}.steady{background:#cfc4b8}.flop{background:#8c93a8}
  .tabs{display:flex;gap:4px 18px;align-items:center;margin-right:52px}.tabs button{all:unset;cursor:pointer;min-height:44px;display:flex;align-items:center;font-size:17px;font-weight:800;opacity:.65;border-bottom:3px solid transparent}.tabs [aria-selected=true]{opacity:1;border-color:#ffb24d}.tabs b{margin-left:auto;font-size:20px;font-weight:900;font-stretch:84%}
  .row{display:flex;gap:10px;overflow-x:auto;scrollbar-width:none;margin:14px calc(var(--edge)*-1) 0;padding:3px var(--edge)}
  .swatch{all:unset;cursor:pointer;flex:0 0 112px;display:grid;gap:5px;align-content:start}.swatch i{display:block;height:74px;background:var(--a,#33353d);outline:1px solid #ffffff22;outline-offset:-1px}.swatch.on i{outline:4px solid #ffb24d;outline-offset:-4px}.swatch strong{font-size:15px;font-weight:800;line-height:1.15}
  .walls-midnight{--a:#3d5190}.walls-berry{--a:#8f3470}.walls-teal{--a:#2a8285}.walls-mustard{--a:#a87a22}.walls-forest{--a:#397250}.walls-brick{--a:#a04331}
  .carpet-checker{--a:repeating-conic-gradient(#17181c 0 25%,#d9d2c2 0 50%) 0 0/37px 37px}.carpet-arcade{--a:radial-gradient(circle at 20% 30%,#d23c8a 0 7px,#0000 8px),radial-gradient(circle at 70% 65%,#2f9c96 0 9px,#0000 10px),linear-gradient(60deg,#0000 46%,#d8902c 47% 52%,#0000 53%),#1a0d2b}.carpet-stars{--a:radial-gradient(#ffcf6b 0 3px,#0000 4px) 0 0/29px 25px,#0c1030}.carpet-waves{--a:repeating-linear-gradient(170deg,#123c47 0 9px,#2b8a86 9px 14px,#123c47 14px 20px,#d9793b 20px 25px)}.carpet-plain{--a:#6e1a22}
  .sign-candy{--a:linear-gradient(90deg,#ff3f9c 50%,#ffae45 0)}.sign-ice{--a:linear-gradient(90deg,#4fb4ff 50%,#e8f4ff 0)}.sign-slime{--a:linear-gradient(90deg,#63ff7a 50%,#a06bff 0)}.sign-fire{--a:linear-gradient(90deg,#ff3b2e 50%,#ff9a2e 0)}
  .thing-arcade{--a:linear-gradient(#b3212f 24%,#1d2a5c 0)}.thing-couch{--a:linear-gradient(#17181d 40%,#8a3a2b 0)}.thing-plants{--a:linear-gradient(#3d7d3f 62%,#c96f3b 0)}.thing-gumball{--a:radial-gradient(circle at 50% 36%,#ffd24d 0 17px,#b01f2c 18px 21px,#17181d 22px)}.thing-lights{--a:radial-gradient(#ffb24d 0 4px,#0000 9px) 0 0/28px 25px,#17181d}.thing-cutout{--a:radial-gradient(circle at 50% 38%,#e9a23b 0 22px,#17181d 23px)}
  .oops{color:#ff9ab0!important}
  @media(prefers-reduced-motion:reduce){.sheet{animation:none}}
</style>
