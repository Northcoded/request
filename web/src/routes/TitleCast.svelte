<script lang="ts">
  import { tick } from 'svelte';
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
  // The first three carry the film, so they get the big portraits.
  const leads=$derived(info&&info.cast.length>3?info.cast.slice(0,3):[]);
  const rest=$derived(info?.cast.slice(leads.length)??[]);
  const large=(p:string)=>p.replace('/w185/','/h632/');
  const year=(d:string|null)=>d?.slice(0,4);
  const initials=(n:string)=>n.split(/\s+/).map(w=>w[0]).filter(Boolean).slice(0,2).join('');
</script>
{#if loading||info?.cast.length}
  <section class="fnrow" aria-label="Cast" aria-busy={loading}>
    <div class="fnheading"><h2>The cast</h2></div>
    {#if leads.length}
      <div class="leads">
        {#each leads as s (s.id)}
          <button aria-expanded={chosen===s.id} onclick={()=>meet(s)}>
            <span class="initials" aria-hidden="true">{initials(s.name)}</span>
            {#if s.photo}<img src={large(s.photo)} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/if}
            <span class="credit"><strong>{s.name}</strong>{#if s.role}<em>{s.role}</em>{/if}</span>
          </button>
        {/each}
      </div>
    {/if}
    <div class="fnrail people">
      {#each rest as s (s.id)}
        <button class="fntile" aria-expanded={chosen===s.id} onclick={()=>meet(s)}>
          <span class="fnart"><span aria-hidden="true">{initials(s.name)}</span>
            {#if s.photo}<img src={s.photo} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/if}
          </span>
          <strong>{s.name}</strong><span>{s.role??' '}</span>
        </button>
      {:else}{#each Array(8) as _}<div class="fntile" aria-hidden="true"><span class="fnart blank"></span><strong> </strong><span> </span></div>{/each}{/each}
    </div>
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
  .leads{display:grid;grid-auto-flow:column;grid-auto-columns:min(74vw,320px);gap:14px;padding:15px var(--pad) 10px;overflow-x:auto;scroll-snap-type:x proximity;scroll-padding:var(--pad);scrollbar-width:none}
  .leads button{position:relative;display:block;padding:0;overflow:hidden;border-radius:14px;aspect-ratio:4/5;background:linear-gradient(145deg,#764034,#322044);scroll-snap-align:start;color:#fff7e8}
  .leads img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;object-position:50% 20%;transition:scale .7s cubic-bezier(.2,.7,.2,1)}
  .leads button:hover{color:#fff7e8}
  .leads button:hover img{scale:1.04}
  .leads button:after{content:"";position:absolute;inset:0;background:linear-gradient(0deg,#060609f0 2%,#0606098c 28%,transparent 56%)}
  .leads [aria-expanded=true]{outline:3px solid var(--hot);outline-offset:3px}
  .initials{position:absolute;inset:0;display:grid;place-items:center;font:italic 800 90px var(--face);opacity:.35}
  .credit{position:absolute;z-index:1;left:clamp(16px,1.8vw,30px);right:14px;bottom:clamp(14px,1.7vw,28px);text-align:left}
  .credit strong{display:block;font-size:15px;font-weight:600}
  .credit em{display:block;font:italic 800 clamp(26px,2.7vw,48px)/1.06 var(--face);letter-spacing:-.02em;margin-top:3px;overflow-wrap:anywhere}
  @media(min-width:760px){.leads{grid-auto-columns:minmax(0,1fr)}.leads button{aspect-ratio:3/4;max-height:680px;width:100%}}
  @media(prefers-reduced-motion:reduce){.leads img{transition:none}}
  .people{grid-auto-columns:clamp(104px,8.4vw,168px)}
  .people .fnart{aspect-ratio:4/5}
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
