<script module lang="ts">
  import type { View } from './store3d';
  // Where someone stood when they went to look at a title.
  let stood:{view:View;where:string}|undefined;
  type Item = {id:string;title:string;kind:string;year?:number;poster?:string};
</script>
<script lang="ts" generics="Mine extends Item">
  // The store from the inside. Walk around, take a tape home, or work a shift behind your own counter.
  import { onMount, untrack } from 'svelte';
  import { ArrowLeft, Clapperboard, Monitor, PaintRoller, Star, Undo2, Volume2, VolumeX } from 'lucide-svelte';
  import Manage from './Manage.svelte';
  import StoreSheet, { type Panel } from './StoreSheet.svelte';
  import { Crowd } from './crowd';
  import type { Store, Target } from './store3d';
  import { printable } from './shelfWindow';
  import { Shift, type Order } from './shift';
  import { clockOf, shop, type Known } from './shop.svelte';
  let {aisles:outside,loading,open,rental,back,office=false,desk,part=$bindable(''),list=$bindable(''),home:films=[]}:{/** The office is open over the store. */office?:boolean;desk:(open:boolean)=>void;part?:string;list?:string;home?:Known[];aisles:{name:string;items:Mine[]}[];loading:boolean;open:(i:Mine)=>void;rental:(f:{id:number;title:string;year?:number;poster?:string|null})=>void;back:()=>void}=$props();
  // The household's own store when it has one, and otherwise what is recommended.
  const own=$derived(shop.now), DEEP=24;
  const mine=$derived.by(()=>{
    if(!own)return [];
    const all=own.aisles.map(name=>({name,items:[] as Item[]}));
    for(const t of own.tapes)all[t.aisle].items.push({id:'tmdb:movie:'+t.id,title:t.title,kind:'movie',year:t.year,poster:t.poster??undefined});
    // Small aisles share a shelf until there is enough for one each.
    const shared:typeof all=[];
    for(const a of all.filter(a=>a.items.length)){
      const last=shared.at(-1);
      if(last&&(last.items.length<3||a.items.length<3))shared[shared.length-1]={name:last.name+', '+a.name.toLowerCase(),items:[...last.items,...a.items]};
      else shared.push(a);
    }
    // A long aisle goes on around the corner.
    return shared.flatMap(a=>Array.from({length:Math.ceil(a.items.length/DEEP)},(_,n)=>({name:a.name,items:a.items.slice(n*DEEP,(n+1)*DEEP)})));
  });
  const tmdb=(n:number)=>Number(shelf[n]?.id.split(':')[2]);
  let crowd:Crowd|undefined, panel=$state<Panel>(), frame=$state(0), along=$state(0), looked='';
  const settled=$derived(!!shop.view||shop.failed), aisles=$derived(own?mine:settled?outside:[]);
  onMount(shop.watch);
  const inStock=$derived(new Set(own?.tapes.filter(t=>t.home).map(t=>'tmdb:movie:'+t.id)));
  /** On the shelf now, or out with a customer. */
  const here=(n:number)=>!own||crowd?.waiting.has(tmdb(n))||inStock.has(shelf[n]?.id)||!own.tapes.some(t=>'tmdb:movie:'+t.id===shelf[n]?.id);
  let canvas=$state<HTMLCanvasElement>(), store=$state.raw<Store>(), broken=$state(false), ready=$state(false), helped=$state(false);
  let picked=$state<number>(), pickedItem=$state.raw<Item>();
  let game:Shift|undefined;
  type Hud={left:number;cash:number;stars:number;orders:Order[];bag:{tape:number;wound:boolean;back:boolean}[];bin:number;fit:number[];winding:number;room:number};
  let hud=$state.raw<Hud>(), over=$state.raw<{served:number;lost:number;earned:number;why:string;kept:boolean}>();
  let news=$state.raw<{id:number;text:string;good:boolean}[]>([]), quiet=$state(false), lit=$state(-1), touch=$state(false);
  const working=$derived(!!hud&&!over), letters=$derived(own?.mail.filter(m=>m.choices.length&&m.chosen===null).length??0);
  const KEY='request.shift.v2';

  // ---- Sounds, made on the spot ----
  let ctx:AudioContext|undefined;
  function note(tones:[number,number,number][],type:OscillatorType='triangle',level=.12){
    if(quiet)return;
    try{
      const c=ctx??=new AudioContext();void c.resume();
      for(const [hz,at,long] of tones){
        const o=c.createOscillator(), g=c.createGain(), t=c.currentTime+at;
        o.type=type;o.frequency.value=hz;g.gain.setValueAtTime(level,t);g.gain.exponentialRampToValueAtTime(.001,t+long);
        o.connect(g).connect(c.destination);o.start(t);o.stop(t+long+.02);
      }
    }catch{/* Quiet is fine. */}
  }
  /** A short breath of noise: a shoe on vinyl, a door. */
  function hush(hz:number,long:number,level:number){
    if(quiet||!ctx)return;
    const c=ctx, n=c.createBufferSource(), b=c.createBuffer(1,Math.ceil(c.sampleRate*long),c.sampleRate), d=b.getChannelData(0), f=c.createBiquadFilter(), g=c.createGain();
    for(let k=0;k<d.length;k++)d[k]=(Math.random()*2-1)*(1-k/d.length)**2;
    n.buffer=b;f.type='bandpass';f.frequency.value=hz;f.Q.value=.8;g.gain.value=level;n.connect(f).connect(g).connect(c.destination);n.start();
  }
  const SOUND={step:()=>hush(300+Math.random()*160,.09,.07),bell:()=>{note([[2349,0,.5],[1865,.13,.8]],'sine',.018);hush(700,.3,.02)},arrived:()=>note([[1318,0,.5],[1046,.16,.7]],'sine',.1),served:()=>note([[1568,0,.09],[2093,.07,.4]],'square',.04),lost:()=>note([[233,0,.25],[175,.2,.5]],'sawtooth',.05),wrong:()=>note([[196,0,.18]],'square',.05),
    took:()=>note([[150,0,.07],[95,.03,.1]],'square',.07),shelved:()=>note([[120,0,.08],[988,.05,.22]],'triangle',.09),sold:()=>note([[1568,0,.07],[2093,.06,.22]],'square',.02),wound:()=>note([[1760,0,.1]],'triangle',.08),back:()=>note([[95,0,.14]],'square',.08),full:()=>note([[196,0,.12]],'square',.04),closed:()=>note([[784,0,.4],[659,.2,.4],[523,.4,.9]],'triangle',.1)};

  const plain=(list:{name:string;items:Item[]}[])=>list.map(a=>({name:a.name,items:a.items}));
  /** Everything on a shelf, in the order the room counts it. */
  let shelf=$state.raw<Item[]>([]);
  let starting=false;
  $effect(()=>{
    if(!canvas||store||starting||!aisles.length)return;
    starting=true;
    const el=canvas, stock=plain(aisles).filter(a=>a.items.length).map((a,n)=>({a,n})).sort((x,y)=>Number(y.a.items.length>11)-Number(x.a.items.length>11)||x.n-y.n).map(x=>x.a).slice(0,21);
    void (async()=>{
      try{
        const [{openStore}]=await Promise.all([import('./store3d'),document.fonts?.load('900 40px Archivo').catch(()=>{})]);
        if(gone)return;
        store=openStore(el,stock,{tap,moved:()=>{helped=true;if(picked!==undefined)drop();winding=false}},stood?.where===(own?.name??'')?stood.view:undefined,matchMedia('(prefers-reduced-motion:reduce)').matches,own?.name,own?.look);
        shelf=store.stock as unknown as Item[];called=own?.name??'';stocked=tapesNow();
        const room=store;
        if(own)crowd=new Crowd(room,id=>shelf.findIndex(i=>i.id==='tmdb:movie:'+id),()=>{if(!game)restock()},(who,title)=>{if(!game){SOUND.sold();tell(who+' rented '+title,true)}});
        if(crowd)crowd.came=()=>{if(!game&&!office)SOUND.bell()};
        store.steps(SOUND.step);store.every(step);ready=true;
      }catch(e){console.warn(e);broken=true}
    })();
  });
  let gone=false, called='', told=0, stocked='', turn=$state(0);
  const tapesNow=()=>own?.tapes.map(t=>t.id).sort((a,b)=>a-b).join()??'';
  // Whatever was bought or sold in the office is on the shelves when it closes.
  $effect(()=>{
    if(office||!own)return;
    untrack(()=>{
      if(!store||!ready||hud||stocked===tapesNow())return;
      stood={view:store.view,where:called};crowd=undefined;store.close();store=undefined;ready=false;starting=false;looked='';turn++;
    });
  });
  // Tapes leave and come back while someone walks around.
  function restock(){
    if(!store||!own)return;
    for(let n=0;n<store.count;n++)if(n!==picked){
      const id=tmdb(n);
      store.out(n,Math.max(0,(own.tapes.find(t=>t.id===id)?.out??0)-(crowd?.waiting.has(id)?1:0)));
      if(store.shown(n)!==here(n))store.show(n,here(n));
    }
    store.returns(own.tapes.some(t=>t.binned));
  }
  $effect(()=>{
    const v=own;
    if(!store||!ready||hud||!v)return;
    crowd?.see(v,shop.part());
    restock();
    store.popcorn(v.extras.some(e=>e.id==='popcorn'&&e.have>0));
    store.quick(v.extras.some(e=>e.id==='sneakers'&&e.have>0)?1.3:1);
    store.night(!v.lit);
    const m=v.mine;store.feature(m?{id:'tmdb:movie:'+m.id,title:m.title,year:m.year,poster:m.poster??undefined}:undefined,m?'You brought this':'Bring a film');
    store.gallery(v.look.posters.map(id=>{const t=v.tapes.find(t=>t.id===id);return t&&{id:String(t.id),title:t.title,poster:t.poster??undefined}}));
    const now=JSON.stringify(v.look);if(now!==looked){looked=now;store.dress(v.look)}
  });
  $effect(()=>{if(!ready)return;const t=setTimeout(()=>helped=true,9000);return ()=>clearTimeout(t)});
  $effect(()=>{if(!own)return;along=shop.part();const t=setInterval(()=>along=shop.part(),1000);return ()=>clearInterval(t)});
  $effect(()=>{if(panel==='ask'&&!own?.ask)panel=undefined;if(panel==='bring'&&own&&!own.canBring)panel=undefined});
  function tell(text:string,good=true){const id=++told;news=[...news.slice(-2),{id,text,good}];setTimeout(()=>news=news.filter(n=>n.id!==id),2600)}
  async function advise(id:number){
    const n=shelf.findIndex(i=>i.id==='tmdb:movie:'+id), who=own?.ask?.who??'';
    if(!await shop.act({do:'recommend',ask:own!.ask!.id,id})){tell(shop.error,false);shop.error='';panel=undefined;return}
    panel=undefined;const fit=shop.fit;
    (fit===3?SOUND.served:fit?SOUND.shelved:SOUND.wrong)();
    tell(fit===3?who+' loves it. +14 XP':fit===2?'Close. +6 XP':fit===1?'Not really it. +3 XP':'They didn’t want that',fit>1);
    if(n>=0)crowd?.told(fit,n);
  }
  onMount(()=>{
    touch=matchMedia('(pointer:coarse)').matches;
    try{const v=JSON.parse(localStorage.getItem(KEY)??'{}');quiet=!!v.quiet}catch{/* Sound on. */}
    document.documentElement.style.overflow='hidden';
    return ()=>{gone=true;crowd=undefined;if(store&&!hud)stood={view:store.view,where:called};store?.close();store=undefined;void ctx?.close();document.documentElement.style.overflow=''};
  });
  const save=()=>{try{localStorage.setItem(KEY,JSON.stringify({quiet}))}catch{/* Only for this visit then. */}};

  // ---- Looking around ----
  function drop(){store?.release();picked=undefined;pickedItem=undefined}
  function tap(t:Target){
    helped=true;winding=false;
    if(!store||over)return;
    if(game)return work(t);
    if(t.kind==='tape'){
      if(!here(t.n))return;
      if(picked!==undefined)drop();
      store.visit(t,()=>{store!.hold(t.n);picked=t.n;pickedItem=shelf[t.n];SOUND.took()});
    }else if(t.kind==='aisle'){drop();store.visit(t,()=>{})}
    else if(!own)return;
    else if(t.kind==='computer'){drop();store.visit(t,()=>desk(true))}
    else if(t.kind==='stand'){drop();store.visit(t,()=>panel=own?.mine?'mine':'bring')}
    else if(t.kind==='frame'){drop();frame=t.n;store.visit(t,()=>panel='frame')}
    else if(t.kind==='guest'){
      drop();
      if(t.n===crowd?.asker){store.visit(t,()=>{if(own?.ask)panel='ask'});return}
      store.visit(t,()=>{const room=store;if(!room?.has(t.n))return;const lines=t.n<0?['All good here','Busy tonight','Aisle’s done']:['Just looking','Seen this one?','Hi there','So many tapes'];room.say(t.n,lines[Math.floor(Math.random()*lines.length)]);setTimeout(()=>{if(!gone)room.say(t.n)},2200)});
    }
  }

  // ---- Working ----
  let winding=$state(false);
  function work(t:Target){
    const s=store!, g=game!;
    s.visit(t,()=>{
      if(game!==g)return;
      if(t.kind==='tape')g.take(t.n);
      else if(t.kind==='guest')g.give(t.n);
      else if(t.kind==='bin')g.empty();
      else if(t.kind==='aisle')g.shelve(t.n);
      else winding=true;
      heard();
    });
  }
  let since=0;
  function step(dt:number){
    if(!game){crowd?.tick(dt);return}
    if(over)return;
    game.tick(dt);
    if(winding&&store)winding=game.wind(dt);
    store?.wind(winding);
    if(game.said.length)heard();
    if((since+=dt)>.15){since=0;show()}
  }
  function show(){
    if(!game)return;
    hud={left:game.left,cash:game.earned,stars:game.stars,orders:[...game.orders],bag:[...game.bag],bin:game.bin.length,fit:game.orders.filter(o=>game!.bag.some(h=>game!.suits(o,h))).map(o=>o.id),winding:game.winding,room:game.room};
  }
  function heard(){
    const g=game, s=store;
    if(!g||!s)return;
    for(const e of g.said.splice(0)){
      SOUND[e.kind]();
      if(e.kind==='arrived'){const o=g.orders.find(o=>o.id===e.order);if(o){s.person(o.id,o.spot);void s.wants(o.id,o.tape,o.aisle)}}
      if((e.kind==='served'||e.kind==='lost')&&e.order!==undefined)s.leave(e.order,e.kind==='served');
      if(e.kind!=='arrived'&&e.kind!=='took'&&e.kind!=='closed'){
        tell(e.text,!['lost','wrong','full'].includes(e.kind));
      }
      if(e.kind==='closed')return close(e.text);
    }
    for(let n=0;n<s.count;n++)if(s.shown(n)!==g.shelved(n))s.show(n,g.shelved(n));
    s.returns(g.bin.length>0);
    if(lit>=0&&!g.orders.some(o=>o.aisle===lit)){lit=-1;s.light(-1)}
    show();
  }
  function begin(){
    if(!store||!own?.shift)return;
    drop();panel=undefined;over=undefined;news=[];lit=-1;winding=false;crowd?.clear();
    game=new Shift({day:Math.min(14,own.level+own.league.tier*2),extras:own.extras.filter(e=>e.have).map(e=>e.id)},store.stock.map((t,n)=>({aisle:store!.aisleOf(n),title:t.title})));
    store.quick(game.has('sneakers')?1.45:1.12);store.popcorn(game.has('popcorn'));store.clear();
    // What is out with customers stays out.
    for(let n=0;n<store.count;n++){const on=here(n);store.show(n,on);if(!on)game.out.set(n,Infinity)}
    // Behind the counter is where people come.
    store.visit({kind:'guest',n:-1},()=>{});
    SOUND.arrived();show();
  }
  function close(why:string){
    const g=game;if(!g||!store)return;
    const result={served:g.served,lost:g.lost,earned:g.earned};
    over={...result,why,kept:true};
    void shop.act({do:'shift',...result}).then(ok=>{if(!ok&&over)over={...over,kept:false}});
    store.clear();store.light(-1);
  }
  function home(){
    const i=pickedItem!, known=outside.flatMap(a=>a.items).find(o=>o.id===i.id);
    if(known)open(known);else rental({id:Number(i.id.split(':')[2]),title:i.title,year:i.year,poster:i.poster});
  }
  function quit(){
    game=undefined;hud=undefined;over=undefined;news=[];winding=false;
    if(!store)return;
    store.clear();store.light(-1);store.returns(false);store.wind(false);
    crowd?.clear();
  }
  function hint(o:Order){lit=lit===o.aisle?-1:o.aisle;store?.light(lit)}
  const clock=(s:number)=>Math.floor(s/60)+':'+String(Math.floor(s%60)).padStart(2,'0');
  const missing=(e:Event)=>(e.currentTarget as HTMLElement).setAttribute('hidden','');
  const cover=(n:number)=>printable(shelf[n]?.poster);

  // ---- The stick under a thumb ----
  let knob=$state<[number,number]>([0,0]), thumb:number|undefined;
  function steer(e:PointerEvent){
    if(e.type==='pointerdown'){thumb=e.pointerId;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)}
    if(e.pointerId!==thumb)return;
    if(e.type==='pointerup'||e.type==='pointercancel'){thumb=undefined;knob=[0,0];store?.push(0,0);return}
    const box=(e.currentTarget as HTMLElement).getBoundingClientRect(), r=box.width/2;
    let x=(e.clientX-box.left-r)/r, y=(e.clientY-box.top-r)/r;
    const d=Math.hypot(x,y);if(d>1){x/=d;y/=d}
    knob=[x,y];store?.push(x,y);
  }
</script>
<div class="inside" role="region" aria-label="Inside the Video Store">
  {#key turn}<canvas bind:this={canvas} aria-label="The store. Drag to look around, tap the floor to walk, tap a tape to take it." tabindex="0"></canvas>{/key}
  {#if broken}<div class="card"><h1>The store won’t open</h1><p>This browser can’t draw it in 3D. The same tapes are on the shelves outside.</p><button class="fnaction" onclick={back}>Back outside</button></div>
  {:else if !ready}<div class="card quietly" role="status"><p>{!settled||aisles.length||loading?'Turning on the lights…':'Connect TMDB or Jellyfin to fill the shelves.'}</p></div>{/if}

  <header>
    <button class="chip" class:round={!working&&!!own} aria-label={working?'Leave the shift':own?'Leave the store':'Outside'} onclick={()=>working?quit():back()}><ArrowLeft size={18}/>{#if working}Leave the shift{:else if !own}Outside{/if}</button>
    {#if hud&&!over}
      <div class="till"><b class="time" class:late={hud.left<20}>{clock(hud.left)}</b><b class="cash">${hud.cash}</b><span aria-label={hud.stars+' of 5 stars'}>{#each [1,2,3,4,5] as n (n)}<Star size={15} fill={hud.stars>=n?'currentColor':'none'}/>{/each}</span></div>
    {:else if own}<div class="till"><b class="time">{clockOf(own.hour+along)}</b><b class="cash">${own.cash.toLocaleString('en')}</b></div>{/if}
    <div class="right">{#if own&&!working}<button class="chip round" aria-label="Decorate" onclick={()=>{drop();panel=panel==='decor'?undefined:'decor'}}><PaintRoller size={18}/></button><button class="chip round" aria-label="Office" onclick={()=>desk(true)}><Monitor size={18}/>{#if letters}<em class="dot">{letters}</em>{/if}</button>{/if}
      <button class="chip round" aria-label={quiet?'Turn sound on':'Turn sound off'} onclick={()=>{quiet=!quiet;save()}}>{#if quiet}<VolumeX size={18}/>{:else}<Volume2 size={18}/>{/if}</button></div>
  </header>
  {#if own&&ready&&!working&&!over&&!panel&&picked===undefined}<div class="now">
    {#if own.ask}<button class="chip hot" onclick={()=>tap({kind:'guest',n:crowd!.asker})}>Someone needs a film</button>{/if}
    {#if own.canBring}<button class="chip pink" onclick={()=>tap({kind:'stand'})}>Bring a film</button>{/if}
    {#if own.shift}<button class="chip" onclick={begin}>Work a shift</button>{/if}
    {#if !own.lit}<span class="chip">Closed until noon</span>{/if}
  </div>{/if}

  {#if working&&hud}
    <ol class="orders">{#each hud.orders as o (o.id)}{@const fits=hud.fit.includes(o.id)}<li class:lit={lit===o.aisle} class:fits><button onclick={()=>fits?work({kind:'guest',n:o.id}):hint(o)} aria-label={(o.tape!==undefined?shelf[o.tape].title:'Anything')+', from '+(store?.aisles[o.aisle].name??'')}>
      {#if o.tape!==undefined&&cover(o.tape)}<img src={cover(o.tape)} alt="" onerror={missing}/>{/if}
      <span><strong>{o.tape!==undefined?shelf[o.tape].title:'Anything from'}</strong><small>{fits?'Give it to them':store?.aisles[o.aisle].name}</small></span>
      <i style="scale:{Math.max(0,o.left/o.patience)} 1" class:late={o.left/o.patience<.3}></i>
    </button></li>{/each}</ol>
    <div class="bag" aria-label="In your hands">
      {#if hud.bin}<button class="chip hot" onclick={()=>work({kind:'bin'})}><Undo2 size={17}/> {hud.bin} returned</button>{/if}
      {#if hud.bag.some(h=>!h.wound)}<button class="chip hot" onclick={()=>work({kind:'rewinder'})}>{winding?'Rewinding…':'Rewind'}{#if hud.winding}<em style="scale:{hud.winding} 1"></em>{/if}</button>{/if}
      <div>{#each Array(hud.room) as _,n (n)}{@const h=hud.bag[n]}{#if h}<button class:raw={!h.wound} aria-label={(h.wound?'Put back ':'Rewind ')+shelf[h.tape].title} onclick={()=>work(h.wound?{kind:'aisle',n:store!.aisleOf(h.tape)}:{kind:'rewinder'})}>{#if cover(h.tape)}<img src={cover(h.tape)} alt="" onerror={missing}/>{/if}<b>{shelf[h.tape].title}</b></button>{:else}<span></span>{/if}{/each}</div>
    </div>
  {/if}
  <div class="news" aria-live="polite">{#each news as n (n.id)}<p class:bad={!n.good}>{n.text}</p>{/each}</div>

  {#if pickedItem&&picked!==undefined&&!hud}<div class="taken">
    <h2>{pickedItem.title}</h2><p>{[pickedItem.year,store?.aisles[store.aisleOf(picked)].name].filter(Boolean).join(' · ')}</p>
    <div><button class="fnaction" onclick={home}><Clapperboard size={18}/> Take it home</button><button class="fnoutline" onclick={drop}>Put it back</button></div>
  </div>{/if}

  {#if ready&&!helped&&!hud&&!panel}<p class="help">{touch?'Drag to look. Tap the floor to walk, a tape to take it.':'Drag to look. Click the floor or press W A S D to walk. Click a tape to take it.'}</p>{/if}
  {#if touch&&ready&&!over&&!panel}<div class="stick" role="presentation" onpointerdown={steer} onpointermove={steer} onpointerup={steer} onpointercancel={steer}><i style="translate:{knob[0]*26}px {knob[1]*26}px"></i></div>{/if}

  {#if over}<div class="card">
    <h1>{over.served?'Shift done':'Quiet one'}</h1>
    <p>{over.why}</p>
    <dl><div><dt>Rented</dt><dd>{over.served}</dd></div><div><dt>Walked out</dt><dd>{over.lost}</dd></div><div><dt>Earned</dt><dd>${over.earned}</dd></div></dl>
    {#if !over.kept}<p>{shop.error||'This shift didn’t reach the books.'}</p>{/if}
    <div class="go"><button class="fnaction" onclick={()=>{quit();desk(true)}}>To the office</button><button class="fnoutline" onclick={quit}>Look around</button></div>
  </div>{/if}
  {#if panel&&own}<StoreSheet bind:panel {frame} home={films} {advise}/>{/if}
  {#if office&&own}<div class="office"><Manage bind:part bind:list floor open={rental} drop={()=>desk(false)} {back}/></div>{/if}
</div>
<style>
  .inside{position:fixed;inset:0;z-index:40;background:#150612;overflow:hidden;overscroll-behavior:none;user-select:none;-webkit-user-select:none;--edge:max(14px,env(safe-area-inset-left))}
  canvas{position:absolute;inset:0;width:100%;height:100%;display:block;touch-action:none;outline:0;cursor:grab;animation:open .9s ease-out both}
  @keyframes open{from{opacity:0;filter:brightness(2.4)}}
  .chip :global(svg){flex:none}
  @media(prefers-reduced-motion:reduce){canvas{animation:none}}
  canvas:active{cursor:grabbing}
  /* A lens that is a little old, and film that is a little fast. */
  .inside:before,.inside:after{content:'';position:absolute;z-index:0;inset:0;pointer-events:none}
  .inside>:global(*:not(canvas)){z-index:1}
  .inside:before{background:radial-gradient(120% 90% at 50% 46%,#0000 52%,#03020880 100%);z-index:1}
  .inside:after{inset:-60px;opacity:.13;mix-blend-mode:overlay;background:url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='220' height='220'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='.9' numOctaves='2' stitchTiles='stitch'/%3E%3CfeColorMatrix values='0 0 0 0 .5 0 0 0 0 .5 0 0 0 0 .5 0 0 0 2 -.4'/%3E%3C/filter%3E%3Crect width='220' height='220' filter='url(%23n)'/%3E%3C/svg%3E");animation:film .7s steps(1) infinite}
  @keyframes film{0%{translate:0 0}20%{translate:-31px 22px}40%{translate:24px -37px}60%{translate:-18px -26px}80%{translate:36px 15px}}
  @media(prefers-reduced-motion:reduce){.inside:after{animation:none}}
  .office{position:absolute;inset:0;z-index:8!important;overflow:auto;overscroll-behavior:contain;background:var(--bg);user-select:text;-webkit-user-select:text}
  .right{margin-left:auto;display:flex;gap:7px}.right .chip.round{margin:0}
  .now{position:absolute;right:var(--edge);bottom:calc(18px + env(safe-area-inset-bottom));display:grid;justify-items:end;gap:8px}
  .chip.pink{background:#ff4f93;color:#180a14}.dot{position:absolute;inset:4px 4px auto auto!important;height:auto!important;min-width:17px;padding:3px 0;background:#ff4f93!important;color:#180a14;font:900 12px/1 var(--face);text-align:center}
  header{position:absolute;inset:0 0 auto;display:flex;align-items:start;gap:8px;padding:calc(10px + env(safe-area-inset-top)) var(--edge) 0;pointer-events:none}
  header>*,.orders,.bag>*,.now>*{pointer-events:auto}
  .chip{all:unset;pointer-events:auto;position:relative;box-sizing:border-box;display:inline-flex;align-items:center;justify-content:center;gap:7px;min-height:46px;padding:0 14px;background:#150612d9;color:#fff6ea;font:800 15px/1 var(--face);cursor:pointer;overflow:hidden;white-space:nowrap}
  .chip:focus-visible{outline:3px solid #ffb24d;outline-offset:2px}
  .chip.hot{background:#ffb24d;color:#24121f}
  .chip.round{width:46px;padding:0}
  .chip em{position:absolute;inset:auto 0 0;height:5px;background:#24121f;transform-origin:0 0}
  .till{display:flex;flex-wrap:wrap;align-items:center;gap:2px 14px;min-height:46px;padding:0 14px;background:#150612d9;color:#fff6ea;font:900 20px/1 var(--face);font-stretch:84%;font-variant-numeric:lining-nums tabular-nums;text-transform:uppercase}
  .till b{all:unset}.till span{display:flex;color:#ffb24d}.time.late{color:#ff6a8a!important}
  .orders{position:absolute;top:calc(66px + env(safe-area-inset-top));left:0;right:0;display:flex;gap:7px;list-style:none;margin:0;padding:0 var(--edge);overflow-x:auto;scrollbar-width:none}
  .orders li{flex:0 0 auto}
  .orders button{all:unset;position:relative;display:flex;align-items:center;gap:9px;width:172px;height:62px;box-sizing:border-box;padding:0 10px 5px 0;background:#fff6ea;color:#24121f;cursor:pointer;overflow:hidden}
  .orders button,.orders button:hover{color:#24121f!important}
  .orders .lit button{outline:3px solid #ff4fa8;outline-offset:-3px}
  .orders .fits button{background:#4fd685}
  .orders img{width:40px;height:62px;margin-bottom:-5px;object-fit:cover}.orders span{min-width:0;display:grid;gap:3px;padding-left:0}.orders button>span:first-child,.orders img:global([hidden])+span{padding-left:12px}.orders img:global([hidden]){display:none}
  .orders strong{font:800 14px/1.1 var(--face);display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
  .orders small{all:unset;font:700 12px/1.1 var(--face);opacity:.72;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .orders i{position:absolute;inset:auto 0 0;height:5px;background:#2f9d6a;transform-origin:0 0;transition:scale .16s linear}.orders i.late{background:#d8362f}
  .bag{position:absolute;right:var(--edge);bottom:calc(16px + env(safe-area-inset-bottom));display:grid;justify-items:end;gap:7px;pointer-events:none}
  .bag div{display:flex;gap:6px}
  .bag div :is(span,button){all:unset;pointer-events:auto;position:relative;width:52px;height:78px;box-sizing:border-box;overflow:hidden;display:grid;place-items:center;background:#24121f}
  .bag div span{pointer-events:none;border:2px dashed #fff6ea66;background:#15061299}
  .bag div button{cursor:pointer}.bag div button:focus-visible{outline:3px solid #ffb24d}
  .bag img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover}.bag div b{font:800 10px/1.1 var(--face);color:#fff6ea;padding:4px;overflow-wrap:anywhere}
  .bag .raw:after{content:'Rewind';position:absolute;z-index:1;inset:auto 0 0;background:#ff4fa8;color:#24121f;font:900 11px/1 var(--face);text-align:center;padding:3px 0 4px;text-transform:uppercase;font-stretch:80%}
  .news{position:absolute;left:50%;top:calc(74px + env(safe-area-inset-top));translate:-50% 0;width:max-content;max-width:calc(100% - 28px);display:grid;gap:6px;justify-items:center;pointer-events:none}
  .news p{margin:0;padding:9px 14px 10px;background:#ffb24d;color:#24121f;font:900 19px/1 var(--face);font-stretch:86%;text-transform:uppercase;animation:up .25s both;text-align:center}
  .news p.bad{background:#ff6a8a}
  @keyframes up{from{opacity:0;transform:translateY(14px)}}
  .taken:before{content:'';position:absolute;z-index:-1;inset:-70px -30px -40px;background:linear-gradient(#15061200,#150612e6 55%);pointer-events:none}
  .taken{position:absolute;left:var(--edge);right:var(--edge);bottom:calc(20px + env(safe-area-inset-bottom));max-width:470px;color:#fff6ea;text-shadow:0 1px 12px #150612}
  .inside h2{background:none!important;padding:0!important;color:#fff6ea!important}
  .taken h2{all:unset;display:block;font:900 clamp(30px,8vw,58px)/.94 var(--face);font-stretch:110%;letter-spacing:-.03em;text-transform:uppercase;text-wrap:balance}
  .taken p{margin:8px 0 14px;font-size:16px;font-weight:600}.taken div{display:flex;gap:8px}.taken div button{flex:1 1 auto!important;min-width:0;padding:0 14px;white-space:nowrap}
  .help{position:absolute;left:50%;bottom:calc(210px + env(safe-area-inset-bottom));translate:-50% 0;width:max-content;max-width:min(80vw,360px);margin:0;padding:11px 15px;background:#150612d9;color:#fff6ea;font-size:15px;font-weight:600;line-height:1.35;text-align:center;pointer-events:none}
  .stick{position:absolute;left:calc(var(--edge) + 4px);bottom:calc(16px + env(safe-area-inset-bottom));width:112px;height:112px;border-radius:50%;border:2px solid #fff6ea59;background:#1506126e;touch-action:none}
  .stick i{position:absolute;inset:29px;border-radius:50%;background:#fff6eacc}
  .taken~.stick{display:none}
  .card{position:absolute;inset:0;margin:auto;box-sizing:border-box;width:min(440px,calc(100vw - 28px));height:fit-content;max-height:calc(100svh - 90px);overflow:auto;padding:24px 22px;background:#24121f;color:#fff6ea}
  .card h1{all:unset;display:block;font:900 42px/.92 var(--face);font-stretch:112%;letter-spacing:-.03em;text-transform:uppercase;color:#ffb24d}
  .card p{margin:10px 0 0;font-size:16px;line-height:1.4}
  .quietly{background:none;text-align:center}
  dl{display:grid;grid-template-columns:repeat(3,1fr);gap:7px;margin:18px 0 0}dl div{background:#ffffff12;padding:9px 10px 10px}dt{font-size:12px;font-weight:700;opacity:.8}dd{margin:3px 0 0;font:900 25px/1 var(--face);font-stretch:84%}
  .go{display:flex;flex-wrap:wrap;gap:8px;margin-top:18px}
  @media(max-width:619px){.taken{bottom:calc(16px + env(safe-area-inset-bottom))}.till{gap:0 10px;padding:0 10px;font-size:18px}.till span{width:auto}}
</style>
