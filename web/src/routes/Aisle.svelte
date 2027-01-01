<script lang="ts" module>
  export type Tape = {id:string;kind:string;title:string;year?:number;tmdb?:string;poster?:string};
  // How much room a letter takes next to an ordinary capital, so a title can be set as large as its spine allows.
  const WIDE:Record<string,number>={I:.5,J:.85,M:1.25,W:1.45,'1':.75,' ':.42,'.':.45,',':.45,"'":.42,'’':.42,'·':.45,':':.45,'!':.5,'-':.6};
  const units=(s:string)=>[...s.toUpperCase()].reduce((n,c)=>n+(WIDE[c]??(c>'\u2e7f'?1.8:1)),0);
  // Tapes were never printed by the same people. For each lettering: its largest size for one line, how much of the
  // spine's width the lines may fill together, and how wide one letter is.
  const CUTS=[[.6,.92,.63],[.46,.86,.905],[.72,.96,.55],[.78,.96,.555],[.42,.56,.715]];
  // A spine's width and the room for a title, next to its height.
  const ACROSS=.19, ALONG=.7;
  /** The words over `n` lines, as even as they get. */
  function split(words:string[],n:number):string[]{
    if(n<2)return [words.join(' ')];
    let best:string[]=[],least=Infinity;
    for(let k=1;k<=words.length-n+1;k++){
      const lines=[words.slice(0,k).join(' '),...split(words.slice(k),n-1)], most=Math.max(...lines.map(units));
      if(most<least){least=most;best=lines}
    }
    return best;
  }
  /** One, two or three lines: whichever reads best from across the store. */
  function lettering(title:string,cut:number){
    const [big,fill,wide]=CUTS[cut], words=title.split(' ').filter(Boolean);
    let size=0, lines=[title];
    for(let n=1;n<=Math.min(3,words.length||1);n++){
      const now=split(words.length?words:[title],n), fits=Math.min(ACROSS*Math.min(big,fill/n),ALONG/(Math.max(2,...now.map(units))*wide));
      if(fits>size*1.12){size=fits;lines=now}
    }
    return {size:size.toFixed(4),lines};
  }
</script>
<script lang="ts" generics="T extends Tape">
  // One aisle of the Video Store. The tapes stand by their spines. A tap slides one out, another takes it home.
  // A mouse only has to point.
  import QuickStar from './QuickStar.svelte';
  import {keyed,tapped} from './quick.svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { ages } from './ages.svelte';
  import { ahead as preload, arrive } from './motion';
  import { artwork } from './artwork';
  let {name,items,covers={},couch=false,shown='',open,near,away}:{name:string;items:T[];/** Scans of the real boxes, by the film's number. */covers?:Record<string,string>;couch?:boolean;/** Already out when someone walks in. */shown?:string;open:(i:T)=>void;near:(i:T)=>void;away:()=>void}=$props();
  const gone=new SvelteSet<string>();
  let out=$state<string>(), was=$state<string>();
  const now=$derived(out??shown);
  let later:ReturnType<typeof setTimeout>|undefined, pointing:ReturnType<typeof setTimeout>|undefined;
  function pull(i:T){
    if(now===i.id)return;
    was=now;out=i.id;near(i);
    clearTimeout(later);later=setTimeout(()=>was=undefined,520);
  }
  const press=(i:T)=>{if(now===i.id)open(i);else pull(i)};
  // The same title always looks the same: its lettering, its height, how it leans.
  const roll=(s:string)=>{let n=7;for(const c of s)n=(n*31+c.charCodeAt(0))>>>0;return n};
  // A strip of the cover is enough for a spine.
  const strip=(p?:string)=>p?.replace('/t/p/w500/','/t/p/w92/'), front=(p?:string)=>p?.replace('/t/p/w500/','/t/p/w342/');
</script>
<section class="aisle" aria-label={name}>
  <h2>{name}</h2>
  <div class="tapes" data-row={name} use:preload>
    {#each items as i,n (i.id)}
      {@const dice=roll(i.title)}
      {@const age=couch?ages.of(i):undefined}
      {@const name=lettering(i.title,dice%5)}
      <button class="fntile tape" class:out={now===i.id} class:lean={n===items.length-1&&n>2} style="--short:{dice%4*.012}" data-id={i.id}
        aria-label={now===i.id?'Take home '+i.title:i.title+(i.year?', '+i.year:'')+'. Slide it out'} aria-expanded={now===i.id}
        onclick={e=>tapped(e,i,()=>press(i))} onkeydown={e=>keyed(e,i)} onpointerenter={e=>{if(e.pointerType==='mouse')pointing=setTimeout(()=>pull(i),70)}} onpointerleave={()=>{clearTimeout(pointing);away()}}>
        <span class="case">
          <span class="edge look{dice%5}">
            {#if i.poster}<img src={strip(i.poster)} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{:else}<img hidden use:artwork={i} alt="" referrerpolicy="no-referrer"/>{/if}
            <b><span style="--size:{name.size}">{#each name.lines as line,k (k)}{#if k}<br/>{/if}{line}{/each}</span></b>
            {#if age}<i>{age}+</i>{:else if i.year}<em>{String(i.year).slice(2)}</em>{/if}
          </span>
          {#if now===i.id||was===i.id}<span class="fnart sleeve">{i.title}{#if i.kind==='movie'&&i.tmdb&&covers[i.tmdb]&&!gone.has(i.tmdb)}<img class="scan" src={covers[i.tmdb]} alt="" referrerpolicy="no-referrer" onerror={()=>gone.add(i.tmdb!)}/>{:else if i.poster}<img use:arrive src={front(i.poster)} alt="" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{:else}<img hidden use:artwork={i} alt="" referrerpolicy="no-referrer"/>{/if}<QuickStar item={i}/><u>Take it home</u></span>{/if}
        </span>
      </button>
    {/each}
  </div>
  <div class="plank"></div>
</section>
<style>
  .aisle{--h:clamp(236px,23vw,330px);--w:calc(var(--h)*.19);position:relative;margin:0 0 clamp(38px,4vw,60px)}
  h2{display:inline-block;margin:0 var(--pad) 4px!important}
  .tapes{display:flex;align-items:flex-end;gap:3px;overflow-x:auto;overflow-y:hidden;padding:26px var(--pad) 0;scrollbar-width:none}
  .tapes::-webkit-scrollbar{display:none}
  /* A shelf to stand on. */
  .plank{position:relative;height:13px;background:linear-gradient(180deg,oklch(.5 .1 330),oklch(.27 .07 330) 22%,oklch(.2 .05 330));box-shadow:0 14px 24px #0009}
  .tapes .fntile.tape{flex:none;position:relative;display:block;width:var(--w);height:calc(var(--h)*(1 - var(--short)));padding:0;overflow:visible;perspective:1000px;perspective-origin:50% 42%;transition:width .42s cubic-bezier(.2,.8,.2,1)}
  .tapes .fntile.tape.out{width:calc(var(--h)*.725);z-index:1}
  .tapes .fntile.tape.lean{margin-left:calc(var(--h)*.075)}
  .tapes .lean:not(.out) .case{transform:rotate(-6.2deg);transform-origin:0 100%}
  .tapes .tape .case{position:absolute;inset:0;width:var(--w);overflow:visible;opacity:1;white-space:normal;font-size:16px;transform-origin:100% 50%;transform-style:preserve-3d;transition:transform .42s cubic-bezier(.2,.8,.2,1)}
  .tapes .tape.out .case{transform:translate3d(calc(var(--w)*-.46),-9px,40px) rotateY(-61deg)}
  .edge{position:absolute;inset:0;display:grid;grid-template-rows:minmax(0,1fr) auto;justify-items:center;overflow:hidden;background:oklch(.3 .06 calc(var(--hue) + 40));color:#f6f3ec;backface-visibility:hidden}
  .edge:after{content:"";position:absolute;inset:0;background:linear-gradient(90deg,#ffffff3d,#fff0 9% 82%,#0007);pointer-events:none}
  .edge img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;object-position:6% 30%;filter:brightness(.58) saturate(1.35)}
  b{all:unset;position:relative;display:grid;place-items:center;min-height:0;height:100%;box-sizing:border-box;padding:11px 0}
  b span{writing-mode:vertical-rl;text-orientation:sideways;text-align:center;white-space:nowrap;font:900 calc(var(--h)*var(--size))/1 var(--face);font-stretch:80%;letter-spacing:-.01em;text-transform:uppercase;text-shadow:0 1px 5px #000b}
  .look1 b span{font-stretch:118%;letter-spacing:.01em;color:var(--hot)}
  .look2{background:#f6f3ec}.look2 img{height:58%;inset:auto 0 0}.look2 b span{color:#171015;text-shadow:none;font-stretch:66%}
  .look2 img{filter:none;opacity:.9;clip-path:polygon(0 72%,100% 62%,100% 100%,0 100%)}
  .look3 b span{font-stretch:62%;letter-spacing:.02em}
  .look4 b{width:62%;background:#120a10d9}.look4 b span{font-stretch:96%;font-weight:800;text-shadow:none}
  .edge :is(i,em){position:relative;z-index:1;font:900 calc(var(--w)*.34)/1 var(--face);font-style:normal;font-stretch:78%;margin:0 0 9px;text-shadow:none}
  i{padding:4px 4px 5px;min-width:1.9em;text-align:center;background:#f6f3ec;color:#171015}
  em{opacity:.85}.look2 em{color:#f6f3ec;text-shadow:0 1px 4px #000}
  .tapes .tape .sleeve{position:absolute;left:100%;top:0;width:calc(var(--h)*.667);height:100%;margin:0;aspect-ratio:auto;transform-origin:0 50%;transform:rotateY(90deg);font-size:20px;border:0;outline:0;transition:none;backface-visibility:hidden}
  /* A whole box laid flat has its front on the right. */
  .sleeve .scan{width:100%;height:100%;object-fit:cover;object-position:100% 50%}
  .out .sleeve:after{content:"";position:absolute;inset:0;background:linear-gradient(100deg,#ffffff2b,#fff0 34%);pointer-events:none}
  u{position:absolute;inset:auto 0 0;padding:9px 6px 10px;background:var(--hot);color:var(--bg);font:900 16px/1 var(--face);font-stretch:80%;text-transform:uppercase;text-decoration:none;white-space:nowrap}
  .tape:focus-visible{outline:0!important}.tape:focus-visible .edge{outline:3px solid var(--hot);outline-offset:-3px}
  @media(prefers-reduced-motion:reduce){.tapes .fntile.tape,.tapes .tape .case{transition:none}}
</style>
