<script lang="ts">
  // The block every screen opens with: a picture, big lettering, facts between two lines, words and buttons, and the dark box.
  import type { Snippet } from 'svelte';
  import TitleBill from './TitleBill.svelte';
  import TitleScores from './TitleScores.svelte';
  import Wall from './Wall.svelte';
  type Row = {value:string;name:string};
  let {name,facts,cover,art=[],marks=[],busy=false,children,stamp,side}:{side?:Snippet;name:string;facts:(string|number|undefined)[];cover?:string;art?:string[];marks?:Row[];busy?:boolean;children:Snippet;stamp?:Snippet}=$props();
</script>
<div class="fnhero desk" class:paper={!!cover}>
  <div class="fnstage">
    {#if cover}{#key cover}
      <img class="fnscene haze" src={cover} alt="" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>
      <img class="fnscene portrait" src={cover} alt="" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>
    {/key}{:else if art.length}<Wall {art}/>{/if}
  </div>
  <div class="fncopy">
    <h1><span>{name}</span></h1>
    <TitleBill kind="" {facts}/>
    <div class="fnunder">
      <div class="fnact">{@render children()}</div>
      {#if side}{@render side()}{:else}<div class="fnside">
        <TitleScores loading={busy&&!marks.length} given={marks.map(m=>({...m,mark:'',ink:'',said:''}))}/>
        {@render stamp?.()}
      </div>{/if}
    </div>
  </div>
</div>
