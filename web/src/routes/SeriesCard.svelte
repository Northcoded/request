<script lang="ts">
  import {titleAddress} from './address';
  import {loadInfo} from './titles';
  import {contents} from './series';
  import type {Title,Reels} from './downloads.svelte';
  let {rows,reels}:{rows:Title[];reels:Reels}=$props();
  const show=$derived(rows[0]);
  const page=$derived(titleAddress('tv',show.tmdb!,show.title));
  const sub=$derived(reels.waiting.find(t=>t.subscription&&t.tmdb===show.tmdb));
  const sorted=$derived([...rows].sort((a,b)=>(a.season??0)-(b.season??0)||(a.episode??0)-(b.episode??0)));
  let dialog:HTMLDialogElement, open=$state(false);
  let poster=$state<string>();
  $effect(()=>{
    const tmdb=show.tmdb;
    let active=true;
    loadInfo({kind:'tv',tmdb}).then(info=>{if(active)poster=info.card?.poster??undefined}).catch(()=>{});
    return ()=>{active=false};
  });
</script>
<a class="poster" href={page} aria-label={'Open '+show.title}>
  <b class="plain" aria-hidden="true">{show.title}</b>
  {#key poster}{#if poster||sub?.poster||show.poster}<img src={poster||sub?.poster||show.poster} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/if}{/key}
  <i>Episodes</i>
</a>
<a class="name" href={page}>{show.title}</a>
<small>{contents(rows)}</small>
{#if sub}<small>Subscribed{sub.last?' · Next '+sub.last:''}</small>{/if}
<button aria-label={'Manage '+show.title} onclick={()=>{open=true;dialog.showModal()}}>Manage</button>
<dialog bind:this={dialog} aria-label={show.title} onclose={()=>open=false}>
  <header><strong>{show.title}</strong><button onclick={()=>dialog.close()}>Close</button></header>
  <div>
    <button disabled={!!reels.busy||rows.every(t=>t.kept)} onclick={()=>reels.manageReady(rows,'keep')}>Keep all</button>
    <button disabled={!!reels.busy} onclick={()=>reels.manageReady(rows,'done')}>Done with all</button>
  </div>
  {#each sorted as t (t.key)}
    <div>
      <a href={titleAddress('tv',t.tmdb!,t.title,t.season)}>Season {t.season}{t.episode?' · Episode '+t.episode:''}</a>
      {#if t.link}<a href={t.link} target="_blank" rel="noreferrer">Watch ↗</a>{/if}
      <button disabled={!!reels.busy} aria-pressed={!!t.kept} onclick={()=>reels.hold(t)}>{t.kept?'Kept':'Keep'}</button>
      <button disabled={!!reels.busy} onclick={()=>reels.clear(t)}>Done watching</button>
    </div>
  {/each}
  {#if open}<p role="status">{reels.said}</p>{/if}
</dialog>
<style>
  dialog{margin:auto;padding:0 18px;width:min(95vw,36rem);height:fit-content;max-height:80dvh;color:#fff9eb;background:#191613;border:1px solid #ffffff50}
  dialog::backdrop{background:#000b}
  header,div{display:flex;align-items:center;flex-wrap:wrap;gap:0 14px;border-bottom:1px solid #fff3}
  header{position:sticky;top:0;background:#191613;justify-content:space-between}
  dialog a:first-child{margin-right:auto}
  dialog :is(a,button){display:inline-flex;align-items:center;min-height:44px;color:inherit;font-size:15px;font-weight:650;padding:0}
  dialog button[aria-pressed=true]{color:#4fd685}
</style>
