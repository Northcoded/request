<script lang="ts">
  import {guide,localDay,type Tracked,type Entry} from './guide';
  import {titleAddress} from './address';
  import {onMount,untrack} from 'svelte';
  let {rows,home}:{rows:Tracked[];home:boolean}=$props();
  type Picked={show:Tracked;ep:number;entry:Entry};
  let picks=$state.raw<Picked[]>([]), offline=$state(false), loading=$state(false), refresh=$state(0);
  const tracked=$derived(rows.filter(t=>t.tmdb&&t.season&&(t.kind==='subscription'||(t.kind==='season'&&t.state==='available'))));
  const keys=$derived([...new Set(tracked.map(t=>t.tmdb+'/'+t.season))].join(','));
  onMount(()=>{
    const update=()=>{if(!document.hidden)refresh++};
    document.addEventListener('visibilitychange',update);
    const timer=setInterval(update,300000);
    return ()=>{clearInterval(timer);document.removeEventListener('visibilitychange',update)};
  });
  $effect(()=>{
    const cycle=refresh;
    if(!home||!keys){picks=[];return}
    const controller=new AbortController(), signal=controller.signal;
    const shows=untrack(()=>tracked);
    const queue=keys.split(','), best=new Map<string,Picked>();
    loading=true;offline=false;
    async function work(){
      while(queue.length&&!signal.aborted){
        const [id,s]=queue.shift()!.split('/');
        const show=shows.find(t=>t.tmdb===id&&t.season===Number(s));
        if(!show)continue;
        try{
          const data=await guide(id,Number(s),signal,cycle>0);
          if(signal.aborted)return;
          if(data.incomplete)offline=true;
          for(const [number,entry] of Object.entries(data.episodes)){
            if(!entry.link||!['resume','ready'].includes(entry.state))continue;
            const prev=best.get(id), ep=Number(number);
            const rank=(season:number,n:number,e:Entry)=>(e.state==='resume'?0:1e6)+season*1000+n;
            if(!prev||rank(Number(s),ep,entry)<rank(prev.show.season!,prev.ep,prev.entry))best.set(id,{show,ep,entry});
          }
          picks=[...best.values()].sort((a,b)=>Number(b.entry.state==='resume')-Number(a.entry.state==='resume'));
        }catch{if(!signal.aborted)offline=true}
      }
    }
    void Promise.all([work(),work()]).then(()=>{if(!signal.aborted)loading=false});
    return ()=>controller.abort();
  });
  const calendar=$derived.by(()=>{
    const now=localDay(),week=localDay(6);
    const dates=rows.flatMap(t=>{
      if(!t.tmdb||t.batch||!['subscription','finale','premiere'].includes(t.kind))return [];
      const dates=t.calendar?.length?t.calendar:t.last?[{day:t.last,season:t.season,episode:undefined}]:[];
      return dates.filter(d=>d.day>=now).map(d=>({
        title:t.title,day:d.day,group:d.day===now?'Tonight':d.day<=week?'This week':d.episode===1?'Returning soon':'Later',
        label:t.kind==='premiere'?'Movie · At home':t.kind==='finale'?'Season '+d.season+' finale':d.episode?'S'+d.season+' · E'+d.episode:'Next episode',
        url:titleAddress(t.kind==='premiere'?'movie':'tv',t.tmdb!,t.title,d.season),art:t.poster
      }));
    }).sort((a,b)=>a.day.localeCompare(b.day));
    return ['Tonight','This week','Returning soon','Later'].map(name=>({name,items:dates.filter(d=>d.group===name)})).filter(g=>g.items.length);
  });
</script>

{#if home&&keys}
  {#if picks.length}
    <section aria-label="Up next" class="tv">
      <h2>Up next</h2>
      <div class="strip">
        {#each picks as p (p.show.tmdb)}
          {@const image=p.show.backdrop||p.show.poster||p.show.art}
          <a class="next" href={p.entry.link} target="_blank" rel="noreferrer">
            {#if image}<img src={image} alt="" loading="lazy"/>{/if}
            <span>{p.entry.state==='resume'?'Resume':'Open in Jellyfin'} ↗</span>
            <strong>{p.show.title}</strong>
            <small>S{p.show.season} · E{p.ep}{p.entry.name?' · '+p.entry.name:''}</small>
            {#if p.entry.progress}<progress value={p.entry.progress} max="1" aria-label="Playback progress"></progress>{/if}
          </a>
        {/each}
      </div>
    </section>
  {/if}
  {#if offline&&!loading}<p class="notice">Some Jellyfin progress is unavailable. <button onclick={()=>refresh++}>Retry</button></p>{/if}
{:else if !home&&rows.some(t=>['subscription','premiere','finale'].includes(t.kind)&&!t.batch)}
  <section aria-label="Release calendar" class="tv">
    <h2>Release calendar</h2>
    {#each calendar as group}
      <h3>{group.name}</h3>
      <div class="strip">
        {#each group.items as event}
          <a class="date" href={event.url}>
            {#if event.art}<img loading="lazy" src={event.art} alt=""/>{/if}
            <div><time datetime={event.day}>{new Date(event.day+'T12:00').toLocaleDateString('en-CA',{weekday:'short',month:'short',day:'numeric'})}</time>
            <strong>{event.title}</strong><small>{event.label}</small></div>
          </a>
        {/each}
      </div>
    {:else}<p>No upcoming dates confirmed yet.</p>{/each}
  </section>
{/if}

<style>
  .tv,.notice{margin:0 0 34px;padding-inline:var(--pad)}
  h2,h3{margin:0 0 12px}
  h3{font:700 16px var(--face);margin-top:16px}
  .strip{display:flex;gap:14px;overflow:auto;scroll-snap-type:x proximity;padding:3px 3px 10px;scrollbar-width:thin}
  a{position:relative;isolation:isolate;color:inherit;background:#ffffff0d;text-decoration:none;scroll-snap-align:start;flex:none;overflow:hidden}
  a:focus-visible,a:hover{outline:2px solid var(--hot)}
  .next{display:flex;flex-direction:column;justify-content:end;padding:20px;width:min(78vw,350px);aspect-ratio:1.9;background:#101117;color:white}
  .next img,.next:after{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;z-index:-2}
  .next:after{content:'';background:linear-gradient(transparent,#06070ad9 62%,#06070a);z-index:-1}
  strong,small{display:block;text-overflow:ellipsis;white-space:nowrap;overflow:hidden}
  strong{font-size:19px;margin:3px 0}
  span,time,button{font:700 14px var(--face);color:var(--hot)}
  button{border:0;background:none;cursor:pointer;min-height:44px}
  progress{position:absolute;bottom:0;left:0;width:100%;height:5px;accent-color:var(--hot)}
  .date{display:flex;gap:14px;align-items:center;width:min(76vw,290px);border-left:3px solid var(--hot);padding-right:12px}
  .date img{width:62px;aspect-ratio:2/3;object-fit:cover}
  .date div{min-width:0;padding:12px 0}
  .date div:first-child{padding-left:14px}
</style>
