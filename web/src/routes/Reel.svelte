<script lang="ts">
  // One movie or season on the Downloads page, in the same card as an audiobook.
  import { Film } from 'lucide-svelte';
  import { titleAddress } from './address';
  import Disc from './Disc.svelte';
  import { called } from './Picture.svelte';
  import type { Reels, Title } from './downloads.svelte';
  let {title:t,reels}:{title:Title;reels:Reels}=$props();
  let broken=$state(false);
  const word=$derived(t.state==='going'?(t.progress?Math.floor(t.progress*100)+'%':'On the way'):t.state==='ready'?'Ready':t.state==='stopped'?(t.lost?'Gone':'Failed'):t.subscription?'Subscribed':t.batch?'Queued':t.last?day(t.last):'No date yet');
  const page=$derived(t.tmdb?titleAddress(t.kind,t.tmdb,t.title,t.season):undefined);
  function day(d:string){return new Date(d+'T12:00').toLocaleDateString([],{day:'numeric',month:'short',...(d.slice(0,4)===String(new Date().getFullYear())?{}:{year:'numeric'})})}
</script>
<article class="job reel">
  <div class="thumb" class:playing={t.state==='going'}>
    {#if t.poster&&!broken}<img src={t.poster} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={()=>broken=true}/>{:else}<span class="blank"><Film size={24}/></span>{/if}
    {#if t.state==='going'}<div class="tray"><Disc kind={t.kind} tmdb={t.tmdb} poster={broken?undefined:t.poster} share={t.progress}/></div>{/if}
  </div>
  <div class="info">
    <div class="line">
      <div><strong>{t.title}</strong><small>{[t.season!=null?'Season '+t.season:t.year??'Movie',t.episode?'Episode '+t.episode:'',called(t.quality)].filter(Boolean).join(' · ')}</small></div>
      <b class:failed={t.state==='stopped'} class:done={t.state==='ready'}>{word}</b>
    </div>
    {#if t.state==='going'}
      <div class="transfer-progress">
        {#if t.progress}<progress aria-label={'Progress for '+t.title} max="1" value={t.progress}></progress>{:else}<progress aria-label={'Working on '+t.title}></progress>{/if}
        <small>{t.message}</small>
      </div>
    {:else if t.subscription}<small>{t.ended?'This series has ended.':t.last?'Next episode on '+day(t.last)+'.':'Request gets new episodes as they air.'}{t.pending?' Looking for '+t.pending+(t.pending===1?' episode.':' episodes.'):''}</small>
    {:else if t.batch}<small>Checking this season for missing episodes.</small>
    {:else if t.state==='waiting'}<small>{t.kind==='movie'?(t.last?'It’s out at home '+day(t.last)+'. Request looks for it from then on.':t.looking?'Request looks every day until there’s a good copy.':'Request looks for it as soon as it’s out at home.')
      :t.last?'The last episode is out '+day(t.last)+'. Request gets the whole season after that.':'Request gets the whole season once the last episode is out.'}</small>
    {:else if t.message}<small>{t.message}</small>{/if}
    <div class="reelacts">
      {#if t.link&&t.state==='ready'}<a class="primary" href={t.link} target="_blank" rel="noreferrer">Watch in Jellyfin ↗</a>{/if}
      {#if t.state==='stopped'}<button class="primary" disabled={!!reels.busy} onclick={()=>reels.again(t)}>{reels.busy===t.key?'Working…':t.lost?'Get it again':t.other?'Try another copy':'Try again'}</button>{/if}
      {#if page}<a class="aside" href={page}>{t.kind==='tv'?'Show page':'Movie page'}</a>{/if}
      {#if t.state==='going'&&t.key.startsWith('ask')}<button class="aside" disabled={!!reels.busy} aria-label={'Stop getting '+t.title} onclick={()=>reels.stop(t)}>{reels.busy===t.key?'Stopping…':'Stop'}</button>{/if}
      {#if t.state==='stopped'&&!t.home&&t.tmdb&&!t.episode}<button class="aside" disabled={!!reels.busy} aria-label={'Keep looking for '+t.title} onclick={()=>reels.wait(t)}>Keep looking</button>{/if}
      {#if t.state==='stopped'&&t.home}<button class="aside" disabled={!!reels.busy} aria-label={'Clear out '+t.title} onclick={()=>reels.clear(t)}>Clear it out</button>
      {:else if t.state==='stopped'}<button class="aside" disabled={!!reels.busy} aria-label={'Remove '+t.title+' from the list'} onclick={()=>reels.dismiss(t)}>Remove</button>{/if}
      {#if t.subscription}<button class="aside" disabled={!!reels.busy} aria-label={'Unsubscribe from '+t.title} onclick={()=>reels.unsubscribe(t)}>Unsubscribe</button>
      {:else if t.state==='waiting'}<button class="aside" disabled={!!reels.busy} aria-label={'Stop waiting for '+t.title} onclick={()=>reels.stopWaiting(t)}>Stop waiting</button>{/if}
    </div>
  </div>
</article>
<style>
  /* While it is on its way, its disc spins on the case. */
  .thumb{overflow:hidden}
  .playing img{filter:brightness(.42) saturate(.9)}
  .playing .tray{position:absolute;left:50%;top:50%;width:80%;translate:-50% -50%;pointer-events:none}
  .playing .tray :global(img){filter:none}
  .blank{display:grid;place-items:center;height:100%;opacity:.6}
  .reelacts{display:flex;flex-wrap:wrap;align-items:center;gap:4px 18px;margin-top:12px}
  .reelacts .primary{margin:0}
  .reelacts .aside{display:inline-flex;align-items:center;min-height:44px;margin:0;padding:0;font-size:15px;font-weight:700;color:#f6f3ec;opacity:.85;background:none;border:0;text-decoration:none}
  .aside:hover{text-decoration:underline}
</style>
