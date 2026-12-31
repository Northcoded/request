<script lang="ts">
  // One thing at the Archive. It plays here, straight from archive.org, and a video can be saved to Jellyfin.
  import { onMount } from 'svelte';
  import { Check, ExternalLink, HardDriveDownload, Play } from 'lucide-svelte';
  import Banner from './Banner.svelte';
  import Blurb from './Blurb.svelte';
  import { follow } from './titles';
  import Shelf from './Shelf.svelte';
  import { likeAt, nameOf, places, saves, wholeAt, type Find, type Whole } from './archive.svelte';
  let {item,back,open}:{item:Find;back:()=>void;open:(i:Find)=>void}=$props();
  let whole=$state.raw<Whole>(), problem=$state(''), tries=$state(0), at=$state(0), on=$state(false), broken=$state(false);
  let asking=$state(false), title=$state(''), year=$state('');
  let from=$state(0), media=$state<HTMLMediaElement>(), alike=$state.raw<Find[]>([]);
  let screen=$state<HTMLElement>(), desk=$state<HTMLElement>();
  onMount(()=>void saves.load());
  $effect(()=>{
    const id=nameOf(item.id);
    void tries;
    whole=undefined;problem='';on=false;asking=false;
    let first=true;
    return follow(wholeAt(id),v=>{
      whole=v;
      if(first){const was=v.files.findIndex(f=>f.file===places.last(id)?.file);at=was<0?v.first:was}
      first=false;
    },e=>problem=e.message==='404'?'The Archive no longer has this.':'The Archive didn’t answer.');
  });
  $effect(()=>{const id=nameOf(item.id);alike=[];if(whole)return follow(likeAt(id),v=>alike=v,()=>{})});
  const part=$derived(whole?.files[at]), sound=$derived(whole?.sound??item.sound);
  const mine=$derived(saves.items.find(s=>s.item===nameOf(item.id)&&s.file===part?.file));
  const clock=(s:number|null)=>s==null?'':s<60?s+' sec':(s>=3600?Math.floor(s/3600)+' h ':'')+Math.round(s%3600/60)+' min';
  const size=(b:number|null)=>b==null?'':b>=1e9?(b/1e9).toFixed(1)+' GB':Math.max(1,Math.round(b/1e6))+' MB';
  const month=(d:string)=>/^\d{4}-\d\d-\d\d$/.test(d)?new Date(d+'T12:00:00').toLocaleDateString([],{year:'numeric',month:'long',day:'numeric'}):d;
  const facts=$derived([whole?.date?month(whole.date):item.year,sound&&whole&&whole.files.length>1?whole.files.length+' recordings':part&&clock(part.seconds),whole?.by?.slice(0,60),whole&&(whole.rights??'No rights listed')]);
  const stopped=$derived(part?places.at(nameOf(item.id),part.file):0);
  function play(n=at,second?:number){
    const file=whole?.files[n]?.file, start=second??(file?places.at(nameOf(item.id),file):0);
    if(on&&n===at&&media){media.currentTime=start;void media.play().catch(()=>{})}
    else{at=n;from=start;on=true;broken=false}
    asking=false;
    setTimeout(()=>screen?.scrollIntoView({block:'center',behavior:'smooth'}),60);
  }
  let told=0;
  function tick(){
    if(!media||!part||Math.abs(media.currentTime-told)<8)return;
    told=media.currentTime;
    places.mark({item:nameOf(item.id),file:part.file,at:Math.floor(told),of:Math.floor(media.duration||part.seconds||0),title:(item.guess?whole?.title:undefined)??item.title});
  }
  function ended(){
    if(!whole||!part)return;
    places.mark({item:nameOf(item.id),file:part.file,at:0,of:0,title:''});
    // Recordings go on by themselves, and so do the pieces of one disc.
    if(at<whole.files.length-1&&(sound||part.title.startsWith('Part ')))play(at+1,0);
  }
  const time=(s:number)=>(s>=3600?Math.floor(s/3600)+':'+String(Math.floor(s%3600/60)).padStart(2,'0'):Math.floor(s/60))+':'+String(s%60).padStart(2,'0');
  function ask(){
    // "Jaws (1975) on ABC" is the film Jaws from 1975.
    const said=(item.guess?whole?.title:undefined)??item.title, [,name,when]=/^(.*?\S)\s*\(\s*((?:19|20)\d\d)\s*\)/.exec(said)??[];
    title=(item.of?.title??name??said).replace(/[/\\:]+/g,' ').replace(/\s+/g,' ').trim().slice(0,120);
    year=String(item.of?.year??when??item.year??whole?.year??'');
    asking=true;
    setTimeout(()=>desk?.scrollIntoView({block:'center',behavior:'smooth'}),60);
  }
  async function save(){
    if(!part)return;
    if(await saves.save({item:nameOf(item.id),file:part.file,title:title.trim(),year:/^\d{4}$/.test(year)?Number(year):undefined,
      tmdb:item.of?.tmdb&&title.trim()===item.of.title?Number(item.of.tmdb):undefined}))asking=false;
  }
</script>
<div class="tape">
<Banner name={item.guess?whole?.title??item.title:item.title} cover={item.poster} {facts} busy={!whole&&!problem} back={{label:'Back',go:back}}>
  {#if whole?.about}<Blurb text={whole.about} full/>{/if}
  {#if problem}<p role="status">{problem} <button class="fnoutline" onclick={()=>tries++}>Try again</button></p>{/if}
  <div class="fnactions">
    {#if part?.browser}<button class="fnaction" onclick={()=>play()}><Play size={17} fill="currentColor"/> {stopped?'Go on at '+time(stopped):sound?'Listen':'Watch'}</button>{/if}
    {#if stopped&&part?.browser}<button class="fnoutline" onclick={()=>play(at,0)}>From the start</button>{/if}
    {#if part&&!sound&&saves.ready}
      {#if mine}<button class="fnoutline" disabled={saves.busy} onclick={()=>saves.remove(mine.id)}><Check size={17}/> Saved. Remove?</button>
      {:else}<button class="fnoutline" aria-expanded={asking} disabled={saves.busy} onclick={()=>asking?asking=false:ask()}><HardDriveDownload size={17}/> Save to Jellyfin</button>{/if}
    {/if}
    <a class="fnoutline" href={whole?.page??'https://archive.org/details/'+nameOf(item.id)} target="_blank" rel="noreferrer">archive.org <ExternalLink size={15}/></a>
  </div>
</Banner>
</div>
{#if asking||saves.error}<section class="keep" bind:this={desk} aria-label="Save to Jellyfin">
  {#if asking}<form onsubmit={e=>{e.preventDefault();void save()}}>
    <label>Title<input bind:value={title} maxlength="120" required/></label>
    <label class="year">Year<input bind:value={year} inputmode="numeric" maxlength="4" pattern="[0-9]{'{4}'}"/></label>
    <button class="fnaction" disabled={saves.busy||!title.trim()}>{saves.busy?'Saving…':'Save'}</button>
  </form>{/if}
  {#if saves.error}<p role="alert">{saves.error}</p>{/if}
</section>{/if}
{#if on&&part}<section class="screen" bind:this={screen} aria-label={part.title}>
  {#key part.url}
    <!-- svelte-ignore a11y_media_has_caption -->
    {#if sound}<strong>{part.title}</strong><audio bind:this={media} src={part.url+(from?'#t='+from:'')} controls autoplay ontimeupdate={tick} onended={ended} onerror={()=>broken=true}></audio>
    {:else}<!-- svelte-ignore a11y_media_has_caption --><video bind:this={media} src={part.url+(from?'#t='+from:'')} poster={item.poster} controls autoplay playsinline ontimeupdate={tick} onended={ended} onerror={()=>broken=true}></video>{/if}
  {/key}
  {#if broken}<p role="status">This one doesn’t play in a browser. Open it at archive.org.</p>{/if}
</section>{/if}
{#if part?.browser&&part.scenes&&part.scenes.length>2}<section class="scenes" aria-label="Scenes">
  <h2>Scenes</h2>
  <div>{#each part.scenes as [second,picture] (second)}<button aria-label={'Play from '+time(second)} onclick={()=>play(at,second)}><img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.closest('button')?.setAttribute('hidden','')}/><span>{time(second)}</span></button>{/each}</div>
</section>{/if}
{#if whole&&!whole.files.length}<div class="fninfo" role="status">There is nothing here to play. It may still be of use at archive.org.</div>{/if}
{#if whole&&whole.files.length>1}<section class="parts">
  <h2>{whole.files.length} {sound?'recordings':'videos'}</h2>
  <ol>{#each whole.files as f,n (f.file)}<li><button aria-current={n===at} onclick={()=>{if(f.browser)play(n);else{at=n;on=false}}}><strong>{f.title}</strong><small>{[clock(f.seconds),sound?'':f.height?f.height+'p':'',size(f.bytes)].filter(Boolean).join(' · ')}</small></button></li>{/each}</ol>
</section>{/if}
{#if alike.length}<Shelf row={{name:'More like this',items:alike.map(i=>({...i,tag:[i.sound?'Audio':'Video',i.sound?'':i.year,i.rights].filter(Boolean).join(' · ')})),look:sound?'square':'wide'}} {open}/>{/if}
<style>
  /* People who tape things write long titles. */
  .tape :global(h1 span){font-size:clamp(27px,3.3vw,58px)!important;line-height:.98!important}
  .keep{margin:0 var(--pad) 34px}
  form{display:flex!important;flex-flow:row wrap!important;gap:10px;align-items:end;width:100%!important;max-width:620px!important;margin:0!important;padding:0!important;border:0!important;background:none!important}
  label{flex:1 1 210px;margin:0!important;display:grid;gap:5px;font-size:15px;font-weight:700}
  .year{flex:0 0 96px}
  input{min-width:0;width:100%;min-height:50px;box-sizing:border-box;padding:0 13px;border:2px solid #ffffff4d;border-radius:0;background:#0d0a08b3;color:inherit;font:600 17px/1 var(--face)}
  input:focus-visible{outline:0;border-color:var(--hot)}
  p{margin:12px 0 0}
  .screen{margin:0 var(--pad) 34px;display:grid;gap:12px}
  .screen strong{font-size:20px;font-weight:800}
  video{display:block;width:100%;max-height:82svh;background:#000}
  audio{width:100%}
  .scenes{margin:0 0 34px}
  .scenes h2{margin:0 var(--pad) 12px}
  .scenes div{display:flex;gap:8px;overflow-x:auto;padding:3px var(--pad) 8px;scroll-padding:var(--pad);scrollbar-width:none}
  .scenes button{all:unset;position:relative;flex:none;width:clamp(150px,15vw,230px);aspect-ratio:4/3;background:#ffffff12;cursor:pointer}
  .scenes button:global([hidden]){display:none}
  .scenes button:is(:hover,:focus-visible){outline:3px solid var(--hot)}
  .scenes img{width:100%;height:100%;object-fit:cover;display:block}
  .scenes span{position:absolute;left:0;bottom:0;padding:4px 7px 5px;background:var(--bg);font:900 17px/1 var(--face);font-stretch:80%;font-variant-numeric:lining-nums tabular-nums}
  .parts{margin:0 var(--pad) 40px}
  .parts h2{margin:0 0 12px}
  ol{list-style:none;margin:0;padding:0;display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,300px),1fr));gap:8px}
  li button{all:unset;box-sizing:border-box;display:grid;gap:4px;width:100%;height:100%;min-height:56px;padding:12px 14px;background:#ffffff0b;cursor:pointer;overflow-wrap:anywhere}
  li button:hover{background:#ffffff1a}
  li button:focus-visible{outline:2px solid var(--hot);outline-offset:2px}
  li button[aria-current=true]{background:var(--ink);color:var(--bg)}
  li strong{font-size:16px;font-weight:700;line-height:1.25}
  li small{font-size:14px;color:inherit!important;opacity:.75}
</style>
