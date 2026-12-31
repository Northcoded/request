<script lang="ts">
  // Five things worth a look today, one at a time, each laid out as a sheet of its own stills.
  import { Play } from 'lucide-svelte';
  import { follow } from './titles';
  import { nameOf, wholeAt, type Find, type Whole } from './archive.svelte';
  import { featured } from './featured';
  let {open}:{open:(i:Find)=>void}=$props();
  const five=featured(new Date());
  let n=$state(0), gone=$state.raw<string[]>([]), known=$state.raw<Record<string,Whole>>({});
  const here=$derived(five.filter(f=>!gone.includes(f.id))), now=$derived(here[Math.min(n,here.length-1)]), whole=$derived(now&&known[now.id]);
  $effect(()=>{
    const id=now?.id;
    if(!id)return;
    return follow(wholeAt(nameOf(id)),v=>known={...known,[id]:v},e=>{if(e.message==='404')gone=[...gone,id]});
  });
  const stills=$derived.by(()=>{
    const all=whole?.files[whole.first]?.scenes??[];
    return all.length<=12?all:Array.from({length:12},(_,i)=>all[Math.floor((i+.5)*all.length/12)]);
  });
  const minutes=$derived(Math.round((whole?.files[whole.first]?.seconds??0)/60));
</script>
{#if now}<section class="featured" aria-label="Featured">
  <h2>Featured</h2>
  <button class="sheet" onclick={()=>open(now)}>
    <span class="stills" aria-hidden="true">{#each {length:12} as _,i (i)}<i>{#if stills[i]}{#key stills[i][1]}<img src={stills[i][1]} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/key}{/if}</i>{/each}</span>
    <strong>{now.title}</strong>
    <small><Play size={15} fill="currentColor"/>{[now.year,minutes?minutes+' min':''].filter(Boolean).join(' · ')}</small>
  </button>
  <div class="five">{#each here as f,i (f.id)}<button aria-pressed={f===now} onclick={()=>n=i}>{f.title}</button>{/each}</div>
</section>{/if}
<style>
  .featured{margin:22px var(--pad) 36px}
  h2{margin:0 0 12px}
  .sheet{all:unset;display:block;width:100%;cursor:pointer}
  .stills{display:grid;grid-template-columns:repeat(6,1fr);gap:3px;background:#000;border:3px solid #000}
  .stills i{aspect-ratio:4/3;overflow:hidden;background:#ffffff0d}
  .stills img{display:block;width:100%;height:100%;object-fit:cover;animation:in .4s both}
  .stills img:global([hidden]){display:none}
  @keyframes in{from{opacity:0}}
  .sheet strong{display:block;margin:16px 0 8px;font:900 clamp(34px,5vw,84px)/.92 var(--face);font-stretch:112%;letter-spacing:-.035em;text-transform:uppercase;text-wrap:balance;overflow-wrap:anywhere}
  .sheet small{display:flex;align-items:center;gap:8px;font-size:17px;font-weight:700;color:var(--hot)!important}
  .sheet:hover strong{color:var(--hot)}
  .sheet:focus-visible{outline:3px solid var(--hot);outline-offset:5px}
  .five{display:flex;gap:7px;overflow-x:auto;scrollbar-width:none;margin:18px calc(var(--pad)*-1) 0;padding:3px var(--pad)}
  .five button{all:unset;flex:none;min-height:44px;box-sizing:border-box;padding:0 14px;display:flex;align-items:center;border:2px solid #ffffff4d;font-size:15px;font-weight:700;white-space:nowrap;cursor:pointer}
  .five button:hover{border-color:var(--hot)}
  .five button[aria-pressed=true]{background:var(--ink);border-color:var(--ink);color:var(--bg)}
  .five button:focus-visible{outline:2px solid var(--hot);outline-offset:2px}
  @media(max-width:700px){.stills{grid-template-columns:repeat(4,1fr)}}
  @media(prefers-reduced-motion:reduce){.stills img{animation:none}}
</style>
