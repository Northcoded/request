<script lang="ts">
  import {hidden} from './hidden.svelte';
  // The dark box for a book: what listeners and readers gave it, its prizes, and whether it was filmed.
  import audible from 'simple-icons/icons/audible.svg?raw';
  import Stamp from './Stamp.svelte';
  import TitleScores from './TitleScores.svelte';
  import TitleHonours from './TitleHonours.svelte';
  import { titleAddress } from './address';
  import type { Card } from './titles';
  import type { Known } from './book.svelte';
  let {known,open}:{known:Known;open:(c:Card)=>void}=$props();
  const mic='<svg viewBox="0 0 24 24"><path d="M12 1.5a4 4 0 0 0-4 4v6a4 4 0 0 0 8 0v-6a4 4 0 0 0-4-4ZM4.5 11h2.2a5.3 5.3 0 0 0 10.6 0h2.2a7.5 7.5 0 0 1-6.4 7.4v2h3.4v2.1h-9v-2.1h3.4v-2A7.5 7.5 0 0 1 4.500 11Z"/></svg>';
  const pages='<svg viewBox="0 0 24 24"><path d="M1.500 4.200C5 3 8.500 3.400 11.200 5.300v15.200C8.500 18.700 5 18.400 1.500 19.500Zm21 0C19 3 15.500 3.400 12.800 5.300v15.200c2.700-1.800 6.200-2.100 9.700-1Z"/></svg>';
  const of=' out of 5';
  const marks=$derived([
    ...(known.sound?.overall?[{value:known.sound.overall.value.toFixed(1),name:'Audible',mark:audible,ink:'#f8991c',said:of}]:[]),
    ...(known.sound?.voice?[{value:known.sound.voice.value.toFixed(1),name:'Narration',mark:mic,ink:'var(--ink)',said:of}]:[]),
    ...(known.readers?[{value:known.readers.value.toFixed(1),name:'Open Library',mark:pages,ink:'var(--ink)',said:of}]:[]),
  ]);
  const film=$derived(known.world?.screen.find(hidden.visible));
  const more=$derived((known.world?.screen.filter(hidden.visible).length??0)-1);
  const many=(n:number)=>new Intl.NumberFormat('en-US',{notation:'compact',maximumFractionDigits:1}).format(n);
  const long=$derived(known.sound?.minutes??0);
</script>
<div class="fnside">
  <TitleScores loading={known.loading} given={marks}/>
  <TitleHonours honours={known.world?.honours??[]}/>
  {#if film}
    <Stamp name="On screen" label="On screen" word={film.kind==='tv'?'Also a show':'Also a movie'} mood="open">
      <a class="film" href={titleAddress(film.kind,film.tmdb??'',film.title)} onclick={e=>{if(!e.metaKey&&!e.ctrlKey&&!e.shiftKey){e.preventDefault();open(film)}}}>
        {#if film.backdrop||film.poster}<img src={(film.backdrop||film.poster||'').replace('/w1280/','/w300/')} alt="" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/if}
        <span><strong>{film.title}</strong><small>{film.year??''}{more>0?' · and '+more+' more':''}</small></span>
      </a>
    </Stamp>
  {:else if long&&known.world}
    <Stamp name="Listening time" label="Listening time" word={(long>=60?Math.floor(long/60)+' h ':'')+(long%60?long%60+' min':'')} mood="open"
      facts={[...(known.sound?.story?[{label:'Story',value:known.sound.story.value.toFixed(1)}]:[]),...(known.sound?.overall?[{label:'Ratings',value:many(known.sound.overall.count)}]:[])]}/>
  {/if}
</div>
<style>
  .film{grid-column:1/-1;position:relative;display:flex!important;align-items:end!important;justify-content:start!important;padding:0!important;color:var(--ink)!important;min-height:clamp(92px,38cqw,128px);overflow:hidden;color:var(--ink);text-decoration:none;text-transform:none;isolation:isolate}
  .film img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;z-index:-2;transition:scale .5s}
  .film:after{content:"";position:absolute;inset:0;z-index:-1;background:linear-gradient(0deg,#000d,#0003 75%)}
  .film:hover img{scale:1.05}
  .film:focus-visible{outline:3px solid var(--ink);outline-offset:-3px}
  .film span{padding:10px var(--gap,14px) 12px;display:grid;gap:3px}
  .film strong{font-size:17px;font-weight:800;line-height:1.1}
  .film small{color:inherit;font-size:14px;font-weight:600;opacity:.9}
</style>
