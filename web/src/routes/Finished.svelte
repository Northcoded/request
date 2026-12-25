<script lang="ts">
  // Titles someone has finished in Jellyfin. One tap clears each one out, another keeps it.
  import { Check, Trash2 } from 'lucide-svelte';
  import { appFetch } from './session';
  import { deviceHeader } from './push';
  type Title = {kind:string;id:number;title:string;year?:number;season?:number;art?:string|null;link:string|null;next?:{season:number;finished:boolean}};
  let {titles,cleared}:{titles:Title[];cleared:(t:Title,removed:boolean,kept:boolean)=>void}=$props();
  let busy=$state(''), message=$state('');
  const key=(t:Title)=>t.kind+t.id;
  /** `onward`: clear it out and get the season after it. */
  async function answer(t:Title,remove:boolean,onward=false):Promise<boolean>{
    busy=key(t);message='';
    try{
      const r=await appFetch('/api/v1/watching/'+t.kind+'/'+t.id+(onward?'/next':remove?'/done':'/keep'),{method:'POST',headers:{...deviceHeader()},signal:AbortSignal.timeout(60000)});
      const answered=await r.json().catch(()=>null), said=answered?.message;
      if(r.ok)cleared(t,remove,!!answered?.kept);
      message=r.ok?t.title+': '+(said||(remove?'Removed.':'Kept.'))
        :said||(r.status===423?'Another title is being checked. Try again shortly.':'Nothing was removed. Try again shortly.');
      return r.ok;
    }catch{message='The connection was interrupted. Check again.';return false}
    finally{busy=''}
  }
  async function all(){for(const t of [...titles])if(!await answer(t,true))break}
</script>
{#if titles.length||message}
  <section class="finished" aria-labelledby="finished-title">
    {#if titles.length}
      <header><h2 id="finished-title">Finished with {titles.length===1?'this':'these'}?</h2>
        {#if titles.length>1}<button class="fnoutline" disabled={!!busy} onclick={all}><Trash2 size={16}/> Clear all {titles.length}</button>{/if}</header>
      <ul>
        {#each titles as t (key(t))}
          <li class:going={busy===key(t)}>
            <span class="pic">{#if t.art}<img src={t.art} alt="" loading="lazy" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/if}</span>
            <span class="words"><strong>{t.title}</strong><small>{t.season!=null?'Season '+t.season:t.year} · Watched</small>
              <span class="pair">
                {#if t.next}<button class="fnaction next" disabled={!!busy} aria-label={(t.next.finished?'Get season ':'Wait for season ')+t.next.season+' of '+t.title} onclick={()=>answer(t,true,true)}>{busy===key(t)?'Working…':(t.next.finished?'Get season ':'Wait for season ')+t.next.season}</button>{/if}
                <button class={t.next?'fnoutline':'fnaction'} disabled={!!busy} aria-label={'Clear out '+t.title} onclick={()=>answer(t,true)}>{busy===key(t)&&!t.next?'Working…':'Clear it out'}</button>
                <button class="fnoutline" disabled={!!busy} aria-label={'Keep '+t.title} onclick={()=>answer(t,false)}>Keep</button>
              </span></span>
          </li>
        {/each}
      </ul>
    {/if}
    <p role="status">{#if message}<Check size={16}/> {message}{/if}</p>
  </section>
{/if}
<style>
  .finished{padding:22px var(--pad) 6px}
  header{padding:0;border:0;min-height:0;display:flex;align-items:center;justify-content:space-between;gap:16px;flex-wrap:wrap}
  ul{list-style:none;margin:12px 0 0;padding:0;display:grid;gap:14px;grid-template-columns:repeat(auto-fill,minmax(min(100%,330px),1fr))}
  li{display:flex;gap:16px;align-items:center;padding:12px;background:#ffffff0d;transition:opacity .2s}
  li.going{opacity:.55}
  .pic{flex:none;width:74px;aspect-ratio:2/3;overflow:hidden;background:linear-gradient(145deg,#764034,#322044)}
  .pic img{width:100%;height:100%;object-fit:cover}
  .words{min-width:0;display:grid;gap:2px}
  .words strong{font-size:17px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .words small{all:unset;font-size:13px;opacity:.7}
  .pair{display:flex;flex-wrap:wrap;gap:8px;margin-top:9px}
  .finished .pair .next{flex:1 0 100%}
  .finished .pair .next~.fnoutline{flex:1 1 auto}
  .finished .pair button{padding:9px 16px;font-size:14px;min-height:40px}
  .finished p{display:flex;align-items:center;gap:8px;font-size:15px;margin:8px 0;min-height:1.5em}
</style>
