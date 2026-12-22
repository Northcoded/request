<script lang="ts">
  import { onMount } from 'svelte';
  import { CircleCheck, CircleAlert, CircleMinus, RefreshCw } from 'lucide-svelte';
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
        {#if c.state==='ok'}<CircleCheck/>{:else if c.state==='off'}<CircleMinus/>{:else}<CircleAlert/>{/if}
        <div><strong>{c.name}</strong><em>{words[c.state]}</em><span>{c.message}</span></div>
      </li>
    {:else}{#if !problem}<li class="off"><RefreshCw/><div><strong>Checking your setup…</strong><span>This takes a few seconds.</span></div></li>{/if}{/each}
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
  .page{--panel-button:#8c878533;--panel-ink:var(--ink);padding:34px var(--pad) 20px;max-width:calc(820px + 2*var(--pad));box-sizing:border-box}
  h1{font-size:clamp(40px,5vw,64px)!important;margin:0 0 26px!important}
  .top{display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap}
  ul{list-style:none;margin:14px 0 34px;padding:0}
  li{display:flex;gap:14px;padding:15px 0;border-top:1px solid #9994}
  li :global(svg){flex:none;width:22px;height:22px;margin-top:2px}
  li strong{font-size:16px;margin-right:10px}
  li em{font-style:normal;font-size:13px;font-weight:600;opacity:.75}
  li span{display:block;opacity:.85;overflow-wrap:anywhere}
  .ok :global(svg){color:#7fd19b}
  .bad :global(svg),.bad em{color:var(--hot);opacity:1}
  .off :global(svg){opacity:.55}
  .page :global(select){background:#8c878533;color:inherit;border:1px solid #9998;border-radius:8px}
  .page :global(option){color:#201a18;background:#fff7e8}
</style>
