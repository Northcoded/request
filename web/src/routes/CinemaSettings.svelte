<script lang="ts">
  import { onMount } from 'svelte';
  import { RefreshCw } from 'lucide-svelte';
  import { appFetch, whoami, type Person } from './session';
  import Prowlarr from './Prowlarr.svelte';
  import Notifications from './Notifications.svelte';
  import { turnOff } from './push';
  type Check = {name:string;state:'ok'|'off'|'bad';message:string};
  let {more}:{more:()=>void}=$props();
  let checks=$state.raw<Check[]>([]), busy=$state(false), problem=$state('');
  const words={ok:'Working',off:'Off',bad:'Needs attention'};
  async function check(){
    if(busy)return;
    busy=true;problem='';
    try{
      const r=await appFetch('/api/v1/checks',{signal:AbortSignal.timeout(40000)});
      if(!r.ok)throw new Error();
      checks=await r.json();
    }catch{problem='The checks didn’t finish. Try again.'}
    finally{busy=false}
  }
  let person=$state<Person|null>(null);
  onMount(()=>{void check();void whoami().then(p=>person=p).catch(()=>{})});
</script>
<section class="page" aria-busy={busy}>
  <h1>Settings</h1>
  <Notifications/>
  <div class="top">
    <h2>Connections</h2>
    <button class="fnoutline" onclick={check} disabled={busy}><RefreshCw size={16}/> {busy?'Checking…':'Check again'}</button>
  </div>
  {#if problem}<p role="alert">{problem}</p>{/if}
  <ul>
    {#each checks as c (c.name)}
      <li class={c.state}>
        <em>{words[c.state]}</em>
        <div><strong>{c.name}</strong><span>{c.message}</span></div>
      </li>
    {:else}{#if !problem}<li class="off"><em>Checking</em><div><strong>Checking your setup…</strong><span>This takes a few seconds.</span></div></li>{/if}{/each}
  </ul>
  <Prowlarr/>
  {#if person}
    <h2>Account</h2>
    <form class="top" method="POST" action="/auth/logout" onsubmit={()=>void turnOff(true)}>
      <span>Signed in with Pocket ID as {person.email||person.name}.</span>
      <button class="fnoutline">Sign out</button>
    </form>
  {/if}
  <h2>Audiobooks and this device</h2>
  <p>Audiobook sources, offline backups and app installation are on the audiobook side of Request.</p>
  <button class="fnoutline" onclick={more}>Open audiobook settings</button>
</section>
<style>
  .page{--panel-button:transparent;--panel-ink:var(--ink);padding:34px var(--pad) 20px;max-width:calc(860px + 2*var(--pad));box-sizing:border-box}
  h1{font-size:clamp(44px,6vw,92px)!important;margin:0 0 26px!important}
  .page>h2,.top h2{margin:0}
  .page>h2{margin-top:44px;padding-top:16px;border-top:3px solid var(--hot)}
  .top{display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap}
  div.top{border-top:3px solid var(--hot);padding-top:14px}
  ul{list-style:none;margin:16px 0 44px;padding:0}
  li{display:grid;grid-template-columns:152px minmax(0,1fr);gap:6px 18px;align-items:start;padding:14px 0;border-top:1px solid #ffffff24}
  li strong{display:block;font-size:17px;font-weight:800;line-height:1.3}
  li span{display:block;opacity:.85;overflow-wrap:anywhere}
  /* The state is a stamp, like a film's rating. */
  em{font-style:normal;justify-self:start;background:var(--stamp,#ffffff2e);color:var(--bg);font-weight:900;font-stretch:80%;font-size:17px;line-height:1;text-transform:uppercase;padding:6px 8px 7px;white-space:nowrap}
  .ok{--stamp:#4fd685}.bad{--stamp:#ff6a55}.off em{color:var(--ink)}
  .page :global(select),.page :global(input:not([type=checkbox])){background:none;color:inherit;border:2px solid #ffffff4d}
  .page :global(option){color:#15100c;background:#f6f3ec}
  @media(max-width:619px){li{grid-template-columns:1fr}}
</style>
