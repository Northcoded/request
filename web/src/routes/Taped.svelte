<script lang="ts">
  // This film at the Internet Archive: the whole of it, and everything that goes with it, one kind at a time.
  import { ExternalLink } from 'lucide-svelte';
  import Chips from './Chips.svelte';
  import Commentary from './Commentary.svelte';
  import Shelf from './Shelf.svelte';
  import { follow, once } from './titles';
  import { extrasAt, filmAt, KINDS, lookOf, nameOf, sharesAt, tapedAt, voicesAt, type Find, type Goods, type Voice } from './archive.svelte';
  let {film,show=false,open,held=()=>{}}:{show?:boolean;film:{title:string;year?:number;tmdb?:string};open:(i:Find)=>void;/** A copy that is this film for certain. */held?:(f:Find|undefined)=>void}=$props();
  let tapes=$state.raw<Find[]>([]), whole=$state.raw<Find[]>([]), extras=$state.raw<Find[]>([]), voices=$state.raw<Voice[]>([]), finds=$state.raw<Partial<Record<Goods,Find[]>>>({});
  let picked=$state('');
  $effect(()=>{
    const {title,year,tmdb}=film;
    let live=true;
    tapes=[];whole=[];extras=[];voices=[];finds={};picked='';held(undefined);
    const stop=[follow(tapedAt(title,year,show),v=>tapes=v,()=>{})];
    if(!show&&year)stop.push(follow(filmAt(title,year,tmdb),v=>{whole=v;const sure=v.find(f=>f.sure);held(sure&&known(sure,''))},()=>{}),follow(extrasAt(title,year),v=>extras=v,()=>{}),follow(voicesAt(title,year),v=>voices=v,()=>{}));
    if(!show&&tmdb)void once<Partial<Record<Goods,Find[]>>>(sharesAt(tmdb)).then(v=>{if(live)finds=v},()=>{});
    return ()=>{live=false;stop.forEach(s=>s())};
  });
  const known=(t:Find,tag:string)=>({...t,of:{title:film.title,year:film.year,tmdb:film.tmdb,show},tag});
  const size=(b?:number|null)=>b?(b>=1e9?(b/1e9).toFixed(1)+' GB':Math.round(b/1e6)+' MB'):'';
  // The index knows tapes of several films. The search finds the ones named after this film.
  const rows=$derived.by(()=>{
    const own=finds.tape??[], had=new Set(own.map(t=>nameOf(t.id)));
    const all:{id:string;name:string;look:'wide'|'square'|undefined;items:Find[]}[]=[];
    for(const k of Object.keys(KINDS) as Goods[]){
      if(k==='site')continue;
      const items=(finds[k]??[]).map(t=>known(t,t.tag??''));
      if(k==='tape')items.push(...tapes.filter(t=>!had.has(nameOf(t.id))).map(t=>known(t,t.year?'Recorded '+t.year:'Internet Archive')));
      if(items.length)all.push({id:k,name:KINDS[k].name,look:lookOf(k),items});
      if(k==='review'&&extras.length)all.push({id:'extras',name:'Extras',look:'wide',items:extras.map(t=>known(t,[t.what,t.year].filter(Boolean).join(' · ')))});
    }
    return all;
  });
  const now=$derived(rows.find(r=>r.id===picked)??rows[0]);
  const first=$derived(finds.site?.[0]);
</script>
{#if whole.length}<Shelf row={{name:'At the Internet Archive',items:whole.map(t=>known(t,['Full film',size(t.bytes),t.rights].filter(Boolean).join(' · '))),look:'wide'}} {open}/>{/if}
{#if voices.length}{#key film.tmdb+film.title}<Commentary {film} {voices} copies={whole}/>{/key}{/if}
{#if now||first}<section class="goes" aria-label="From the Archive">
  {#if rows.length>1}<Chips label="From the Archive" bind:value={()=>now.id,v=>picked=v} options={rows.map(r=>({value:r.id,name:r.name,count:r.items.length}))}/>{/if}
  {#if now}{#key now.id}<Shelf row={{name:now.name,items:now.items,look:now.look}} {open}/>{/key}{/if}
  {#if first?.url}<a class="fnoutline" href={first.url} target="_blank" rel="noreferrer">Its website in {first.tag} <ExternalLink size={15}/></a>{/if}
</section>{/if}
<style>
  .goes{margin-bottom:34px}
  .goes :global(.chips){margin-bottom:16px}
  a{margin:0 var(--pad)}
</style>
