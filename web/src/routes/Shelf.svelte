<script lang="ts" module>
  export type Shown = {/** Picked by hand for a mood. */pick?:boolean;watched?:boolean;progress?:number;id:string;kind:string;title:string;year?:number;tmdb?:string;poster?:string;backdrop?:string;author?:string;tag?:string;link?:string;/** On its way, and how far along. */going?:boolean;share?:number;
    book?:{author:string;progress:number|null;finished:boolean}};
  /** `wide` shows pictures instead of posters, `ten` puts numbers behind them, `grand` is one of wide cards, `square` is for audiobooks.
   *  `grid` and `covers` show all of it at once. */
  export type Look = 'wide'|'ten'|'grand'|'square'|'grid'|'covers';
  export type Row<T extends Shown = Shown> = {name:string;items:T[];note?:string;look?:Look;/** Where the rest is. */more?:{label:string;go:()=>void;/** Does something here, rather than leading somewhere. */on?:boolean}};
</script>
<script lang="ts" generics="T extends Shown">
  // One shelf. Not all of them look alike, and one or two titles share the full width, so there is never a hole.
  import { ChevronLeft, ChevronRight } from 'lucide-svelte';
  import {impressions} from './daily';
  import Playback from './Playback.svelte';
  import QuickStar from './QuickStar.svelte';
  import {keyed,tapped} from './quick.svelte';
  import {SvelteSet} from 'svelte/reactivity';
  import {shelfWindow,cardSources} from './shelfWindow';
  import {artwork} from './artwork';
  import Grand from './Grand.svelte';
  import { inside } from './inside.svelte';
  import { ages } from './ages.svelte';
  import { ahead as preload, arrive } from './motion';
  let {row,track=false,couch=false,turning=false,bare=false,open,near=()=>{},away=()=>{}}:{row:Row<T>;track?:boolean;couch?:boolean;turning?:boolean;/** Without a heading. */bare?:boolean;open:(i:T)=>void;near?:(i:T)=>void;away?:()=>void}=$props();
  const all=$derived(row.look==='grid'||row.look==='covers'), few=$derived(!row.note&&row.items.length<3&&!all), grand=$derived(few||row.look==='grand'), wide=$derived(row.look==='wide');
  let rail=$state<HTMLElement>();
  $effect(()=>{
    if(!rail||!track)return;
    return impressions(rail,row.items);
  });
  const virtual=$derived(!grand&&!all&&row.items.length>24);
  const active=new SvelteSet<number>();
  function observe(node:HTMLElement,large:boolean){
    let action=large?shelfWindow(node,active):preload(node);
    return {
      update(next:boolean){
        if(next===large)return;
        action.destroy();large=next;
        action=large?shelfWindow(node,active):preload(node);
      },
      destroy(){action.destroy()}
    };
  }
  const move=(n:number)=>rail?.scrollBy({left:n*rail.clientWidth*.83});
  const notes=$derived(!grand&&(wide||all||row.look==='square'));
  /** A name that shouts, goes on and on, or is written in shorthand. */
  const messy=(t:string)=>t.length>56||/\bwoc\b/i.test(t)||t.length>8&&t.replace(/[^A-Z]/g,'').length>t.replace(/[^\p{L}]/gu,'').length*.6;
  const said=(i:T)=>i.kind==='archive'?i.tag??'':i.tag||i.book?.author||i.author||[i.kind==='tv'?'Series':i.kind==='book'?'Book':'Movie',i.year].filter(Boolean).join(' · ');
</script>
<div class="fnrow" class:turning>
  {#if !bare}<div class="fnheading">
    <h2>{row.name}</h2>{#if row.note}<span>{row.note}</span>{/if}
    {#if row.more}<button class="fnall" aria-pressed={row.more.on} onclick={row.more.go}>{row.more.label}{#if row.more.on==null}<ChevronRight size={17} strokeWidth={2.6}/>{/if}</button>{/if}
    {#if !all}
      <button class="fnslide" aria-label={'Previous '+row.name} onclick={()=>move(-1)}><ChevronLeft/></button>
      <button class="fnslide" aria-label={'Next '+row.name} onclick={()=>move(1)}><ChevronRight/></button>
    {/if}
  </div>{/if}
  <div use:observe={virtual} bind:this={rail} class="fnrail" data-row={row.name} class:land={wide&&!grand} class:ten={row.look==='ten'&&!few} class:square={(row.look==='square'||row.look==='covers')&&!few} class:grands={grand} class:few class:gridresults={all}>
    {#each row.items as card,n}
      {#if grand}<Grand item={card} line={said(card)} age={couch?ages.of(card):undefined} open={()=>open(card)} near={()=>near(card)} {away}/>
      {:else}
        {@const src=wide?card.backdrop||card.poster:card.poster}
        <button class="fntile" data-id={card.id} onclick={e=>tapped(e,card,()=>open(card))} onkeydown={e=>keyed(e,card)} onpointerenter={()=>near(card)} onpointerleave={away} onfocus={()=>near(card)}>
          {#if virtual&&!active.has(n)}
            <span class="placeholder">{card.title}</span>
          {:else}
          {#if row.look==='ten'}<i class="fnrank" aria-hidden="true">{n+1}</i>{/if}
          <span class="fnart">{card.title}
            {#if src}{#key src}<img use:arrive srcset={cardSources(src)} sizes={wide?'clamp(235px, 22vw, 440px)':row.look==='grid'?'180px':'clamp(142px, 13vw, 266px)'} src={src} alt="" decoding="async" loading={virtual?'eager':'lazy'} referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/key}{:else if card.pick&&card.tmdb}{#key card.id}<img hidden use:artwork={card} alt="" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/key}{/if}
            {#if couch&&ages.of(card)}<b class="fnage" title="Common Sense Media: age {ages.of(card)} and up">{ages.of(card)}+</b>{/if}
            <Playback done={card.book?.finished||card.watched} progress={card.book?.progress??card.progress} book={card.kind==='book'}/>
            <QuickStar item={card}/>
          </span>
          {@const told=notes&&inside.has(card)?inside.of(card.id):undefined}
          <strong class:two={notes&&card.kind==='archive'} use:inside.see={notes&&inside.has(card)?card.id:undefined}>{told?.title&&messy(card.title)?told.title:card.title}</strong>
          {#if told?.text}{#key told.text}<span class="told">{told.text}</span>{/key}{/if}
          {#if said(card)||!notes}<span>{said(card)}</span>{/if}
          {/if}
        </button>
      {/if}
    {/each}
  </div>
</div>
<style>
  .fntile .two{white-space:normal;display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;line-height:1.25;text-wrap:pretty}
  .fntile>.told{display:-webkit-box;white-space:normal;opacity:1;-webkit-line-clamp:4;line-clamp:4;-webkit-box-orient:vertical;overflow:hidden;margin:4px 0 5px;font-size:15px;line-height:1.38;text-wrap:pretty;animation:told .4s}
  @keyframes told{from{opacity:0}}
  @media(prefers-reduced-motion:reduce){.fntile>.told{animation:none}}
  .fntile>span.placeholder{display:block;line-height:20px;padding-bottom:18px;font-weight:700}
  .placeholder:before{content:'';display:block;aspect-ratio:2/3;margin-bottom:10px;background:var(--bg)}
  .land .placeholder:before{aspect-ratio:16/9}
  .square .placeholder:before{aspect-ratio:1}
</style>
