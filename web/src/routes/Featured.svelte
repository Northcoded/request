<script lang="ts">
  // Something worth a look today: it plays without sound, big enough to see what it is. Four more are a tap away.
  import { Play } from 'lucide-svelte';
  import { follow } from './titles';
  import { nameOf, wholeAt, type Find, type Whole } from './archive.svelte';
  import { featured } from './featured';
  let {open}:{open:(i:Find)=>void}=$props();
  // The one in colour first. A hundred-year-old film is for who asks for it.
  const five=featured(new Date()).sort((a,b)=>Number((b.year??0)>=1955)-Number((a.year??0)>=1955));
  let n=$state(0), gone=$state.raw<string[]>([]), known=$state.raw<Record<string,Whole>>({}), video=$state<HTMLVideoElement>(), moving=$state(false);
  const here=$derived(five.filter(f=>!gone.includes(f.id))), now=$derived(here[Math.min(n,here.length-1)]), whole=$derived(now&&known[now.id]);
  $effect(()=>{
    const id=now?.id;
    if(!id)return;
    return follow(wholeAt(nameOf(id)),v=>known={...known,[id]:v},e=>{if(e.message==='404')gone=[...gone,id]});
  });
  const part=$derived(whole?.files[whole.first]), minutes=$derived(Math.round((part?.seconds??0)/60));
  const still=$derived.by(()=>{const s=part?.scenes??[];return s.length?s[Math.floor(s.length*.3)][1]:now?.poster});
  // Somewhere in it, past the titles.
  const from=$derived(Math.floor((part?.seconds??0)*.3));
  const quiet=typeof matchMedia!=='undefined'&&matchMedia('(prefers-reduced-motion:reduce)').matches||typeof navigator!=='undefined'&&!!(navigator as {connection?:{saveData?:boolean}}).connection?.saveData;
  $effect(()=>{
    void now;
    moving=false;
    if(!video)return;
    const look=new IntersectionObserver(([e])=>{if(e.isIntersecting)void video?.play().catch(()=>{});else video?.pause()},{threshold:.4});
    look.observe(video);
    return ()=>look.disconnect();
  });
  // The same twenty seconds again, rather than the whole film from the Archive.
  const loop=()=>{if(video&&video.currentTime>from+20)video.currentTime=from};
</script>
{#if now}<section class="featured" aria-label="Featured">
  <button class="show" onclick={()=>open(now)}>
    <span class="said"><b>Featured</b><strong>{now.title}</strong><small><Play size={16} fill="currentColor"/>{[now.year,minutes?minutes+' min':''].filter(Boolean).join(' · ')}</small></span>
    <span class="frame" aria-hidden="true">{#key now.id}
      {#if still}<img src={still} alt="" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/if}
      {#if part?.browser&&!quiet}<!-- svelte-ignore a11y_media_has_caption --><video bind:this={video} class:moving src={part.url+'#t='+from} muted playsinline preload="metadata" tabindex="-1" onplaying={()=>moving=true} ontimeupdate={loop}></video>{/if}
    {/key}</span>
  </button>
  <div class="five">{#each here as f,i (f.id)}<button aria-pressed={f===now} onclick={()=>n=i}>{f.title}</button>{/each}</div>
</section>{/if}
<style>
  .featured{margin:22px var(--pad) 42px}
  .show{all:unset;box-sizing:border-box;display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1.15fr);width:100%;min-height:clamp(260px,27vw,440px);background:#ffffff0d;cursor:pointer}
  .said{display:flex;flex-direction:column;justify-content:flex-end;align-items:flex-start;gap:12px;padding:clamp(18px,2.4vw,44px);min-width:0}
  .said b{padding:6px 9px;background:var(--ink);color:var(--bg);font:900 15px/1 var(--face);font-stretch:80%;text-transform:uppercase}
  .said strong{font:900 clamp(32px,4.2vw,76px)/.92 var(--face);font-stretch:108%;letter-spacing:-.035em;text-transform:uppercase;text-wrap:balance;overflow-wrap:anywhere}
  .said small{display:flex;align-items:center;gap:8px;font-size:17px;font-weight:700;color:var(--hot)!important}
  .show:hover strong{color:var(--hot)}
  .show:focus-visible{outline:3px solid var(--hot);outline-offset:5px}
  .frame{position:relative;overflow:hidden;background:#000;min-height:220px}
  .frame>*{position:absolute;inset:0;width:100%;height:100%;object-fit:cover}
  .frame img:global([hidden]){display:none}
  video{opacity:0;transition:opacity .6s}
  video.moving{opacity:1}
  .five{display:flex;gap:7px;overflow-x:auto;scrollbar-width:none;margin:12px calc(var(--pad)*-1) 0;padding:3px var(--pad)}
  .five button{all:unset;flex:none;min-height:44px;box-sizing:border-box;padding:0 14px;display:flex;align-items:center;border:2px solid #ffffff4d;font-size:15px;font-weight:700;white-space:nowrap;cursor:pointer}
  .five button:hover{border-color:var(--hot)}
  .five button[aria-pressed=true]{background:var(--ink);border-color:var(--ink);color:var(--bg)}
  .five button:focus-visible{outline:2px solid var(--hot);outline-offset:2px}
  @media(max-width:760px){.show{grid-template-columns:1fr}.frame{order:-1;aspect-ratio:4/3;min-height:0}.said{padding:18px}}
  @media(prefers-reduced-motion:reduce){video{transition:none}}
</style>
