<script lang="ts" module>
  // Their names in genres.svg, and how wide they are for a height of one.
  export const drawn:Record<string,[string,number]>={Horror:['horror',2.3],Fantasy:['fantasy',2.88],'Science fiction':['sci-fi',2.31],Mystery:['mystery',3.25],Romance:['romance',2.58],History:['history',3],Biography:['biography',3.52],Thriller:['thriller',2.92]};
</script>
<script lang="ts">
  // Genres to walk into, each in lettering that suits it.
  import { genres } from './discover';
  let {go}:{go:(genre:string)=>void}=$props();
</script>
<section class="fnrow" aria-labelledby="moods">
  <div class="fnheading"><h2 id="moods">In the mood for</h2></div>
  <ul>
    {#each genres as g (g)}<li><button aria-label={g} onclick={()=>go(g)}>{#if drawn[g]}<svg style="width:{drawn[g][1]}em" aria-hidden="true"><use href="/genres.svg#{drawn[g][0]}"/></svg>{:else}{g}{/if}</button></li>{/each}
  </ul>
</section>
<style>
  ul{list-style:none;margin:0;padding:12px var(--pad) 8px;display:grid;grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:8px}
  li{display:grid}
  li button{height:clamp(74px,7vw,118px);padding:0 10px!important;background:color-mix(in oklab,var(--hot) 13%,var(--bg))!important;color:var(--ink);font-size:20px!important;font-weight:800!important}
  li:nth-child(even) button{background:color-mix(in oklab,var(--hot) 21%,var(--bg))!important}
  li button:is(:hover,:focus-visible){background:var(--hot)!important;color:var(--bg)!important}
  svg{display:block;max-width:100%;height:1em;font-size:clamp(38px,3vw,54px);fill:currentColor}
  @media(max-width:619px){
    ul{grid-template-columns:1fr 1fr}
    li button{height:66px}
    /* Two columns make a checkerboard. */
    li:is(:nth-child(4n+3)) button{background:color-mix(in oklab,var(--hot) 21%,var(--bg))!important}
    li:nth-child(4n) button{background:color-mix(in oklab,var(--hot) 13%,var(--bg))!important}
  }
</style>
