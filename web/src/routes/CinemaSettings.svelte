<script lang="ts">
  import PlaybackHealth from "./PlaybackHealth.svelte";
  import HiddenTitles from './HiddenTitles.svelte';
  import { onMount } from 'svelte';
  import { RefreshCw } from 'lucide-svelte';
  import { appFetch, whoami, type Person } from './session';
  import Banner from './Banner.svelte';
  import Stamp from './Stamp.svelte';
  import Prowlarr from './Prowlarr.svelte';
  import Notifications from './Notifications.svelte';
  import Usual from './Usual.svelte';
  import { turnOff } from './push';
  type Check = {name:string;state:'ok'|'off'|'bad';message:string};
  let {more,art,requests=false}:{more:()=>void;art:string[];requests?:boolean}=$props();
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
  const count=(s:Check['state'])=>checks.filter(c=>c.state===s).length;
  const good=$derived(count('ok')), bad=$derived(count('bad')), off=$derived(count('off'));
  const first=$derived(checks.find(c=>c.state==='bad'));
  // Trouble comes first.
  const sorted=$derived([...checks].sort((a,b)=>['bad','ok','off'].indexOf(a.state)-['bad','ok','off'].indexOf(b.state)));
  let person=$state<Person|null>(null);
  onMount(()=>{void check();void whoami().then(p=>person=p).catch(()=>{})});
</script>
<Banner name="Settings" {art} busy={busy&&!checks.length} facts={['Connections','Prowlarr','Notifications','Audiobooks']}
  marks={checks.length?[{value:String(good),name:'Working'},...(bad?[{value:String(bad),name:'Need attention'}]:[]),...(off?[{value:String(off),name:'Turned off'}]:[])]:[]}>
  {#snippet stamp()}
    {#if checks.length}<Stamp name="Status" label="Right now" word={bad?(bad===1?'1 problem':bad+' problems'):'All good'} mood={bad?'down':'up'}/>
    {:else}<Stamp name="Status" label="Right now" word={problem?'No answer':'Checking'} mood={problem?'down':'open'}/>{/if}
  {/snippet}
  <p class="fnline">{first?first.name+' needs a hand.':checks.length?'Everything’s connected.':'Checking your setup…'}</p>
  <p>{first?first.message:'Every service Request talks to, and whether it’s answering.'}</p>
  {#if problem}<p role="alert">{problem}</p>{/if}
  <div class="fnactions">
    <button class="fnaction" onclick={check} disabled={busy}><RefreshCw size={16}/> {busy?'Checking…':'Check again'}</button>
    <button class="fnoutline" onclick={more}>Open audiobook settings</button>
  </div>
</Banner>
<section class="page" aria-busy={busy}>
  <h2>Connections</h2>
  <ul class="tiles">
    {#each sorted as c (c.name)}
      <li class="tile"><em class="state {c.state}">{words[c.state]}</em><strong>{c.name}</strong><span>{c.message}</span></li>
    {:else}{#if !problem}<li class="tile"><em class="state">Checking</em><strong>Checking your setup…</strong><span>This takes a few seconds.</span></li>{/if}{/each}
  </ul>
  {#if requests}<Usual/>{/if}
  <Prowlarr/>
  {#if requests}<PlaybackHealth/>{/if}
  <HiddenTitles/>
  <Notifications/>
  {#if person}
    <h2>Account</h2>
    <form class="tile" method="POST" action="/auth/logout" onsubmit={()=>void turnOff(true)}>
      <span>Signed in with Pocket ID as {person.email||person.name}.</span>
      <button class="fnoutline">Sign out</button>
    </form>
  {/if}
</section>
<style>
  .page{--panel-button:transparent;--panel-ink:var(--ink);padding:0 var(--pad) 20px;box-sizing:border-box}
  .page>h2{margin:0 0 16px}
  .page :global(h2){margin-top:46px}
  .page>h2:first-child{margin-top:0}
  form{justify-items:start;gap:12px;max-width:520px}
  .page :global(select),.page :global(input:not([type=checkbox])){background:none;color:inherit;border:2px solid #ffffff4d;font:inherit}
  .page :global(option){color:#15100c;background:#f6f3ec}
</style>
