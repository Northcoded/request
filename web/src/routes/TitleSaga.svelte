<script lang="ts">
  import QuickStar from './QuickStar.svelte';
  import {keyed,tapped} from './quick.svelte';
  import {hidden} from './hidden.svelte';
  // The rest of the family: the film series, the worlds it belongs to, and what it came from or led to.
  // One shelf, and its names are the tabs.
  import { untrack } from 'svelte';
  import { ahead } from './motion';
  import { ages } from './ages.svelte';
  import { collectionAt, follow, sagaAt, universeAt, type Card, type Info, type Saga } from './titles';
  let {item,info,couch=false,open}:{item:{title:string;tmdb?:string;kind:string};info?:Info;couch?:boolean;open:(c:Card)=>void}=$props();
  type Group = {name:string;titles:(Card&{tag?:string})[];list?:number;count?:number};
  let series=$state.raw<{name:string|null;titles:Card[]}>(), saga=$state.raw<Saga>(), whole=$state.raw<Record<number,Card[]>>({}), at=$state(0), rail=$state<HTMLElement>();
  const film=$derived(info?.collection?.id), imdb=$derived(info?.imdb);
  $effect(()=>{
    series=undefined;at=0;
    return film?follow(collectionAt(film),c=>series=c):undefined;
  });
  $effect(()=>{
    saga=undefined;at=0;
    return imdb&&couch?follow(sagaAt(imdb),s=>saga=s):undefined;
  });
  const same=(c:{kind:string;tmdb?:string})=>c.tmdb===item.tmdb&&c.kind===item.kind;
  const groups=$derived.by(()=>{
    const out:Group[]=[];
    if(series&&series.titles.length>1)out.push({name:series.name??info?.collection?.name??'The series',titles:series.titles});
    for(const w of saga?.worlds??[]){
      const titles=(w.list&&whole[w.list])||w.titles;
      // A small world is often just the film series again.
      if(titles.some(t=>!out[0]?.titles.some(s=>s.id===t.id)))out.push({name:w.name,titles,list:w.list??undefined,count:w.count});
    }
    const known=new Set(out[0]?.titles.map(t=>t.id)), kin=(saga?.kin??[]).filter(t=>!known.has(t.id)&&!same(t));
    if(kin.length)out.push({name:'Family tree',titles:kin});
    return out.map(g=>({...g,titles:g.titles.filter(hidden.visible)})).filter(g=>g.titles.length);
  });
  const group=$derived(groups[at]??groups[0]);
  // A big world comes in full once someone looks at it.
  const big=$derived(group?.list&&(group.count??0)>(saga?.worlds?.find(w=>w.list===group.list)?.titles.length??0)?group.list:0);
  $effect(()=>{
    const list=big;
    if(list)return follow(universeAt(list),titles=>{if(titles.length)whole={...whole,[list]:titles}});
  });
  $effect(()=>{
    const titles=group?.titles;
    if(couch&&titles)untrack(()=>ages.want(titles));
  });
  // It opens where this title is, and stays there when more titles come in around it.
  $effect(()=>{
    void group?.titles;
    const here=rail?.querySelector<HTMLElement>('[aria-current]');
    if(rail)rail.scrollTo({left:here?Math.max(0,here.offsetLeft-rail.offsetLeft-here.offsetWidth*1.12-parseFloat(getComputedStyle(rail).paddingLeft)):0,behavior:'instant'});
  });
  function turn(e:KeyboardEvent){
    const by=e.key==='ArrowRight'?1:e.key==='ArrowLeft'?-1:0;
    if(!by)return;
    e.preventDefault();
    at=(at+by+groups.length)%groups.length;
    (e.currentTarget as HTMLElement).querySelectorAll<HTMLElement>('[role=tab]')[at]?.focus();
  }
</script>
{#if groups.length||film&&!series}
  <section class="fnrow" aria-label="The whole saga" aria-busy={!groups.length}>
    {#if groups.length>1}
      <!-- svelte-ignore a11y_interactive_supports_focus -->
      <div class="names" role="tablist" aria-label="The whole saga" onkeydown={turn}>
        {#each groups as g,n (g.name)}<button role="tab" aria-selected={g===group} tabindex={g===group?0:-1} onclick={e=>{at=n;e.currentTarget.scrollIntoView({block:'nearest',inline:'center',behavior:'smooth'})}}><h2>{g.name}</h2></button>{/each}
      </div>
    {:else}<div class="fnheading"><h2>{group?.name??info?.collection?.name}</h2></div>{/if}
    <div use:ahead bind:this={rail} class="fnrail run" role={groups.length>1?'tabpanel':undefined} aria-label={groups.length>1?group?.name:undefined}>
      {#each group?.titles??[] as t (t.id)}
        <button class="fntile" aria-current={same(t)?'true':undefined} onclick={e=>tapped(e,t,()=>{if(!same(t))open(t)})} onkeydown={e=>keyed(e,t)}>
          <span class="fnart">{t.title}{#if t.poster}<img src={t.poster} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/if}
            {#if couch&&ages.of(t)}<b class="fnage">{ages.of(t)}+</b>{/if}<QuickStar item={t}/></span>
          <strong>{t.title}</strong><span>{same(t)?'You’re here':t.tag??[t.kind==='tv'&&item.kind!=='tv'?'Series':'',t.year??'Coming'].filter(Boolean).join(' · ')}</span>
        </button>
      {:else}{#each [1,2,3] as n (n)}<div class="fntile" aria-hidden="true"><span class="fnart blank"></span><strong> </strong><span> </span></div>{/each}{/each}
    </div>
  </section>
{/if}
<style>
  .names{display:flex;gap:clamp(18px,1.9vw,36px);overflow-x:auto;scrollbar-width:none;padding:0 var(--pad)}
  .names::-webkit-scrollbar{display:none}
  .names button[role=tab]{flex:none;padding:0;color:inherit}
  .names h2{white-space:nowrap;opacity:.42;transition:opacity .2s ease}
  .names button:hover h2{opacity:.8}
  .names [aria-selected=true] h2{opacity:1}
  .run [aria-current] .fnart{outline:3px solid var(--hot);outline-offset:3px}
  .blank{background:#ffffff12}
</style>
