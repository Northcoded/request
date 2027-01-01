<script lang="ts">
  // An evening at the drive-in: what runs before the film and after it, here in the browser or as a playlist in Jellyfin.
  import { onMount } from 'svelte';
  import { Check, Play, Shuffle, SkipForward, Trash2, Tv, X } from 'lucide-svelte';
  import Banner from './Banner.svelte';
  import Shelf from './Shelf.svelte';
  import { deviceHeader } from './push';
  import { appFetch } from './session';
  import { loadInfo, once, type Card } from './titles';
  import { filmAt, nameOf, progress, saves, wholeAt, type Find, type Whole } from './archive.svelte';
  let {film=$bindable(''),open,back}:{/** Its number at TMDB. */film?:string;open:(i:Card|Find)=>void;back:()=>void}=$props();
  type Clip = {kind:string;title:string;year?:number;item:string;seconds:number;url:string};
  type Evening = {id:number;tmdb:number;title:string;state:'copying'|'listing'|'ready'|'failed';why:string|null;pieces:string[];clips:Clip[];done:number;link:string|null};
  type Screen = {id:string;name:string;app:string;who:string;busy:boolean};
  let card=$state.raw<{title:string;year:number;poster?:string}>(), whole=$state.raw<Whole>(), copy=$state.raw<Find>();
  let program=$state.raw<Clip[]>([]), choices=$state.raw<Record<string,Clip[]>>({}), problem=$state('');
  let evenings=$state.raw<Evening[]>([]), ready=$state(false), busy=$state(''), said=$state(''), screens=$state.raw<Screen[]>();
  let shelves=$state.raw<{id:string;name:string;items:Card[]}[]>([]);
  const LABEL:Record<string,string>={welcome:'Welcome',newsreel:'Newsreel',cartoon:'Cartoon',previews:'Coming attractions',trailer:'Trailer',ad:'Snack bar',intermission:'Intermission',curtain:'Our feature presentation',goodnight:'Goodnight'};

  async function load(){
    try{const r=await appFetch('/api/v1/drive-in');if(r.ok){const d=await r.json();evenings=d.evenings;ready=d.ready}}catch{/* The browser can still play it. */}
  }
  onMount(()=>{
    void load();
    const stop=saves.follow();
    const timer=setInterval(()=>{if(!document.hidden&&evenings.some(e=>e.state==='copying'||e.state==='listing'))void load()},3000);
    return ()=>{clearInterval(timer);stop()};
  });
  $effect(()=>{
    if(film||shelves.length)return;
    void appFetch('/api/v1/archive/library').then(r=>r.json()).then((d:{rows:typeof shelves})=>shelves=['horror','scifi','exploitation','western','comedy'].flatMap(k=>d.rows.find(r=>r.id===k)??[])).catch(()=>{});
  });
  $effect(()=>{
    const id=film;
    card=undefined;whole=undefined;copy=undefined;program=[];problem='';said='';screens=undefined;playing=-1;
    if(!id)return;
    let live=true;
    void (async()=>{
      const [info]=await Promise.all([loadInfo({kind:'movie',tmdb:id}).catch(()=>undefined),load()]), c=info?.card;
      if(!live)return;
      if(!c?.title||!c.year){problem='That film couldn’t be opened.';return}
      card={title:c.title,year:c.year,poster:c.poster??undefined};
      const q=new URLSearchParams({title:c.title,year:String(c.year)});
      // The Archive's own copy of the film can take a while to find, so the evening doesn't wait for it.
      void once<Find[]>(filmAt(c.title,c.year,id)).then(async found=>{
        if(!live||!(copy=found[0]))return;
        const v=await once<Whole>(wholeAt(nameOf(copy.id)));
        if(live)whole=v;
      }).catch(()=>{});
      const plan=await appFetch('/api/v1/drive-in/program?'+q).then(r=>{if(!r.ok)throw new Error();return r.json()}).catch(()=>undefined);
      if(!live)return;
      if(!plan){problem='The Archive’s drive-in didn’t answer.';return}
      choices=plan.choices;
      // One that was made before opens the way it was made.
      const made=evenings.find(e=>String(e.tmdb)===id);
      program=made?[...made.clips.filter(c=>c.kind!=='goodnight'),...made.clips.filter(c=>c.kind==='goodnight')]:plan.program.map((p:{kind:string;first:number})=>choices[p.kind][p.first]).filter(Boolean);
    })();
    return ()=>{live=false};
  });
  const before=$derived(program.filter(c=>c.kind!=='goodnight')), after=$derived(program.filter(c=>c.kind==='goodnight'));
  const reel=$derived(whole?.files[whole.first]), here=$derived(reel?.browser?reel:undefined);
  const mine=$derived(evenings.find(e=>String(e.tmdb)===film)), same=$derived(!!mine&&mine.pieces.join()===program.map(c=>c.item).join());
  const saved=$derived(saves.items.filter(s=>String(s.tmdb)===film&&s.season==null));
  const clock=(s:number)=>s<60?s+' sec':s<3600?Math.round(s/60)+' min':Math.floor(s/3600)+' h '+Math.round(s%3600/60)+' min';
  const total=$derived(program.reduce((n,c)=>n+c.seconds,0)+(reel?.seconds??0));
  function swap(n:number){
    const c=program[n], used=new Set(program.map(p=>p.item)), all=choices[c.kind]??[], from=all.findIndex(a=>a.item===c.item);
    const next=[...all.slice(from+1),...all.slice(0,from+1)].find(o=>!used.has(o.item));
    if(next)program=program.map((p,k)=>k===n?next:p);
  }
  async function send(path:string,method:string,body?:object){
    const r=await appFetch('/api/v1/drive-in'+path,{method,headers:{...(body?{'Content-Type':'application/json'}:{}),...deviceHeader()},...(body?{body:JSON.stringify(body)}:{})});
    await load();
    return r.status;
  }
  async function make(){
    if(!card)return;
    busy='make';said='';
    try{
      const status=await send('','POST',{tmdb:Number(film),title:card.title,pieces:program.map(c=>c.item)});
      if(status===424)said='missing';
      else if(status>=300)said='That didn’t work. Check the movies folder and Jellyfin in Settings.';
    }catch{said='The connection was interrupted. Try again.'}finally{busy=''}
  }
  async function getFilm(){
    if(!card||!copy||!reel)return;
    if(await saves.save({item:nameOf(copy.id),file:reel.file,title:card.title,year:card.year,tmdb:Number(film),copy:true}))said='';
  }
  async function look(){
    busy='screens';said='';
    try{const r=await appFetch('/api/v1/drive-in/screens');screens=r.ok?await r.json():[]}catch{screens=[]}finally{busy=''}
  }
  async function start(s:Screen){
    if(!mine)return;
    busy=s.id;
    try{const status=await send('/'+mine.id,'POST',{screen:s.id});said=status<300?'Playing on '+s.name+'.':'That screen isn’t open any more.'}catch{said='The connection was interrupted. Try again.'}finally{busy=''}
  }
  async function clear(e:Evening){
    busy='clear';
    try{if(await send('/'+e.id,'DELETE')>=300)said='That couldn’t be cleared. Try again shortly.'}catch{said='The connection was interrupted. Try again.'}finally{busy=''}
  }

  // The show, in this browser. One player for all of it, because a phone only lets the one someone tapped go on by itself.
  let playing=$state(-1), video=$state<HTMLVideoElement>(), stage=$state<HTMLElement>();
  const show=$derived([...before.map(c=>({name:LABEL[c.kind]+' · '+c.title,url:c.url})),...(here?[{name:card?.title??'',url:here.url}]:[]),...(here?after.map(c=>({name:LABEL[c.kind],url:c.url})):[])]);
  const now=$derived(show[playing]);
  function begin(){playing=0;setTimeout(()=>{void stage?.requestFullscreen?.().catch(()=>{});video?.focus()},50)}
  function end(){playing=-1;if(document.fullscreenElement)void document.exitFullscreen().catch(()=>{})}
  const next=()=>playing+1<show.length?playing++:end();
  $effect(()=>{if(now&&video){video.src=now.url;void video.play().catch(()=>{})}});
</script>
<svelte:window onkeydown={e=>{if(e.key==='Escape'&&playing>=0)end()}}/>
{#if !film}
  <Banner name="Drive-in night" art={shelves.flatMap(s=>s.items.map(i=>i.poster)).filter((p):p is string=>!!p)} facts={['Newsreel','Cartoon','Trailers','Snack bar']} back={{label:'Internet Archive',go:back}}>{''}</Banner>
  {#if evenings.length}<section class="made" aria-label="In Jellyfin"><h2>In Jellyfin</h2><ul>{#each evenings as e (e.id)}<li><button onclick={()=>film=String(e.tmdb)}>{e.title}</button><button aria-label={'Clear '+e.title} disabled={!!busy} onclick={()=>clear(e)}><Trash2 size={16}/></button></li>{/each}</ul></section>{/if}
  {#each shelves as s (s.id)}<Shelf row={{name:s.name,items:s.items}} open={i=>{if(i.tmdb){film=i.tmdb;scrollTo({top:0,behavior:'instant'})}}}/>{/each}
{:else}
 <div class="night">
  <div class="top">
    <button class="fnback" onclick={()=>film=''}>Another film</button>
    <div class="board" class:lit={playing<0}><div>
      <span>Tonight</span><h1>{card?.title??' '}</h1>{#if card}<span>{[card.year,...(program.some(c=>c.kind==='cartoon')?['Plus cartoon']:[])].join(' · ')}</span>{/if}
    </div></div>
    <div class="fnactions">
      {#if show.length}<button class="fnaction" onclick={begin}><Play size={17} fill="currentColor"/> Start here</button>{/if}
      {#if mine&&same&&mine.state==='ready'}
        <button class="fnoutline" disabled={busy==='screens'} onclick={look}><Tv size={17}/> Play on a TV</button>
        {#if mine.link}<a class="fnoutline" href={mine.link} target="_blank" rel="noreferrer">Open in Jellyfin</a>{/if}
      {:else if mine&&same&&mine.state!=='failed'}<button class="fnoutline" disabled>{mine.state==='copying'?'Copying '+(mine.done+1>program.length?program.length:mine.done+1)+' of '+program.length:'Jellyfin is listing it…'}</button>
      {:else if ready&&program.length}<button class="fnoutline" disabled={!!busy} onclick={make}><Tv size={17}/> {busy==='make'?'One moment…':mine?'Change it in Jellyfin':'Put it in Jellyfin'}</button>{/if}
      {#if mine}<button class="fnoutline" disabled={!!busy} onclick={()=>clear(mine)}><Trash2 size={16}/> Clear</button>{/if}
    </div>
    {#if problem}<p role="status">{problem}</p>{/if}
    {#if mine?.why}<p role="status">{mine.why}</p>{/if}
    {#if said==='missing'}
      <div class="first" role="status"><p>{card?.title} isn’t in Jellyfin yet.</p>
        {#if saved.length}<p>{progress(saved).line}</p>{:else if copy&&reel&&saves.ready}<button class="fnoutline" disabled={saves.busy} onclick={getFilm}>Download it from the Archive</button>
        {:else}<button class="fnoutline" onclick={()=>open({id:'tmdb:movie:'+film,kind:'movie',tmdb:film,title:card?.title??'',year:card?.year})}>Open the film</button>{/if}</div>
    {:else if said}<p role="status">{said}</p>{/if}
    {#if screens}<ul class="screens" aria-label="Screens">{#each screens as s (s.id)}<li><button class="fnoutline" disabled={!!busy} onclick={()=>start(s)}>{#if said==='Playing on '+s.name+'.'}<Check size={16}/>{:else}<Play size={16}/>{/if} {s.name} <small>{s.app}</small></button></li>{:else}<li>Open Jellyfin on the TV first. Then it shows up here.</li>{/each}</ul>{/if}
  </div>
  <section aria-label="The evening"><h2>The evening{total?' · '+clock(total):''}</h2>
    <ol>
      {#each program as c,n (c.item)}
        {#if c.kind==='goodnight'&&program[n-1]?.kind!=='goodnight'}{@render feature()}{/if}
        <li><img src={'https://archive.org/services/img/'+c.item} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('data-gone','')}/>
          <div><small>{LABEL[c.kind]}</small><strong>{c.title}</strong><span>{[c.year,clock(c.seconds)].filter(Boolean).join(' · ')}</span></div>
          <button aria-label={'Another '+LABEL[c.kind].toLowerCase()} title="Another one" onclick={()=>swap(n)}><Shuffle size={18}/></button>
          <button aria-label={'Leave out '+c.title} title="Leave out" onclick={()=>program=program.filter(p=>p!==c)}><X size={18}/></button></li>
      {/each}
      {#if !after.length&&program.length}{@render feature()}{/if}
    </ol>
  </section>
 </div>
{/if}
{#snippet feature()}<li class="film">{#if card?.poster}<img src={card.poster} alt="" referrerpolicy="no-referrer"/>{:else if copy}<img src={'https://archive.org/services/img/'+nameOf(copy.id)} alt="" referrerpolicy="no-referrer"/>{:else}<i></i>{/if}<div><small>The film</small><strong>{card?.title}</strong><span>{[card?.year,reel?.seconds?clock(reel.seconds):''].filter(Boolean).join(' · ')}</span></div></li>{/snippet}
{#if playing>=0}<div class="stage" bind:this={stage} role="dialog" aria-modal="true" aria-label="The show">
  <!-- svelte-ignore a11y_media_has_caption -->
  <video bind:this={video} controls autoplay playsinline onended={next} onerror={next}></video>
  <div class="bar"><strong>{now?.name}</strong><button class="fnoutline" onclick={next}><SkipForward size={16}/> {playing+1<show.length?'Skip':'Finish'}</button><button class="fnoutline" aria-label="Stop the show" onclick={end}><X size={18}/></button></div>
</div>{/if}
<style>
  .top{padding:clamp(86px,10vw,130px) var(--pad) 8px;display:grid;gap:22px;justify-items:start}
  .top p{margin:0}
  .fnback{position:static!important}
  /* A lit letter board with a row of bulbs around it. */
  .board{box-sizing:border-box;width:min(100%,900px);padding:13px;background:#1b0d08 radial-gradient(circle,#ffd98a 0 3px,#ffb34733 3.5px 5px,transparent 5.5px) 0 0/18px 18px;box-shadow:0 0 70px #ffb34740}
  .board div{display:grid;gap:6px;padding:clamp(18px,3vw,34px) clamp(16px,3vw,38px);background:repeating-linear-gradient(0deg,transparent 0 46px,#0000001c 46px 48px),linear-gradient(#fff8e2,#f6e3b4);color:#1a0f0a;text-align:center;text-transform:uppercase}
  .board h1{margin:0;color:#b3200f;font:900 clamp(36px,7.6vw,94px)/.9 var(--face);font-stretch:82%;letter-spacing:-.01em;text-wrap:balance;overflow-wrap:anywhere}
  .board span{font:800 clamp(16px,2vw,24px)/1.1 var(--face);font-stretch:84%;letter-spacing:.06em}
  .lit{animation:bulbs 1.6s steps(2) infinite}
  @keyframes bulbs{50%{background-position:9px 0}}
  .first{display:grid;gap:10px;justify-items:start}
  section{margin:34px var(--pad) 44px}
  h2{margin:0 0 14px}
  ol,ul{list-style:none;margin:0;padding:0}
  ol{display:grid;gap:8px;max-width:900px}
  ol li{display:grid;grid-template-columns:112px 1fr auto auto;gap:14px;align-items:center;background:#ffffff0b}
  ol img,ol i{display:block;width:112px;aspect-ratio:4/3;object-fit:cover;background:#ffffff14}
  ol img:global([data-gone]){visibility:hidden}
  li div{display:grid;gap:3px;min-width:0;padding:8px 0}
  li strong{font-size:18px;font-weight:800;line-height:1.15;overflow-wrap:anywhere}
  li small{font-size:14px;font-weight:700;color:var(--hot)!important}
  li span{font-size:15px;opacity:.78}
  ol button{all:unset;display:grid;place-items:center;width:46px;height:46px;cursor:pointer}
  ol button:hover{color:var(--hot)}
  ol button:focus-visible{outline:2px solid var(--hot);outline-offset:-2px}
  .film{background:var(--ink);color:var(--bg)}
  .film img,.film i{aspect-ratio:2/3}
  .film small{color:inherit!important}
  .film strong{font:900 clamp(24px,3.4vw,40px)/.95 var(--face);text-transform:uppercase}
  .screens{display:flex;flex-wrap:wrap;gap:10px}
  .screens small{opacity:.7}
  .made ul{display:flex;flex-wrap:wrap;gap:8px}
  .made li{display:flex;border:2px solid #ffffff4d}
  .made button{all:unset;box-sizing:border-box;display:grid;place-items:center;min-height:42px;padding:0 13px;font-size:15px;font-weight:700;cursor:pointer}
  .made button+button{border-left:2px solid #ffffff4d}
  .made button:hover{color:var(--hot)}
  .made button:focus-visible{outline:2px solid var(--hot);outline-offset:2px}
  .stage{position:fixed;inset:0;z-index:90;display:grid;grid-template-rows:1fr auto;background:#000;color:#fff}
  .stage video{width:100%;height:100%;min-height:0;object-fit:contain}
  .bar{display:flex;align-items:center;gap:10px;padding:10px max(16px,env(safe-area-inset-right)) max(12px,env(safe-area-inset-bottom)) max(16px,env(safe-area-inset-left))}
  .bar strong{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  @media(min-width:1000px){
    .night{display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1fr);align-items:start}
    .night .top{position:sticky;top:0;padding-right:0}
    .night section{margin-top:clamp(86px,10vw,130px)}
    .night h1{font-size:clamp(44px,5vw,88px)}
  }
  @media(max-width:700px){.fnactions{width:100%}ol li{grid-template-columns:84px 1fr auto auto;gap:10px}ol img,ol i{width:84px}ol button{width:40px}}
  @media(prefers-reduced-motion:reduce){.lit{animation:none}}
</style>
