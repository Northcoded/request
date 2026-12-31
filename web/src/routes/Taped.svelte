<script lang="ts">
  // This film the way it was on TV, when someone recorded it and gave it to the Internet Archive.
  import Shelf from './Shelf.svelte';
  import { follow } from './titles';
  import { tapedAt, type Find } from './archive.svelte';
  let {film,open}:{film:{title:string;year?:number;tmdb?:string};open:(i:Find)=>void}=$props();
  let tapes=$state.raw<Find[]>([]);
  $effect(()=>{
    const {title,year}=film;
    tapes=[];
    return follow(tapedAt(title,year),v=>tapes=v,()=>{});
  });
</script>
{#if tapes.length}<Shelf row={{name:'Taped off TV',items:tapes.map(t=>({...t,of:{title:film.title,year:film.year,tmdb:film.tmdb},tag:t.year?'Recorded '+t.year:'Internet Archive'})),look:'wide'}} {open}/>{/if}
