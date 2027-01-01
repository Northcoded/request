<script lang="ts">
  // People talking through a film. The film and the voices play together here, or the voices become an audio track in Jellyfin.
  import { AudioLines, Check, Minus, Play, Plus, Trash2, Tv, X } from 'lucide-svelte';
  import Chips from './Chips.svelte';
  import { deviceHeader } from './push';
  import { once } from './titles';
  import { appFetch } from './session';
  import { nameOf, wholeAt, type Find, type Part, type Voice, type Whole } from './archive.svelte';
  let {film,voices,copies}:{film:{title:string;year?:number;tmdb?:string};voices:Voice[];/** The film itself at the Archive. */copies:Find[]}=$props();
  type Track={item:string;lag:number;state:'timed'|'copying'|'listing'|'ready'|'failed';why:string|null};
  let at=$state(''), copy=$state(0), lag=$state(0), on=$state(false), busy=$state(false), problem=$state('');
  let place=$state<'off'|'here'|'missing'|'elsewhere'|'quiet'>(), tracks=$state.raw<Track[]>([]);
  let voice=$state.raw<Part>(), picture=$state.raw<Part>(), video=$state<HTMLVideoElement>(), audio=$state<HTMLAudioElement>();
  let loud=$state(1), under=$state(.25), playing=$state(false);
  const now=$derived(voices.find(v=>nameOf(v.id)===at)??voices[0]), item=$derived(nameOf(now.id)), track=$derived(tracks.find(t=>t.item===item));
  const moved=$derived(!!track&&Math.abs(track.lag-lag)>.05), going=$derived(track?.state==='copying'||track?.state==='listing');
  const base=$derived('/api/v1/commentary/'+film.tmdb);
  async function load(){
    if(!film.tmdb)return;
    try{const r=await appFetch(base);if(r.ok){const d=await r.json();place=d.film;tracks=d.tracks}}catch{/* Playing it here still works. */}
  }
  $effect(()=>{void base;void load().then(()=>{lag=tracks.find(t=>t.item===item)?.lag??0})});
  // It is on its way, and somebody is watching it go.
  $effect(()=>{if(!going)return;const t=setInterval(()=>void load(),5000);return ()=>clearInterval(t)});
  function choose(id:string){stop();at=id;lag=tracks.find(t=>t.item===id)?.lag??0;problem=''}
  const long=(w:Whole)=>w.files.find(f=>f.browser&&(f.seconds??0)>=2400)??w.files.filter(f=>f.browser).sort((a,b)=>(b.seconds??0)-(a.seconds??0))[0];
  async function start(){
    busy=true;problem='';
    try{
      const [v,p]=await Promise.all([once<Whole>(wholeAt(item)),once<Whole>(wholeAt(nameOf(copies[copy].id)))]);
      voice=long(v);picture=long(p);
      if(!voice||!picture)throw new Error();
      on=true;
    }catch{problem='One of the two doesn’t play in a browser.'}finally{busy=false}
  }
  function stop(){on=false;playing=false;clearTimeout(settle);void keep()}
  /** Puts the voices where the film is. */
  function align(hard=false){
    if(!video||!audio)return;
    const to=video.currentTime-lag, real=Number.isFinite(audio.duration)?audio.duration:Infinity;
    if(to<0||to>=real||video.paused||video.seeking||video.readyState<3){if(!audio.paused)audio.pause();if(to>=0&&to<real&&hard)audio.currentTime=to;return}
    if(hard||Math.abs(audio.currentTime-to)>.35)audio.currentTime=to;
    audio.playbackRate=video.playbackRate;
    if(audio.paused)void audio.play().catch(()=>{problem='This browser only plays one sound at a time. Turn the film’s sound off.'});
  }
  $effect(()=>{if(video){video.volume=under;video.muted=under===0}});
  $effect(()=>{if(audio)audio.volume=loud});
  let settle:ReturnType<typeof setTimeout>|undefined, unsaved=false;
  function nudge(by:number){
    lag=Math.round(Math.max(-3600,Math.min(3600,lag+by))*10)/10;
    align(true);
    unsaved=true;
    clearTimeout(settle);settle=setTimeout(()=>void keep(),1200);
  }
  const say=(jellyfin:boolean)=>appFetch(base,{method:'POST',headers:{'Content-Type':'application/json',...deviceHeader()},body:JSON.stringify({item,film:film.title,who:now.who,lag,jellyfin})});
  /** So it is right the next time, on any screen. */
  async function keep(){
    if(!unsaved||!film.tmdb)return;
    unsaved=false;
    try{await say(false)}catch{unsaved=true}
  }
  async function put(){
    busy=true;problem='';clearTimeout(settle);unsaved=false;
    try{const r=await say(true);if(!r.ok)throw new Error();await load()}catch{problem='That didn’t work. Check Jellyfin in Settings.'}finally{busy=false}
  }
  async function away(){
    busy=true;problem='';
    try{const r=await appFetch(base+'/'+encodeURIComponent(item),{method:'DELETE'});if(!r.ok)throw new Error();await load()}catch{problem='That couldn’t be removed.'}finally{busy=false}
  }
  const clock=(s:number)=>{const n=Math.abs(s), m=Math.floor(n/60);return (m?m+' min ':'')+(Math.round((n-m*60)*10)/10)+' sec'};
  const size=(b?:number|null)=>b?Math.max(1,Math.round(b/1e6))+' MB':'';
</script>
<section class="voices" aria-label="Commentary">
  <h2>Commentary</h2>
  <div class="room">
    <ul>{#each voices as v (v.id)}<li><button aria-pressed={v===now} onclick={()=>choose(nameOf(v.id))}><AudioLines size={22}/><span><strong>{v.who==='Commentary'?v.title:v.who}</strong><small>{[v.who==='Commentary'||v.who===v.title?'':v.title,size(v.bytes)].filter(Boolean).join(' · ')}</small></span></button></li>{/each}</ul>
    <div class="desk">
      {#if on&&voice&&picture}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video bind:this={video} src={picture.url} controls autoplay playsinline
          onplay={()=>{playing=true;align(true)}} onplaying={()=>align(true)} onpause={()=>{playing=false;audio?.pause()}} onwaiting={()=>audio?.pause()} onseeked={()=>align(true)} ontimeupdate={()=>align()} onratechange={()=>align()}
          onerror={()=>problem='The film doesn’t play in this browser.'}></video>
        <audio bind:this={audio} src={voice.url} preload="auto" onloadedmetadata={()=>align(true)} oncanplay={()=>align()} onerror={()=>problem='The commentary doesn’t play in this browser.'}></audio>
        <div class="mix">
          <label>Voices<input type="range" min="0" max="1" step=".05" bind:value={loud}/></label>
          <label>Film<input type="range" min="0" max="1" step=".05" bind:value={under}/></label>
          <button class="fnoutline" aria-label="Stop" onclick={stop}><X size={18}/></button>
        </div>
      {/if}
      <div class="sync" role="group" aria-label="Line it up">
        <button aria-label="Commentary five seconds earlier" onclick={()=>nudge(-5)}><Minus size={16}/>5</button>
        <button aria-label="Commentary half a second earlier" onclick={()=>nudge(-.5)}><Minus size={16}/>½</button>
        <strong aria-live="polite">{lag===0?'Starts with the film':lag>0?'Starts '+clock(lag)+' into the film':'Skips its first '+clock(lag)}</strong>
        <button aria-label="Commentary half a second later" onclick={()=>nudge(.5)}><Plus size={16}/>½</button>
        <button aria-label="Commentary five seconds later" onclick={()=>nudge(5)}><Plus size={16}/>5</button>
      </div>
      {#if !on&&copies.length>1}<Chips label="Which copy of the film" bind:value={()=>String(copy),v=>copy=Number(v)} options={copies.slice(0,6).map((c,n)=>({value:String(n),name:'Copy '+(n+1)+(c.bytes?' · '+(c.bytes/1e9).toFixed(1)+' GB':'')}))}/>{/if}
      <div class="fnactions">
        {#if copies.length&&!on}<button class="fnaction" disabled={busy} onclick={start}><Play size={17} fill="currentColor"/> {busy?'Opening…':'Watch with commentary'}</button>{/if}
        {#if place==='here'}
          {#if !track||track.state==='timed'||track.state==='failed'||moved&&!going}<button class={copies.length?'fnoutline':'fnaction'} disabled={busy} onclick={put}><Tv size={17}/> {track?.state==='ready'?'Update it in Jellyfin':track?.state==='failed'?'Try again':'Add to Jellyfin'}</button>{/if}
          {#if track&&(track.state==='ready'||track.state==='failed')}<button class="fnoutline" disabled={busy} onclick={away}><Trash2 size={16}/> Remove</button>{/if}
        {/if}
      </div>
      <p role="status">{#if problem}{problem}
        {:else if track?.state==='copying'}{track.why??'Getting it ready. That takes a few minutes.'}
        {:else if track?.state==='listing'}Jellyfin is adding it…
        {:else if track?.state==='ready'}<Check size={17}/> In Jellyfin. Pick it under Audio while the film plays.
        {:else if track?.state==='failed'}{track.why}
        {:else if place==='missing'}{film.title} isn’t in Jellyfin yet. Once it is, this can be its second audio track.
        {:else if place==='elsewhere'}Request can’t write to this film’s folder, so Jellyfin can’t have it.
        {:else if !copies.length&&place!=='here'}The Archive has the voices, but not the film.{/if}</p>
    </div>
  </div>
</section>
<style>
  .voices{margin:0 var(--pad) clamp(38px,4vw,60px)}
  h2{margin:0 0 14px}
  .room{display:grid;gap:22px}
  ul{list-style:none;margin:0;padding:0;display:grid;gap:8px;align-content:start;max-height:520px;overflow-y:auto;scrollbar-width:thin}
  li button{all:unset;box-sizing:border-box;display:grid;grid-template-columns:30px minmax(0,1fr);gap:12px;align-items:center;width:100%;min-height:64px;padding:11px 14px;background:#ffffff0b;cursor:pointer}
  li button:hover{background:#ffffff1a}
  li button:focus-visible{outline:2px solid var(--hot);outline-offset:-2px}
  li button[aria-pressed=true]{background:var(--ink);color:var(--bg)}
  li span{display:grid;gap:3px;min-width:0}
  li strong{font-size:18px;line-height:1.15;font-weight:800;overflow-wrap:anywhere}
  li small{font-size:14px;color:inherit!important;opacity:.75;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .desk{display:grid;gap:14px;align-content:start;min-width:0}
  video{display:block;width:100%;max-height:72svh;background:#000}
  audio{display:none}
  .mix{display:grid;grid-template-columns:1fr 1fr auto;gap:16px;align-items:center}
  .mix label{display:grid;gap:4px;margin:0;font-size:15px;font-weight:700}
  .mix input{width:100%;min-height:28px;margin:0;accent-color:var(--hot)}
  .sync{display:flex;align-items:stretch;max-width:620px;border:2px solid #ffffff4d}
  .sync button{all:unset;box-sizing:border-box;flex:none;display:flex;align-items:center;justify-content:center;gap:2px;min-width:50px;min-height:50px;font:900 18px/1 var(--face);cursor:pointer}
  .sync button:hover{background:var(--hot);color:var(--bg)}
  .sync button:focus-visible{outline:2px solid var(--hot);outline-offset:2px}
  .sync strong{flex:1;display:grid;place-items:center;text-align:center;padding:4px 8px;font-size:16px;line-height:1.2;font-variant-numeric:tabular-nums;border-inline:2px solid #ffffff2b}
  .desk :global(.chips){margin:0}
  .desk :global(.chips div){padding-inline:0}
  .desk :global(.fnactions){margin:0}
  p{display:flex;align-items:center;gap:8px;margin:0;min-height:24px;font-size:16px}
  @media(min-width:900px){.room{grid-template-columns:minmax(260px,1fr) minmax(0,1.7fr)}}
  @media(max-width:520px){.sync button{min-width:44px}.sync strong{font-size:15px}}
</style>
