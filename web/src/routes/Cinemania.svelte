<script lang="ts">
  // Microsoft Cinemania '95, on an old computer in the browser.
  import { onMount, tick } from 'svelte';
  import { Download, Keyboard, Maximize, Monitor, Power, Trash2, Volume2, VolumeX } from 'lucide-svelte';
  import Banner from './Banner.svelte';
  import { boot, keyFor, keyOf, Pointer, speaker, type Machine } from './cinemania';
  let {art,back}:{art:string[];back:()=>void}=$props();
  type Shown={state:'none'|'coming'|'ready'|'failed';have:number;bytes:number;why?:string};
  const ROAD='/api/v1/cinemania';
  let shown=$state.raw<Shown>(), trouble=$state(''), busy=$state(false);
  /** Off, warming up, or running. */
  let power=$state<''|'warm'|'on'>(''), muted=$state(false);
  let screen=$state<HTMLCanvasElement>(), desk=$state<HTMLElement>(), typing=$state<HTMLInputElement>();
  let ci:Machine|undefined, mouse:Pointer|undefined, sound:AudioContext|undefined, turn=0;
  const touch=typeof matchMedia==='function'&&matchMedia('(any-pointer:coarse)').matches, wide=typeof document!=='undefined'&&document.fullscreenEnabled;
  async function ask(method='GET'){
    busy=method!=='GET';
    try{
      const r=await fetch(ROAD,{method});
      if(!r.ok)throw new Error(String(r.status));
      if(method==='DELETE')shown={state:'none',have:0,bytes:0};else shown=await r.json();
      trouble='';
    }catch(e){trouble=String(e)==='Error: 503'?'The Internet Archive is turned off on this server.':'Request isn’t answering.'}finally{busy=false}
  }
  onMount(()=>{
    void ask();
    const look=setInterval(()=>{if(shown?.state==='coming'||trouble)void ask()},1500);
    const hide=()=>{if(power==='on')document.hidden?rest():wake()};
    document.addEventListener('visibilitychange',hide);
    return ()=>{clearInterval(look);document.removeEventListener('visibilitychange',hide);off()};
  });
  const rest=()=>{ci?.pause();void sound?.suspend()}, wake=()=>{ci?.resume();mouse?.lost();if(!muted)void sound?.resume()};
  async function on(){
    const mine=++turn;
    power='warm';trouble='';muted=false;
    // Phones let sound play only when it was asked for by a tap.
    sound=new AudioContext();void sound.resume();
    await tick();desk?.focus();
    try{
      const made=await boot();
      if(mine!==turn){void made.exit();return}
      ci=made;mouse=new Pointer(made);speaker(made,sound);
      const pen=screen!.getContext('2d')!;
      let picture:ImageData;
      const size=(w:number,h:number)=>{if(!screen||!w||!h)return;screen.width=w;screen.height=h;picture=pen.createImageData(w,h);mouse?.lost()};
      size(made.width()||640,made.height()||480);
      made.events().onFrameSize(size);
      made.events().onFrame((rgb,rgba)=>{
        const to=picture.data;
        if(rgba)to.set(rgba);
        else if(rgb)for(let i=0,j=0;i<rgb.length;i+=3,j+=4){to[j]=rgb[i];to[j+1]=rgb[i+1];to[j+2]=rgb[i+2];to[j+3]=255}
        pen.putImageData(picture,0,0);
        // DOS has fewer lines than Windows.
        if(power==='warm'&&picture.height>=480)power='on';
      });
      made.events().onExit(()=>{if(mine===turn)off()});
    }catch(e){
      if(mine!==turn)return;
      off();
      trouble=String(e)==='Error: windows'||String(e)==='Error: disc'||String(e)==='Error: zip'?'This copy isn’t the one that runs here. Remove it and get it again.':'It didn’t start. Try again.';
    }
  }
  function off(){
    turn++;power='';
    if(document.fullscreenElement)void document.exitFullscreen();
    const was=ci;ci=mouse=undefined;
    void was?.exit().catch(()=>{});
    void sound?.close();sound=undefined;
  }
  /** Where something happened on the screen of the old computer. */
  function spot(e:PointerEvent):[number,number]{
    const r=screen!.getBoundingClientRect(), to=(v:number,from:number,size:number,most:number)=>Math.max(0,Math.min(most-1,(v-from)/size*most));
    return [to(e.clientX,r.left,r.width,screen!.width),to(e.clientY,r.top,r.height,screen!.height)];
  }
  function press(e:PointerEvent){
    e.preventDefault();desk?.focus({preventScroll:true});
    screen!.setPointerCapture(e.pointerId);
    if(e.isPrimary)mouse?.down(...spot(e),e.button===2?1:0);
  }
  function key(e:KeyboardEvent,down:boolean){
    // The buttons below the screen keep their own keys, and so does the browser.
    if(e.target!==desk||e.metaKey)return;
    const code=keyOf(e.code);
    if(!code)return;
    e.preventDefault();e.stopPropagation();ci?.sendKeyEvent(code,down);
  }
  const held=new Set<number>();
  function strike(code:number,shift=false){
    if(!code)return;
    if(shift)ci?.sendKeyEvent(340,true);
    ci?.sendKeyEvent(code,true);held.add(code);
    setTimeout(()=>{ci?.sendKeyEvent(code,false);held.delete(code);if(shift)ci?.sendKeyEvent(340,false)},50);
  }
  function typed(e:InputEvent){
    e.preventDefault();
    if(e.inputType.startsWith('delete'))strike(259);
    else if(e.inputType==='insertLineBreak')strike(257);
    else [...(e.data??'')].forEach((c,n)=>setTimeout(()=>strike(...keyFor(c)),n*90));
  }
  const mb=(n:number)=>Math.round(n/1e6).toLocaleString();
  const part=$derived(shown?.bytes?shown.have/shown.bytes:0);
</script>
<Banner name="Cinemania ’95" {art} facts={['19,667 movies','Reviews','Film clips','Dialogue']} back={{label:'Internet Archive',go:back}}>
  {#if shown?.state==='ready'}<div class="fnactions">
    <button class="fnaction" onclick={on}><Monitor size={17}/> Turn it on</button>
    <button class="fnoutline" disabled={busy} onclick={()=>ask('DELETE')}><Trash2 size={16}/> Remove it</button></div>
  {:else if shown?.state==='coming'}
    <div class="coming" role="status"><strong>{shown.bytes?`${mb(shown.have)} of ${mb(shown.bytes)} MB`:'Asking the Internet Archive…'}</strong><i><b style="width:{part*100}%"></b></i></div>
  {:else if shown}<div class="fnactions">
    <button class="fnaction" disabled={busy} onclick={()=>ask('POST')}><Download size={17}/> {shown.state==='failed'?'Try again':'Get it from the Internet Archive · 636 MB'}</button></div>
  {/if}
  {#if trouble||shown?.why}<p class="why" role="status">{trouble||shown?.why}</p>{/if}
</Banner>
{#if power}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div class="desk" role="application" aria-label="Cinemania ’95" tabindex="0" bind:this={desk} onkeydown={e=>key(e,true)} onkeyup={e=>key(e,false)}>
    <div class="set">
      <div class="glass">
        <canvas width="640" height="480" bind:this={screen} onpointerdown={press} onpointermove={e=>{if(e.isPrimary)mouse?.move(...spot(e))}} onpointerup={e=>{if(e.isPrimary)mouse?.up(e.button===2?1:0)}} onpointercancel={()=>mouse?.up(0)}
          onpointerenter={()=>mouse?.lost()} oncontextmenu={e=>e.preventDefault()}></canvas>
        {#if power==='warm'}<p role="status">Starting Windows…</p>{/if}
      </div>
      <div class="chin">
        <button aria-label={muted?'Sound on':'Sound off'} title={muted?'Sound on':'Sound off'} onclick={()=>{muted=!muted;void (muted?sound?.suspend():sound?.resume())}}>{#if muted}<VolumeX size={20}/>{:else}<Volume2 size={20}/>{/if}</button>
        {#if touch}<button aria-label="Keyboard" title="Keyboard" onclick={()=>typing?.focus()}><Keyboard size={20}/></button>{/if}
        {#if wide}<button aria-label="Full screen" title="Full screen" onclick={()=>{void (document.fullscreenElement?document.exitFullscreen():desk?.requestFullscreen());desk?.focus()}}><Maximize size={19}/></button>{/if}
        <span class="lamp" class:lit={power==='on'}></span>
        <button class="power" aria-label="Turn it off" title="Turn it off" onclick={off}><Power size={20}/></button>
      </div>
    </div>
    <!-- Something for a phone's keyboard to type into. -->
    <input class="type" bind:this={typing} value="x" aria-label="Type into Cinemania" tabindex="-1" autocomplete="off" autocapitalize="off" spellcheck="false" enterkeyhint="go" onbeforeinput={typed} onkeydown={e=>{if(e.key==='Enter'){e.preventDefault();strike(257)}}}/>
  </div>
{/if}
<style>
  .coming{display:grid;gap:8px;width:min(340px,80vw);margin-top:16px}
  .coming strong{font-variant-numeric:tabular-nums}
  .coming i{display:block;height:8px;background:#ffffff26}
  .coming b{display:block;height:100%;background:var(--hot);transition:width .5s}
  .why{margin:12px 0 0}
  .desk{position:fixed;inset:0;z-index:90;display:grid;place-items:center;box-sizing:border-box;padding:env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left);background:radial-gradient(ellipse 80% 70% at 50% 42%,#2b3140,#0b0c10 72%);outline:0!important;touch-action:none;overscroll-behavior:none;user-select:none;-webkit-user-select:none}
  /* The beige box every desk had. */
  .set{--side:clamp(14px,2.6vw,38px);--chin:58px;box-sizing:border-box;width:min(100vw - 24px,(100dvh - 24px - var(--chin) - var(--side))*4/3 + var(--side)*2);padding:var(--side) var(--side) 0;border-radius:20px 20px 26px 26px;background:linear-gradient(#e9e2cd,#d6cdb2 70%,#bfb596);box-shadow:inset 0 2px #fffaf0,inset 0 -5px 9px #8d845f80,0 34px 80px #000c}
  .glass{position:relative;overflow:hidden;border-radius:9px;background:#000;box-shadow:0 0 0 5px #a59b7d,0 0 0 7px #f4efdf80,inset 0 0 24px #000}
  canvas{display:block;width:100%;aspect-ratio:4/3;cursor:none;touch-action:none}
  .glass p{position:absolute;inset:0;display:grid;place-items:center;margin:0;background:#000;color:#c6c6c6;font:600 18px/1.3 var(--face)}
  .chin{display:flex;align-items:center;gap:4px;height:var(--chin);color:#4c462f}
  .chin button{display:grid!important;place-items:center;width:46px;height:46px;padding:0!important;color:#4c462f!important}
  .chin button:hover{color:#000!important}
  .chin button:focus-visible{outline:2px solid #4c462f!important;outline-offset:-3px}
  .lamp{width:9px;height:9px;margin-left:auto;border-radius:50%;background:#6d6747}
  .lamp.lit{background:#58e05b;box-shadow:0 0 9px #58e05b}
  .type{position:fixed!important;bottom:0;left:0;width:1px!important;height:1px!important;min-height:0!important;margin:0!important;padding:0!important;border:0!important;opacity:0;font-size:16px!important;pointer-events:none}
  @media(max-width:700px),(max-height:500px){
    .set{--side:0px;width:min(100vw,(100dvh - var(--chin))*4/3);border-radius:0;box-shadow:none}
    .glass{border-radius:0;box-shadow:none}
  }
  /* Room below for the phone's keyboard. */
  @media(max-width:700px) and (orientation:portrait){.desk{align-items:start;padding-top:max(env(safe-area-inset-top),6vh)}}
  /* A phone on its side: the buttons stand beside the picture. */
  @media(max-height:500px) and (orientation:landscape){
    .set{--chin:0px;display:flex;width:auto;height:100dvh;background:none}
    .glass{height:100%;aspect-ratio:4/3}
    .chin{flex-direction:column;height:auto;width:50px;padding:6px 2px;background:#d6cdb2}
    .lamp{margin:auto auto 6px}
  }
</style>
