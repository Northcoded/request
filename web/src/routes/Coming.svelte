<script lang="ts">
  // What comes out in the next months, day by day, and one button to get it then.
  import { onMount } from 'svelte';
  import { Check, Plus } from 'lucide-svelte';
  import Banner from './Banner.svelte';
  import Chips from './Chips.svelte';
  import { arrive } from './motion';
  import { allowed, waits, type Kind, type Soon } from './soon.svelte';
  let {items,kind=$bindable(''),problem,loading,films,open,has,want,stop,said,back}:{items:Record<Kind,Soon[]>;kind?:string;problem:boolean;loading:boolean;/** Movies and shows can be requested here. */films:boolean;
    open:(i:Soon)=>void;has:(i:Soon)=>boolean;want:(i:Soon)=>Promise<void>;stop:(i:Soon)=>Promise<void>;said:(i:Soon)=>string|undefined;back:()=>void}=$props();
  onMount(()=>void waits.load());
  let busy=$state('');
  const local=(d:Date)=>d.getFullYear()+'-'+String(d.getMonth()+1).padStart(2,'0')+'-'+String(d.getDate()).padStart(2,'0');
  const today=local(new Date()), week=local(new Date(Date.now()+6*864e5));
  const kinds:Kind[]=['movie','tv','book'];
  const all=$derived((kinds.includes(kind as Kind)?items[kind as Kind]:kinds.flatMap(k=>items[k])).filter(i=>i.day>=today).toSorted((a,b)=>a.day.localeCompare(b.day)||Number(!!b.yours)-Number(!!a.yours)));
  const yours=$derived(all.filter(i=>i.yours));
  const month=(d:string)=>new Date(d+'T12:00').toLocaleDateString([],{month:'long',...(d.slice(0,4)===today.slice(0,4)?{}:{year:'numeric'})});
  const groups=$derived.by(()=>{
    const out:{name:string;items:Soon[]}[]=[];
    for(const i of all){
      if(i.yours)continue;
      const name=i.day<=week?'This week':month(i.day);
      if(out.at(-1)?.name!==name)out.push({name,items:[]});
      out.at(-1)!.items.push(i);
    }
    return [...(yours.length?[{name:'By authors you have',items:yours}]:[]),...out];
  });
  const art=$derived(all.map(i=>i.poster).filter((p):p is string=>!!p).slice(0,24));
  const many=(n:number,one:string)=>n?n+' '+one+(n===1?'':'s'):'';
  const waiting=(i:Soon)=>i.kind==='book'?!!waits.of(i):has(i);
  const word=(i:Soon)=>i.kind==='tv'?'Follow':'Get it when it’s out';
  const told=(i:Soon)=>i.kind==='book'?(answered===i.id?waits.said:''):said(i);
  let answered=$state('');
  async function press(i:Soon){
    if(busy)return;
    const on=waiting(i);
    if(i.kind==='book'&&!on&&!allowed(i.title))return;
    busy=i.id;answered=i.id;
    if(i.kind==='book'){const w=waits.of(i);await (w?waits.drop(w):waits.add(i))}
    else await (on?stop(i):want(i));
    busy='';
  }
</script>
<Banner name="Coming soon" {art} facts={[many(items.movie.length,'movie'),many(items.tv.length,'show'),many(items.book.length,'book')]} back={{label:'Home',go:back}}>{''}</Banner>
<Chips label="Kind" bind:value={kind} options={[{value:'',name:'Everything'},{value:'movie',name:'Movies'},{value:'tv',name:'TV shows'},{value:'book',name:'Audiobooks'}]}/>
{#if !all.length}<div class="fninfo" role="status">{loading?'Looking ahead…':problem?'Some sources aren’t answering. Try again shortly.':'No dates yet.'}</div>{/if}
{#each groups as g (g.name)}<section aria-label={g.name}>
  <h2>{g.name}</h2>
  <ul>{#each g.items as i (i.id)}{@const on=waiting(i)}<li>
    <button class="art" onclick={()=>open(i)} aria-label={i.title}>{#if i.poster}<img use:arrive src={i.poster} alt="" loading="lazy" referrerpolicy="no-referrer" class:square={i.kind==='book'} onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/if}</button>
    <div>
      <time datetime={i.day}>{new Date(i.day+'T12:00').toLocaleDateString([],{month:'short',day:'numeric'})}</time>
      <strong>{i.title}</strong>
      <small>{[i.tag,i.kind==='book'?i.series:''].filter(Boolean).join(' · ')}</small>
      {#if films||i.kind==='book'}<button class="get" class:on aria-pressed={on} disabled={!!busy} onclick={()=>press(i)}>{#if on}<Check size={16}/> {i.kind==='tv'?'Following':'Waiting for it'}{:else}<Plus size={16}/> {busy===i.id?'One moment…':word(i)}{/if}</button>{/if}
      {#if told(i)}<p role="status">{told(i)}</p>{/if}
    </div>
  </li>{/each}</ul>
</section>{/each}
<style>
  section{margin:26px var(--pad) 40px}
  h2{margin:0 0 14px}
  ul{list-style:none;margin:0;padding:0;display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,330px),1fr));gap:22px 26px}
  li{display:grid;grid-template-columns:104px 1fr;gap:16px;align-items:start;min-width:0}
  .art{all:unset;display:grid;width:104px;aspect-ratio:2/3;background:#ffffff0d;cursor:pointer;overflow:hidden}
  .art:has(.square){aspect-ratio:1}
  .art img{width:100%;height:100%;object-fit:cover;display:block}
  .art img:global([hidden]){display:none}
  .art:focus-visible{outline:3px solid var(--hot);outline-offset:3px}
  li div{display:grid;gap:4px;justify-items:start;min-width:0}
  time{font:900 30px/.95 var(--face);font-stretch:84%;letter-spacing:-.02em;color:var(--hot);font-variant-numeric:lining-nums tabular-nums}
  strong{font-size:18px;font-weight:800;line-height:1.15;overflow-wrap:anywhere;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:3;line-clamp:3;overflow:hidden}
  small{font-size:15px;color:inherit;opacity:.75;line-height:1.3}
  .get{all:unset;box-sizing:border-box;display:flex;align-items:center;gap:7px;min-height:44px;margin-top:6px;padding:0 13px;border:2px solid #ffffff4d;font-size:15px;font-weight:700;cursor:pointer}
  .get:hover{border-color:var(--hot)}
  .get:focus-visible{outline:2px solid var(--hot);outline-offset:2px}
  .get.on{background:var(--ink);border-color:var(--ink);color:var(--bg)}
  .get:disabled{cursor:default;opacity:.7}
  p{margin:4px 0 0;font-size:15px;line-height:1.35}
</style>
