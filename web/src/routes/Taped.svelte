<script lang="ts">
  // This film at the Internet Archive: the whole of it, and the way it was on TV when someone recorded it.
  import Shelf from './Shelf.svelte';
  import { follow } from './titles';
  import { filmAt, tapedAt, type Find } from './archive.svelte';
  let {film,show=false,open}:{show?:boolean;film:{title:string;year?:number;tmdb?:string};open:(i:Find)=>void}=$props();
  let tapes=$state.raw<Find[]>([]), whole=$state.raw<Find[]>([]);
  $effect(()=>{
    const {title,year}=film;
    tapes=[];whole=[];
    const stop=[follow(tapedAt(title,year,show),v=>tapes=v,()=>{})];
    if(!show&&year)stop.push(follow(filmAt(title,year),v=>whole=v,()=>{}));
    return ()=>stop.forEach(s=>s());
  });
  const known=(t:Find,tag:string)=>({...t,of:{title:film.title,year:film.year,tmdb:film.tmdb,show},tag});
</script>
{#if whole.length}<Shelf row={{name:'At the Internet Archive',items:whole.map(t=>known(t,t.rights??'Full film')),look:'wide'}} {open}/>{/if}
{#if tapes.length}<Shelf row={{name:'Taped off TV',items:tapes.map(t=>known(t,t.year?'Recorded '+t.year:'Internet Archive')),look:'wide'}} {open}/>{/if}
