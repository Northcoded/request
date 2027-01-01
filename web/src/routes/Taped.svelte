<script lang="ts">
  // This film at the Internet Archive: the whole of it, what goes with it, and the way it was on TV when someone recorded it.
  import Shelf from './Shelf.svelte';
  import { follow } from './titles';
  import { extrasAt, filmAt, tapedAt, type Find } from './archive.svelte';
  let {film,show=false,open,held=()=>{}}:{show?:boolean;film:{title:string;year?:number;tmdb?:string};open:(i:Find)=>void;/** A copy that is this film for certain. */held?:(f:Find|undefined)=>void}=$props();
  let tapes=$state.raw<Find[]>([]), whole=$state.raw<Find[]>([]), extras=$state.raw<Find[]>([]);
  $effect(()=>{
    const {title,year,tmdb}=film;
    tapes=[];whole=[];extras=[];held(undefined);
    const stop=[follow(tapedAt(title,year,show),v=>tapes=v,()=>{})];
    if(!show&&year)stop.push(follow(filmAt(title,year,tmdb),v=>{whole=v;const sure=v.find(f=>f.sure);held(sure&&known(sure,''))},()=>{}),follow(extrasAt(title,year),v=>extras=v,()=>{}));
    return ()=>stop.forEach(s=>s());
  });
  const known=(t:Find,tag:string)=>({...t,of:{title:film.title,year:film.year,tmdb:film.tmdb,show},tag});
</script>
{#if whole.length}<Shelf row={{name:'At the Internet Archive',items:whole.map(t=>known(t,t.rights??'Full film')),look:'wide'}} {open}/>{/if}
{#if extras.length}<Shelf row={{name:'Extras',items:extras.map(t=>known(t,[t.what,t.year].filter(Boolean).join(' · '))),look:'wide'}} {open}/>{/if}
{#if tapes.length}<Shelf row={{name:'Taped off TV',items:tapes.map(t=>known(t,t.year?'Recorded '+t.year:'Internet Archive')),look:'wide'}} {open}/>{/if}
