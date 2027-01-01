<script lang="ts">
  // Cliffhanger serials, a chapter every Saturday: what this house is in the middle of, everything there is, and one serial with its chapters.
  import { ArrowLeft, Check, LockKeyhole, LockKeyholeOpen, Play, RotateCcw, Trash2, Tv } from 'lucide-svelte';
  import Shelf from './Shelf.svelte';
  import Stage from './Stage.svelte';
  import { deviceHeader } from './push';
  import { appFetch } from './session';
  import type { Find } from './archive.svelte';
  let {view=$bindable(''),art=$bindable([])}:{/** One serial. */view?:string;/** For the banner. */art?:string[]}=$props();
  type Short = {id:string;title:string;year:number;/** In the theatre. */of:number;/** At the Archive. */have:number;poster:string};
  type Chapter = {n:number;name:string|null;seconds:number;open:boolean;seen:boolean;item:string;url:string|null;opens:number|null};
  type Serial = Short & {chapters:Chapter[];watching?:{open:number;due:number|null;jellyfin:boolean};/** It can go there. */jellyfin?:boolean};
  let all=$state.raw<Short[]>([]), mine=$state.raw<Serial[]>([]), one=$state.raw<Serial>(), failed=$state(false), busy=$state(false), tries=$state(0), playing=$state(-1), which=$state(0);
  const ask=(path='',method='GET',body?:object)=>appFetch('/api/v1/archive/serials'+path,{method,headers:{...(body?{'Content-Type':'application/json'}:{}),...deviceHeader()},...(body?{body:JSON.stringify(body)}:{})}).then(r=>{if(!r.ok)throw new Error(String(r.status));return r});
  $effect(()=>{
    void tries;
    const at=view;
    let live=true;
    failed=false;one=undefined;playing=-1;
    (at?ask('/'+at).then(r=>r.json()).then((v:Serial)=>{if(live)one=v}):ask().then(r=>r.json()).then((v:{watching:Serial[];all:Short[]})=>{if(live){mine=v.watching;all=v.all;const some=v.all.filter(s=>s.have===s.of&&s.year>1929);art=some.filter((_,n)=>n%Math.ceil(some.length/20)===0).map(s=>s.poster)}})).catch(()=>{if(live)failed=true});
    return ()=>{live=false};
  });
  async function change(body:object){
    busy=true;failed=false;
    try{one=await ask('/'+view,'POST',body).then(r=>r.json())}catch{failed=true}finally{busy=false}
  }
  async function stop(){
    if(!one||!confirm('Stop '+one.title+'? It forgets which chapters were open and seen.'))return;
    busy=true;
    try{await ask('/'+view,'DELETE');tries++}catch{failed=true}finally{busy=false}
  }
  const go=(id:string)=>{view=id;scrollTo({top:0,behavior:'instant'})};
  const count=(s:Short)=>s.have<s.of?s.have+' of '+s.of+' chapters':s.of+' chapters';
  const card=(s:Short):Find=>({id:s.id,kind:'archive',title:s.title,year:s.year,poster:s.poster,tag:s.year+' · '+count(s)});
  const day=(t:number)=>new Date(t*1000).toLocaleDateString([],{weekday:'long',month:'long',day:'numeric'});
  const next=(s:Serial)=>s.chapters.find(c=>c.open&&!c.seen);
  const line=(s:Serial)=>{const n=next(s);return n?'Chapter '+n.n+' is open':s.watching?.due?'Chapter '+s.chapters[s.watching.open].n+' on '+day(s.watching.due):'All seen'};
  const decades=$derived([...new Set(all.map(s=>s.year<1930?0:Math.floor(s.year/10)*10))].sort((a,b)=>(a||9999)-(b||9999)));
  const waits=$derived(one?.watching&&one.chapters.some(c=>!c.open));
  const missing=$derived(one?Array.from({length:one.of},(_,n)=>n+1).filter(n=>!one!.chapters.some(c=>c.n===n)):[]);
  const play=(n:number)=>{which=n;playing=0};
  const first=$derived(one?one.chapters.findIndex(c=>c.open&&!c.seen):-1);
</script>
{#if failed}<div class="fninfo" role="status">That didn’t work. <button onclick={()=>tries++}>Try again</button></div>{/if}
{#if view}
  <button class="fnoutline back" onclick={()=>view=''}><ArrowLeft size={16}/> All serials</button>
  {#if one}<div class="serial">
    <div class="bill">
      <img src={one.poster} alt="" referrerpolicy="no-referrer"/>
      <h2>{one.title}</h2><p>{one.year} · {count(one)}{#if missing.length} · {missing.length===1?'Chapter '+missing[0]+' is':'Chapters '+missing.join(', ')+' are'} not at the Archive{/if}</p>
      <div class="fnactions">
        {#if !one.watching}<button class="fnaction" disabled={busy} onclick={()=>change({jellyfin:false})}><Play size={17} fill="currentColor"/> Start the serial</button>
          {#if one.jellyfin}<button class="fnoutline" disabled={busy} onclick={()=>change({jellyfin:true})}><Tv size={17}/> Start it in Jellyfin</button>{/if}
        {:else}
          {#if first>=0}<button class="fnaction" onclick={()=>play(first)}><Play size={17} fill="currentColor"/> Play chapter {one.chapters[first].n}</button>{/if}
          {#if one.jellyfin||one.watching.jellyfin}<button class="fnoutline" aria-pressed={one.watching.jellyfin} disabled={busy} onclick={()=>change({jellyfin:!one!.watching!.jellyfin})}>{#if one.watching.jellyfin}<Check size={17}/> In Jellyfin{:else}<Tv size={17}/> Put it in Jellyfin{/if}</button>{/if}
          {#if waits}<button class="fnoutline" disabled={busy} onclick={()=>change({everything:true})}><LockKeyholeOpen size={17}/> Open every chapter</button>{/if}
          <button class="fnoutline" disabled={busy} onclick={stop}><Trash2 size={16}/> Stop</button>
        {/if}
      </div>
    </div>
    <ol aria-label="Chapters">{#each one.chapters as c,n (c.n)}<li class:shut={!c.open} class:seen={c.seen}>
      <b>{c.n}</b>
      <div><strong>{c.open||!one.watching?c.name??'Chapter '+c.n:'Chapter '+c.n}</strong><span>{c.open||!one.watching?Math.round(c.seconds/60)+' min':c.opens?day(c.opens):''}</span></div>
      {#if c.open}
        <button aria-label={c.seen?'Chapter '+c.n+' was not seen':'Chapter '+c.n+' was seen'} title={c.seen?'Seen':'Mark as seen'} disabled={busy} onclick={()=>change({chapter:c.n,seen:!c.seen})}>{#if c.seen}<RotateCcw size={18}/>{:else}<Check size={19}/>{/if}</button>
        <button aria-label={'Play chapter '+c.n} onclick={()=>play(n)}><Play size={19} fill="currentColor"/></button>
      {:else if one.watching}<i><LockKeyhole size={18}/></i>{/if}</li>{/each}</ol>
  </div>{/if}
{:else}
  {#if mine.length}<section class="mine" aria-label="Watching"><h2>Every Saturday</h2><ul>{#each mine as s (s.id)}<li><button onclick={()=>go(s.id)}><img src={s.poster} alt="" loading="lazy" referrerpolicy="no-referrer"/><span><strong>{s.title}</strong><small>{line(s)}</small>
    <em aria-hidden="true">{#each s.chapters as c (c.n)}<i class:open={c.open} class:seen={c.seen}></i>{/each}</em></span></button></li>{/each}</ul></section>{/if}
  {#each decades as d (d)}<Shelf row={{name:d?d+'s':'Silent',items:all.filter(s=>d?s.year>=d&&s.year<d+10&&s.year>=1930:s.year<1930).map(card),look:'wide'}} open={i=>go(i.id)}/>{/each}
{/if}
{#if playing>=0&&one}<Stage show={[{name:one.title+' · '+(one.chapters[which].name??'Chapter '+one.chapters[which].n),url:one.chapters[which].url??''}]} bind:playing finished={()=>change({chapter:one!.chapters[which].n,seen:true})}/>{/if}
<style>
  .back{margin:18px var(--pad) 0}
  .serial{display:grid;gap:30px;margin:22px var(--pad) 50px}
  .bill{display:grid;gap:12px;align-content:start;justify-items:start}
  .bill img{width:100%;max-width:560px;aspect-ratio:16/10;object-fit:cover;background:#ffffff14}
  .bill h2{margin:0;background:none!important;padding:0!important;color:var(--hot)!important;font:900 clamp(38px,5.4vw,84px)/.88 var(--face);font-stretch:86%;letter-spacing:-.02em;text-transform:uppercase;text-wrap:balance;overflow-wrap:anywhere}
  .bill p{margin:0;font-size:17px;font-weight:600;line-height:1.35}
  ol,ul{list-style:none;margin:0;padding:0}
  ol{display:grid;gap:8px;align-content:start}
  ol li{display:grid;grid-template-columns:62px minmax(0,1fr) auto auto;gap:12px;align-items:center;min-height:66px;background:#ffffff0b}
  ol b{font:900 38px/1 var(--face);font-stretch:80%;text-align:center;color:var(--hot);font-variant-numeric:lining-nums}
  li div{display:grid;gap:3px;min-width:0;padding:9px 0}
  li strong{font-size:18px;font-weight:800;line-height:1.15;overflow-wrap:anywhere}
  li div span{font-size:15px;opacity:.78}
  .shut b,.shut strong{opacity:.55}
  .seen b{opacity:.45}
  ol button,ol i{display:grid;place-items:center;width:48px;height:48px}
  ol button{all:unset;display:grid;place-items:center;width:48px;height:48px;cursor:pointer}
  ol button:hover{color:var(--hot)}
  ol button:focus-visible{outline:2px solid var(--hot);outline-offset:-2px}
  ol i{opacity:.55;grid-column:-2}
  .mine{margin:20px var(--pad) 40px}
  .mine h2{margin:0 0 14px}
  .mine ul{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,420px),1fr));gap:12px}
  .mine button{all:unset;box-sizing:border-box;display:grid;grid-template-columns:150px minmax(0,1fr);gap:16px;align-items:center;width:100%;background:#ffffff0b;cursor:pointer}
  .mine button:hover strong{color:var(--hot)}
  .mine button:focus-visible{outline:2px solid var(--hot);outline-offset:3px}
  .mine img{width:150px;height:100%;min-height:112px;object-fit:cover;background:#ffffff14}
  .mine span{display:grid;gap:6px;padding:12px 12px 12px 0;min-width:0}
  .mine strong{font-size:21px;line-height:1.05}
  .mine small{font-size:15px;color:inherit;opacity:.85}
  .mine em{display:flex;gap:4px}
  .mine em i{flex:1;max-width:20px;height:7px;background:#ffffff24}
  .mine em .open{background:var(--hot)}.mine em .seen{background:#ffffff8c}
  @media(min-width:1000px){.serial{grid-template-columns:minmax(0,1fr) minmax(0,1fr)}.bill{position:sticky;top:90px}}
  @media(max-width:700px){.mine button{grid-template-columns:112px minmax(0,1fr)}.mine img{width:112px}ol li{grid-template-columns:48px minmax(0,1fr) auto auto;gap:8px}ol button{width:42px}.fnactions{width:100%}}
</style>
