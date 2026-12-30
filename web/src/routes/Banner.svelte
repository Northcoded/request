<script lang="ts">
  // The block every screen opens with: a picture, big lettering, facts between two lines, words and buttons, and the dark box.
  import type { Snippet } from 'svelte';
  import { ArrowLeft } from 'lucide-svelte';
  import TitleBill from './TitleBill.svelte';
  import TitleScores from './TitleScores.svelte';
  import Wall from './Wall.svelte';
  type Row = {value:string;name:string};
  let {name,drawn,facts,cover,art=[],marks=[],busy=false,back,children,stamp,side}:{/** The name in genres.svg, and its width for a height of one. */drawn?:[string,number];/** Where this page belongs. */back?:{label:string;go:()=>void};side?:Snippet;name:string;facts:(string|number|undefined)[];cover?:string;art?:string[];marks?:Row[];busy?:boolean;children:Snippet;stamp?:Snippet}=$props();
</script>
<div class="fnhero desk" class:paper={!!cover}>
  <div class="fnstage">
    {#if cover}{#key cover}
      <img class="fnscene haze" src={cover} alt="" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>
      <img class="fnscene portrait" src={cover} alt="" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>
    {/key}{:else if art.length}<Wall {art}/>{/if}
  </div>
  <div class="fncopy">
    {#if drawn}<h1 class="drawn"><span class="fnunseen">{name}</span><svg style="--w:{drawn[1]}" aria-hidden="true"><use href="/genres.svg#{drawn[0]}"/></svg></h1>
    {:else}<h1><span>{name}</span></h1>{/if}
    <TitleBill kind="" {facts}/>
    <div class="fnunder">
      <div class="fnact">{@render children()}</div>
      {#if side}{@render side()}{:else}<div class="fnside">
        <TitleScores loading={busy&&!marks.length} given={marks.map(m=>({...m,mark:'',ink:'',said:''}))}/>
        {@render stamp?.()}
      </div>{/if}
    </div>
  </div>
  {#if back}<button class="fnback" onclick={back.go}><ArrowLeft size={16}/> {back.label}</button>{/if}
</div>
<style>
  .drawn svg{display:block;width:min(100%,calc(clamp(96px,11vw,176px)*var(--w)));aspect-ratio:var(--w);margin-left:-.01em;fill:currentColor}
</style>
