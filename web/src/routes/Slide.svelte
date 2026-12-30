<script lang="ts">
import { cachedArt } from './shelfWindow';

  // One of the titles a tab opens with. A phone gets the picture, the lettering, what it scored and one row of buttons.
  // A wide screen has room for the whole block.
  import type { Snippet } from 'svelte';
  import { fade, fly } from 'svelte/transition';
  import { prefersReducedMotion } from 'svelte/motion';
  import TitleAir from './TitleAir.svelte';
  import TitleBill from './TitleBill.svelte';
  import TitleGenres from './TitleGenres.svelte';
  import TitleMoney from './TitleMoney.svelte';
  import TitleName from './TitleName.svelte';
  import TitleReview from './TitleReview.svelte';
  import TitleScores from './TitleScores.svelte';
  import Blurb from './Blurb.svelte';
  import BookSide from './BookSide.svelte';
  import { Billing, Cast } from './billing.svelte';
  import { Known } from './book.svelte';
  import { arrive, sharpen } from './motion';
  import { canDetail, type Card } from './titles';
  import type { Colour } from './colour';
  type Shown = {id:string;kind:string;title:string;tmdb?:string;year?:number;minutes?:number;overview?:string;poster?:string;backdrop?:string;author?:string;why?:string;line?:string;book?:{author:string;reader:string}};
  let {item:i,live,near,couch,colour,read,open,buttons}:{item:Shown;live:boolean;/** Close enough to have everything ready. */near:boolean;couch:boolean;colour:Colour;
    read:(img:HTMLImageElement)=>void;open:(c:Card)=>void;buttons:Snippet<[Billing]>}=$props();
  let woken=$state(false);
  // Once it has been close, it keeps what it knows.
  $effect.pre(()=>{if(near)woken=true});
  const paper=$derived(i.kind==='book'), key=$derived(canDetail(i)?i.kind+'/'+i.tmdb:'');
  const bill=new Billing(()=>woken?key:''), cast=new Cast(()=>woken&&key.startsWith('tv/')?key.slice(3):'');
  const novel=new Known(()=>woken&&paper?{title:i.title,author:i.book?.author||i.author||'',work:i.id}:undefined);
  const slow=$derived(prefersReducedMotion.current?0:700);
  const waiting=$derived(!!key&&!bill.rated);
</script>
<div class="fnhero slide" class:paper class:live class:titled={!!key} inert={!live} role="group" aria-label={i.title} style="--l:{colour.l};--s:{colour.s};--hue:{colour.h}">
  <div class="fnstage">
    {#if woken&&(i.backdrop||i.poster)}
      {#if !i.backdrop}<img class="fnscene haze" src={i.poster} alt="" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/if}
      <img use:arrive use:sharpen={live?i.backdrop:undefined} class="fnscene" class:portrait={!i.backdrop} src={cachedArt(i.backdrop||i.poster)} fetchpriority={live?'high':'low'} crossorigin={paper?undefined:'anonymous'} alt="" referrerpolicy="no-referrer"
        onload={e=>read(e.currentTarget as HTMLImageElement)} onerror={e=>e.currentTarget.setAttribute('hidden','')}/>
    {/if}
  </div>
  {#if cast.figure}<img class="fnfigure" src={cast.figure} alt="" in:fly={{x:slow?70:0,duration:slow}} out:fade={{duration:slow/2}}/>{/if}
  <div class="fncopy">
    {#if i.why}<p class="fnwhy">{i.why}</p>{/if}
    <TitleName id={live?'friday-title':undefined} title={i.title} kind={i.kind} tmdb={i.tmdb} ask={woken}/>
    <TitleBill kind={i.kind} year={i.year} minutes={i.minutes} info={bill.info}
      facts={paper?novel.facts(i.book?.author||i.author||'',i.year,i.book?.reader,i.minutes):undefined}/>
    <div class="fnunder">
      <div class="fnact">
        {#if bill.info?.tagline}<p class="fnline">{bill.info.tagline}</p>
        {:else if i.line}<p class="fnline">“{i.line}”</p>
        {:else if paper&&novel.sound?.series}<p class="fnline">{novel.sound.series}{novel.sound.place?' · Book '+novel.sound.place:''}</p>{/if}
        {#if i.overview||novel.sound?.about}<Blurb text={i.overview||novel.sound?.about||''} full={false}/>{/if}
        <TitleGenres info={bill.info} age={bill.scores?.age} title={i.title} waiting={couch&&!!bill.info?.imdb&&waiting}/>
        {#if paper&&novel.review}<TitleReview review={novel.review}/>{/if}
        {@render buttons(bill)}
      </div>
      {#if paper}<BookSide known={novel} {open}/>
      {:else}<div class="fnside"><TitleScores info={bill.info} scores={bill.scores} loading={waiting}/>
        {#if bill.scores?.age}<span class="fnsuits">{bill.scores.age.age}+</span>{/if}
        {#if i.kind==='tv'}<TitleAir info={bill.info}/>{:else}<TitleMoney info={bill.info} scores={bill.scores}/>{/if}</div>{/if}
    </div>
  </div>
</div>
