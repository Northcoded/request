<script lang="ts">
  // Who it suits: a second stamp, which opens into the reasons.
  import { ArrowUpRight } from 'lucide-svelte';
  import type { Age } from './titles';
  let {age,title}:{age:Age;title:string}=$props();
  let open=$state(false), room=$state(0), knob=$state<HTMLButtonElement>(), sheet=$state<HTMLElement>();
  const id=$props.id(), sure=$derived(age.from==='csm');
  const names:Record<string,string>={violence:'Violence and scares',nudity:'Kissing and nudity',language:'Language',drinking:'Drinking and drugs'};
  const much=['None','A little','Some','A fair bit','A lot','A whole lot'];
  $effect(()=>{
    void title;
    open=false;
  });
  $effect(()=>{
    if(!open)return;
    const away=(e:Event)=>{const at=e.target as Node;if(!sheet?.contains(at)&&!knob?.contains(at))open=false};
    const keys=(e:KeyboardEvent)=>{if(e.key==='Escape'){open=false;knob?.focus()}};
    document.addEventListener('pointerdown',away);
    document.addEventListener('keydown',keys);
    return ()=>{document.removeEventListener('pointerdown',away);document.removeEventListener('keydown',keys)};
  });
</script>
<button bind:this={knob} type="button" class="suits" class:open aria-expanded={open} aria-controls={id} aria-label="{sure?'Ages':'About'} {age.age} and up. See why." onclick={()=>{room=(knob?.getBoundingClientRect().top??0)-96;open=!open}}><small>{sure?'Ages':'About'}</small>{age.age}+</button>
{#if open}
  <section {id} class="why" style="--room:{Math.max(300,room)}px" bind:this={sheet} aria-label="Who it suits">
    <p class="who"><b>{age.age}+</b><span>{#if sure}<strong>Common Sense Media</strong> {age.pick?'recommends it for families, ages '+age.age+' and up.':'says it suits ages '+age.age+' and up.'}
      {:else}<strong>An estimate.</strong> Common Sense Media hasn’t rated it, so MDBList {age.from==='imdb'?'worked this out from IMDb’s parents guide.':age.from==='ai'?'had AI work this out.':'worked this out.'}{/if}</span></p>
    {#if age.parts.length}<ul>
      {#each age.parts as p (p.key)}
        <li><h3>{names[p.key]??p.key}</h3><span class="much" role="img" aria-label={much[p.score]}>{#each [1,2,3,4,5] as n (n)}<i class:full={n<=p.score}></i>{/each}</span><em>{much[p.score]}</em>
          {#if p.about}<p>{p.about}</p>{/if}</li>
      {/each}
    </ul>{/if}
    {#if age.others}<p class="others">Other parents on MDBList say {age.others.age}+.</p>{/if}
    <a href="https://www.commonsensemedia.org/search/{encodeURIComponent(title)}" target="_blank" rel="noreferrer">{sure?'Read the full review':'Look for it at Common Sense Media'}<ArrowUpRight size={17} strokeWidth={2.6}/></a>
  </section>
{/if}
<style>
  /* The same stamp as the certificate, only not filled in: this one can be pressed. */
  button.suits{flex:none;display:grid;justify-items:center;gap:0;min-width:0;min-height:0;padding:4px 8px 5px;border:0;background:#00000040;box-shadow:inset 0 0 0 2px var(--ink);color:var(--ink);font-family:inherit;font-weight:900;font-stretch:78%;font-size:23px;line-height:.92;letter-spacing:-.01em;white-space:nowrap;font-variant-numeric:lining-nums;cursor:pointer;animation:press .22s cubic-bezier(.2,.8,.2,1)}
  .suits small{all:unset;font-size:9.5px;font-weight:800;font-stretch:112%;letter-spacing:.06em;line-height:1.2;text-transform:uppercase}
  .suits:hover,.suits.open{background:var(--hot);box-shadow:inset 0 0 0 2px var(--hot);color:var(--bg)}
  .suits:focus-visible{outline:2px solid var(--hot);outline-offset:3px}
  @keyframes press{from{opacity:0;scale:1.7;rotate:-5deg}}
  .why{position:absolute;z-index:8;left:0;bottom:calc(100% + 10px);width:min(420px,calc(100vw - 2*var(--pad)));max-height:min(520px,var(--room));overflow-y:auto;overscroll-behavior:contain;box-sizing:border-box;padding:16px 18px 6px;border-top:3px solid var(--hot);background:#0c0a08;box-shadow:0 -8px 44px #0009;animation:lift .16s ease-out}
  @keyframes lift{from{opacity:0;transform:translateY(8px)}}
  .why p{margin:0!important;font-size:14.5px!important;line-height:1.4!important;opacity:1!important}
  .who{display:grid;grid-template-columns:auto 1fr;gap:14px;align-items:center}
  .who b{all:unset;font:900 54px/.8 var(--face);font-stretch:72%;letter-spacing:-.03em;font-variant-numeric:lining-nums;color:var(--hot)}
  ul{list-style:none;margin:14px 0 0;padding:0}
  li{display:grid;grid-template-columns:1fr auto 5.6em;align-items:center;gap:3px 10px;padding:9px 0;border-top:1px solid #f6f3ec2e}
  h3{all:unset;font-weight:800;font-size:15px}
  em{font-style:normal;font-size:13.5px;text-align:right}
  li p{grid-column:1/-1;opacity:.82!important;font-size:13.5px!important}
  .much{display:flex;gap:3px}
  .much i{width:11px;height:11px;background:#f6f3ec33}
  .much .full{background:var(--hot)}
  .why .others{padding:9px 0;border-top:1px solid #f6f3ec2e}
  a[href]{display:flex;align-items:center;gap:5px;min-height:46px;padding:0;margin:0;border:0;border-top:1px solid #f6f3ec2e;color:var(--ink);font-weight:800;font-size:15px;text-decoration:none}
  a:hover{color:var(--hot)}
  @media(prefers-reduced-motion:reduce){.suits,.why{animation:none}}
</style>
