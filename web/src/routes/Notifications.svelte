<script lang="ts">
  import { BellRing, BellOff } from 'lucide-svelte';
  import { push, everything, turnOn, turnOff, sendTest } from './push';
  let note=$state(''), busy=$state(false);
  const why:Record<string,string>={
    checking:'Checking this device…',
    on:'This device hears about it the moment something is ready, even with Request closed.',
    off:'Get told the moment a movie or season is ready, even with Request closed.',
    blocked:'Notifications are blocked for Request. Allow them in your phone’s or browser’s settings, then come back.',
    insecure:'Notifications need the https address. Open Request there instead of by its IP address.',
    install:'On an iPhone or iPad, add Request to your Home Screen first: tap Share, then Add to Home Screen, and open it from there.',
    unsupported:'This browser can’t receive notifications.'
  };
  async function run(job:()=>Promise<string|undefined|void>){
    if(busy)return;
    busy=true;note='';
    note=await job()||'';
    busy=false;
  }
</script>
<section class="bell" class:on={$push==='on'} aria-label="Notifications">
  <div class="disc">{#if $push==='on'}<BellRing/>{:else}<BellOff/>{/if}</div>
  <div class="text">
    <h2>Notifications</h2>
    <p>{why[$push]}</p>
    {#if $push==='on'}
      <label><input type="checkbox" checked={$everything} disabled={busy}
        onchange={e=>{const all=e.currentTarget.checked;void run(()=>turnOn(all))}}/> Everything in the house, not just what I ask for</label>
      <small>Audiobook alerts go to every device.</small>
      <div class="row">
        <button onclick={()=>run(sendTest)} disabled={busy}>Send a test</button>
        <button class="quiet" onclick={()=>run(()=>turnOff())} disabled={busy}>Turn off</button>
      </div>
    {:else if $push==='off'}
      <div class="row"><button onclick={()=>run(()=>turnOn())} disabled={busy}>Turn on notifications</button></div>
    {/if}
    {#if note}<p role="status">{note}</p>{/if}
  </div>
</section>
<style>
  .bell{display:flex;gap:18px;align-items:flex-start;padding:22px;margin:0 0 34px;border-radius:20px;background:color-mix(in srgb,currentColor 7%,transparent);border:1px solid color-mix(in srgb,currentColor 14%,transparent)}
  .on{background:linear-gradient(135deg,color-mix(in srgb,var(--hot,#a73b21) 26%,transparent),color-mix(in srgb,currentColor 5%,transparent) 62%)}
  .disc{flex:none;display:grid;place-items:center;width:48px;height:48px;border-radius:50%;background:color-mix(in srgb,currentColor 12%,transparent)}
  .on .disc{background:var(--hot,#a73b21);color:var(--bg,#fffaf2)}
  .disc :global(svg){width:22px;height:22px}
  .on .disc :global(svg){animation:ring 1.1s ease-out 1;transform-origin:50% 10%}
  @keyframes ring{0%,100%{rotate:0deg}15%{rotate:16deg}35%{rotate:-13deg}55%{rotate:9deg}75%{rotate:-5deg}}
  @media(prefers-reduced-motion:reduce){.on .disc :global(svg){animation:none}}
  .text{min-width:0;flex:1}
  h2{margin:2px 0 4px!important;font-size:24px!important}
  p{margin:0 0 12px;line-height:1.5;font-size:16px!important}
  label{display:flex;gap:10px;align-items:center;min-height:44px;font-weight:600;line-height:1.35}
  input{width:20px;height:20px;flex:none;accent-color:var(--hot,#a73b21)}
  .bell small{display:block;margin:0 0 14px;opacity:.75;font-size:13px;color:inherit;text-transform:none;letter-spacing:0;font-weight:400}
  .row{display:flex;gap:10px;flex-wrap:wrap}
  .row button{font:inherit;font-weight:700;border:0;border-radius:28px;padding:12px 20px;min-height:46px;cursor:pointer;background:var(--hot,#a73b21);color:var(--bg,#fffaf2)}
  .row button:hover{filter:brightness(1.1);color:var(--bg,#fffaf2)}
  .row .quiet,.row .quiet:hover{background:none;border:1px solid color-mix(in srgb,currentColor 35%,transparent);color:inherit}
  .row button:disabled{opacity:.6}
</style>
