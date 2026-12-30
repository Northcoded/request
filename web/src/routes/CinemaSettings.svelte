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
  import Sources from './Sources.svelte';
  import Folded from './Folded.svelte';
  import { apple, turnOff } from './push';
  import { install } from './install.svelte';
  type Check = {name:string;state:'ok'|'off'|'bad';message:string};
  let {more,art,requests=false}:{more:()=>void;art:string[];requests?:boolean}=$props();
  let checks=$state.raw<Check[]>([]), busy=$state(false), problem=$state('');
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
  const those=(s:Check['state'])=>checks.filter(c=>c.state===s).map(c=>({name:c.name,about:c.message}));
  let person=$state<Person|null>(null), secure=$state(true), ios=$state(false);
  onMount(()=>{secure=window.isSecureContext;ios=apple();void check();void whoami().then(p=>person=p).catch(()=>{})});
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
  <!-- Trouble comes first and gets the room. What works folds away. -->
  {#if bad||!checks.length&&!problem}<ul class="tiles">
    {#each those('bad') as c (c.name)}<li class="tile"><em class="state bad">Needs attention</em><strong>{c.name}</strong><span>{c.about}</span></li>
    {:else}<li class="tile"><em class="state">Checking</em><strong>Checking your setup…</strong><span>This takes a few seconds.</span></li>{/each}
  </ul>{/if}
  <Folded word={good+' working'} tone="ok" rows={those('ok')}/>
  <Folded word={off+' off'} rows={those('off')}/>
  {#if requests}<Usual/>{/if}
  <Prowlarr/>
  {#if requests}<PlaybackHealth/>{/if}
  <Sources/>
  <HiddenTitles/>
  <h2>This device</h2>
  <Notifications/>
  <div class="tile device">
    <strong>{install.done?'Request is installed':'On your home screen'}</strong>
    <span>{install.done?'It runs as an app of its own.':!secure?'Open Request at its https address to install it as an app.':ios?'On an iPhone or iPad, tap Share, then Add to Home Screen.':'Request can be an app of its own. Look for Install app or Add to Home Screen in your browser’s menu.'}</span>
    {#if install.offer&&!install.done}<button class="fnaction" onclick={()=>install.ask()}>Install Request</button>{/if}
  </div>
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
  .device{margin-top:10px}
  .device button{justify-self:start;margin-top:10px}
  /* One problem gets the whole width. */
  .page>.tiles{grid-template-columns:repeat(auto-fit,minmax(min(100%,300px),1fr))}
  .page :global(select),.page :global(input:not([type=checkbox])){background:none;color:inherit;border:2px solid #ffffff4d;font:inherit}
  .page :global(option){color:#15100c;background:#f6f3ec}
</style>
