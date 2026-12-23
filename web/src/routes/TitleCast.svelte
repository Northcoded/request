<script lang="ts">
  import { tick } from 'svelte';
  import { ahead } from './motion';
  import { X } from 'lucide-svelte';
  import { loadPerson, type Card, type Info, type Person, type Star } from './titles';
  let {info,loading,open}:{info?:Info;loading:boolean;open:(c:Card)=>void}=$props();
  let chosen=$state<number>(), person=$state<Person>(), trouble=$state(false), panel=$state<HTMLElement>();
  async function meet(s:Star){
    if(chosen===s.id){close();return}
    chosen=s.id;person=undefined;trouble=false;
    try{const p=await loadPerson(s.id);if(chosen===s.id)person=p}
    catch{if(chosen===s.id)trouble=true}
    await tick();
    if(chosen===s.id)panel?.scrollIntoView({block:'nearest'});
  }
  function close(){chosen=undefined;person=undefined;trouble=false}
  $effect(()=>{void info;close()});
  // Who made it, apart from the maker named in the banner.
  const makers=$derived.by(()=>{
    const jobs=new Map<string,string[]>();
    for(const c of info?.crew??[])for(const job of c.jobs.split(', '))if(job!=='Director'&&job!=='Creator')jobs.set(job,[...(jobs.get(job)??[]),c.name]);
    return [...jobs];
  });
  // TMDB's small portrait is 185 wide and the next one is about 421.
  const big=(p:string)=>p.includes('/w185/')?p+' 185w, '+p.replace('/w185/','/h632/')+' 421w':undefined;
  const year=(d:string|null)=>d?.slice(0,4);
  const initials=(n:string)=>n.split(/\s+/).map(w=>w[0]).filter(Boolean).slice(0,2).join('');
</script>
{#if loading||info?.cast.length}
  <section class="fnrow" aria-label="Cast" aria-busy={loading}>
    <div class="fnheading"><h2>Cast and crew</h2></div>
    <div use:ahead class="fnrail people">
      {#each info?.cast??[] as s (s.id)}
        <button class="fntile" aria-expanded={chosen===s.id} onclick={()=>meet(s)}>
          <span class="fnart"><span aria-hidden="true">{initials(s.name)}</span>
            {#if s.photo}<img src={s.photo} srcset={big(s.photo)} sizes="(max-width:680px) 132px, 12vw" alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/if}
          </span>
          <strong>{s.name}</strong><span>{s.role??' '}</span>
        </button>
      {:else}{#each Array(8) as _}<div class="fntile" aria-hidden="true"><span class="fnart blank"></span><strong> </strong><span> </span></div>{/each}{/each}
    </div>
    {#if makers.length}<p class="makers">{#each makers as [job,names] (job)}<span>{job} <strong>{names.join(', ')}</strong></span>{/each}</p>{/if}
    {#if chosen!=null}
      <div class="person" bind:this={panel} aria-live="polite">
        <button class="shut" aria-label="Close" onclick={close}><X size={20}/></button>
        {#if trouble}<p>That page couldn’t load. Choose the name again to retry.</p>
        {:else if !person}<p>Loading…</p>
        {:else}
          <h3>{person.name}</h3>
          {#if person.born||person.place}<p class="born">{[person.born?(person.died?year(person.born)+' to '+year(person.died):'Born '+year(person.born)):'',person.place].filter(Boolean).join(' · ')}</p>{/if}
          {#if person.about}<p class="about">{person.about}</p>{/if}
          {#if person.titles.length}
            <h4>Known for</h4>
            <div class="fnrail works">
              {#each person.titles as t (t.id)}
                <button class="fntile" onclick={()=>open(t)}>
                  <span class="fnart">{t.title}{#if t.poster}<img src={t.poster} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/if}</span>
                  <strong>{t.title}</strong><span>{[t.kind==='tv'?'Series':'Movie',t.year].filter(Boolean).join(' · ')}</span>
                </button>
              {/each}
            </div>
          {/if}
        {/if}
      </div>
    {/if}
  </section>
{/if}
<style>
  .people{grid-auto-columns:clamp(132px,12vw,220px)}
  .makers{display:flex;flex-wrap:wrap;gap:6px 26px;margin:4px var(--pad) 0!important;font-size:14.5px;max-width:none!important}
  .makers span{opacity:.86}
  .people .fnart{aspect-ratio:4/5}
  .people .fnart img{object-position:50% 22%}
  .people .fntile[aria-expanded=true] .fnart{outline:3px solid var(--hot);outline-offset:3px}
  .blank{background:#ffffff12}
  .person{position:relative;margin:8px var(--pad) 0;padding:22px 0 0;border-top:1px solid #9995}
  .person .shut{position:absolute;right:0;top:12px;min-width:44px;min-height:44px}
  h3{font:italic 800 clamp(26px,2.4vw,42px)/1.1 var(--face);margin:0 50px 6px 0;color:inherit}
  h4{font-size:15px;margin:18px 0 0;color:inherit}
  .person p{font-size:16px;max-width:68ch;margin:6px 0}
  .born{opacity:.75}
  .about{display:-webkit-box;-webkit-line-clamp:4;line-clamp:4;-webkit-box-orient:vertical;overflow:hidden}
  .works{padding-left:0;padding-right:0;grid-auto-columns:clamp(110px,9vw,180px)}
</style>
