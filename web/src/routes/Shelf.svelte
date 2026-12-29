<script lang="ts" module>
  export type Shown = {id:string;kind:string;title:string;year?:number;tmdb?:string;poster?:string;backdrop?:string;author?:string;tag?:string;link?:string;/** On its way, and how far along. */going?:boolean;share?:number;
    book?:{author:string;progress:number|null;finished:boolean}};
  /** `wide` shows pictures instead of posters, `ten` puts numbers behind them, `grand` is one of wide cards, `square` is for audiobooks.
   *  `grid` and `covers` show all of it at once. */
  export type Look = 'wide'|'ten'|'grand'|'square'|'grid'|'covers';
  export type Row<T extends Shown = Shown> = {name:string;items:T[];note?:string;look?:Look;/** Where the rest is. */more?:{label:string;go:()=>void}};
</script>
<script lang="ts" generics="T extends Shown">
  // One shelf. Not all of them look alike, and one or two titles share the full width, so there is never a hole.
  import { ChevronLeft, ChevronRight } from 'lucide-svelte';
  import Grand from './Grand.svelte';
  import { ages } from './ages.svelte';
  import { ahead as preload, arrive } from './motion';
  let {row,couch=false,turning=false,bare=false,open,near=()=>{},away=()=>{}}:{row:Row<T>;couch?:boolean;turning?:boolean;/** Without a heading. */bare?:boolean;open:(i:T)=>void;near?:(i:T)=>void;away?:()=>void}=$props();
  const all=$derived(row.look==='grid'||row.look==='covers'), few=$derived(row.items.length<3&&!all), grand=$derived(few||row.look==='grand'), wide=$derived(row.look==='wide');
  let rail=$state<HTMLElement>();
  const move=(n:number)=>rail?.scrollBy({left:n*rail.clientWidth*.83});
  const said=(i:T)=>i.tag||i.book?.author||i.author||[i.kind==='tv'?'Series':i.kind==='book'?'Book':'Movie',i.year].filter(Boolean).join(' · ');
</script>
<div class="fnrow" class:turning>
  {#if !bare}<div class="fnheading">
    <h2>{row.name}</h2>{#if row.note}<span>{row.note}</span>{/if}
    {#if row.more}<button class="fnall" onclick={row.more.go}>{row.more.label}<ChevronRight size={17} strokeWidth={2.6}/></button>{/if}
    {#if !all}
      <button class="fnslide" aria-label={'Previous '+row.name} onclick={()=>move(-1)}><ChevronLeft/></button>
      <button class="fnslide" aria-label={'Next '+row.name} onclick={()=>move(1)}><ChevronRight/></button>
    {/if}
  </div>{/if}
  <div use:preload bind:this={rail} class="fnrail" data-row={row.name} class:land={wide&&!grand} class:ten={row.look==='ten'&&!few} class:square={(row.look==='square'||row.look==='covers')&&!few} class:grands={grand} class:few class:gridresults={all}>
    {#each row.items as card,n}
      {#if grand}<Grand item={card} line={said(card)} age={couch?ages.of(card):undefined} onclick={()=>open(card)} near={()=>near(card)} {away}/>
      {:else}
        {@const src=wide?card.backdrop||card.poster:card.poster}
        <button class="fntile" data-id={card.id} onclick={()=>open(card)} onpointerenter={()=>near(card)} onpointerleave={away} onfocus={()=>near(card)}>
          {#if row.look==='ten'}<i class="fnrank" aria-hidden="true">{n+1}</i>{/if}
          <span class="fnart">{card.title}
            {#if src}{#key src}<img use:arrive src={src} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/key}{/if}
            {#if couch&&ages.of(card)}<b class="fnage" title="Common Sense Media: age {ages.of(card)} and up">{ages.of(card)}+</b>{/if}
            {#if card.book?.progress&&!card.book.finished}<span class="fnprogress" style:width="{card.book.progress*100}%"></span>{/if}
          </span>
          <strong>{card.title}</strong>
          <span>{said(card)}</span>
        </button>
      {/if}
    {/each}
  </div>
</div>
