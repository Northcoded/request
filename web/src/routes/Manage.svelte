<script lang="ts">
  // The office behind the store. What it sells, who works there, and how it does in the league.
  import { onMount } from 'svelte';
  import { ArrowLeft, DoorOpen, Search, Star, X } from 'lucide-svelte';
  import Chips from './Chips.svelte';
  import { printable } from './shelfWindow';
  import { clockOf, dayOf, shop, type Film, type List, type Market, type Skill, type Tape } from './shop.svelte';
  let {part=$bindable(''),list=$bindable(''),drop,back,open,floor=false}:{/** Opened over the store itself. */floor?:boolean;part?:string;list?:string;drop:()=>void;back:()=>void;open:(i:{id:number;title:string;year:number;poster:string|null})=>void}=$props();
  const s=$derived(shop.now);
  let el=$state<HTMLElement>();
  onMount(shop.watch);

  // ---- Its clock runs on between two answers ----
  let along=$state(0);
  $effect(()=>{
    if(!s)return;
    along=shop.part();
    const t=setInterval(()=>along=shop.part(),1000);
    return ()=>clearInterval(t);
  });
  const lines=$derived.by(()=>{
    if(!s)return [];
    const old=s.ticker.filter(l=>l[0]<s.hour), fresh=s.ticker.filter(l=>l[0]===s.hour);
    // What happened this hour comes in as it happens.
    const met:Record<string,number>={};
    return [...old,...fresh.slice(0,Math.ceil(fresh.length*along))].map(([h,text])=>{const k=h+text;met[k]=(met[k]??0)+1;return {h,text,key:k+met[k]}}).slice(-14).reverse();
  });

  // ---- Opening ----
  let name=$state(''), first=$state('');
  const starts=$derived(shop.view&&!shop.view.open?shop.view.lists:[]);
  $effect(()=>{if(!first&&starts.length)first=starts[0].id});

  // ---- Buying ----
  let market=$state.raw<Market>(), closed=$state(false), typed=$state(''), words=$state('');
  $effect(()=>{const t=typed.trim();const wait=setTimeout(()=>words=t,t?300:0);return ()=>clearTimeout(wait)});
  const wanted=$derived(part==='buy'&&!!s);
  let asked='';
  $effect(()=>{
    if(!wanted)return;
    const l=list, q=words, day=Math.floor((s?.hour??0)/24);
    // A new day brings a new clear-out. Nothing else changes by itself.
    void day;
    const key=l+'|'+q;
    if(asked!==key)market=undefined;
    asked=key;closed=false;
    let live=true;
    shop.market(l,q).then(m=>{if(live)market=m},()=>{if(live)closed=true});
    return ()=>{live=false};
  });
  const owned=$derived(new Set(s?.tapes.map(t=>t.id)));
  const groups=$derived.by(()=>{
    const by:Record<string,List[]>={};
    for(const l of market?.lists??[])(by[l.group]??=[]).push(l);
    return Object.entries(by);
  });

  // ---- Stock ----
  const SORTS:Record<string,{name:string;by:(t:Tape)=>number}>={week:{name:'Busiest',by:t=>-(t.week*100+t.last)},idle:{name:'Quietest',by:t=>t.week*100+t.last+t.rented/100},earned:{name:'Earned most',by:t=>-t.earned},demand:{name:'Most wanted',by:t=>-t.demand},wear:{name:'Most worn',by:t=>-t.wear}};
  let sort=$state('week'), aisle=$state(''), many=$state(48);
  const stock=$derived((s?.tapes??[]).filter(t=>!aisle||String(t.aisle)===aisle).sort((a,b)=>SORTS[sort].by(a)-SORTS[sort].by(b)));
  let selling=$state(0);
  function sell(t:Tape){if(selling!==t.id){selling=t.id;return}selling=0;void shop.act({do:'sell',id:t.id})}

  const PARTS=[['','Office'],['stock','Stock'],['buy','Buy'],['floor','Store'],['team','Team'],['league','League']];
  const waiting=$derived(s?.mail.filter(m=>m.choices.length&&m.chosen===null).length??0);
  const letters=$derived([...(s?.mail??[])].reverse());
  const shownMail=$derived([...letters.filter(m=>m.choices.length&&m.chosen===null),...letters.filter(m=>!m.choices.length||m.chosen!==null)].slice(0,12));
  const front=$derived.by(()=>{
    if(!s)return [];
    const best=(a:Tape,b:Tape)=>b.demand-a.demand, inside=s.tapes.filter(t=>t.window&&t.poster).sort(best);
    return [...inside,...s.tapes.filter(t=>!t.window&&t.poster).sort(best)].slice(0,9);
  });
  const place=$derived((s?.league.table.findIndex(r=>r.you)??0)+1);
  const nth=(n:number)=>n+(['th','st','nd','rd'][n%10>3||Math.floor(n/10)===1?0:n%10]);
  const SKILLS:[Skill,string,string][]=[['taste','Taste','You can tell what people will want'],['haggle','Haggle','Tapes cost 4% less each time'],['charm','Charm','Regulars warm to you, and nobody minds the price'],['hustle','Hustle','7% more people come in each time']];
  const ago=(h:number)=>{const d=Math.floor(s!.hour/24)-Math.floor(h/24);return d<1?'Today':d===1?'Yesterday':d<7?dayOf(h):Math.floor(d/7)+(d<14?' week ago':' weeks ago')};
  const cover=(p:string|null,size='w185')=>printable(p??undefined,size);
  const missing=(e:Event)=>(e.currentTarget as HTMLElement).setAttribute('hidden','');
  const cash=(n:number)=>(n<0?'−$':'$')+Math.abs(n).toLocaleString('en');
  const top=$derived(Math.max(1,...(s?.weeks??[]).flatMap(w=>[w.rentals,w.theirs])));
</script>

{#snippet box(p:string|null,title:string)}<span class="box"><b>{title}</b>{#if cover(p)}<img src={cover(p)} alt="" loading="lazy" onerror={missing}/>{/if}</span>{/snippet}
{#snippet stat(n:number,name:string)}<span class="stat"><small>{name}</small><b>{n}</b><i style="--n:{n/20}"></i></span>{/snippet}
{#snippet sale(f:Film)}
  <li><button class="look" onclick={()=>open(f)} aria-label={f.title}>{@render box(f.poster,f.title)}</button>
    <div><strong>{f.title}</strong><small>{f.year} · {s!.aisles[f.aisle]}</small>
      <span class="want" role="img" aria-label="Demand between {f.low} and {f.high}"><i style="--a:{f.low}%;--b:{f.high}%"></i><small>{f.low===f.high?f.low:f.low+'–'+f.high}</small></span>
      <small>{f.lists===1?'On 1 list':'On '+f.lists+' lists'}</small></div>
    {#if f.owned||owned.has(f.id)}<em>In stock</em>{:else}<button class="buy" class:deal={f.deal} disabled={shop.busy||s!.cash<f.price} aria-label="Buy {f.title} for ${f.price}" onclick={()=>shop.act({do:'buy',id:f.id})}>${f.price}</button>{/if}
  </li>
{/snippet}

<div class="manage" bind:this={el}>
  {#if !shop.view}
    <div class="lot"></div><p class="wait" role="status">{shop.failed?'The store can’t be reached right now.':'Unlocking the door…'}</p>
  {:else if !s}
    <div class="lot empty"><button class="fnback" onclick={back}><ArrowLeft size={16}/> Video Store</button>
      <h1>Open your<br/>own store</h1></div>
    {#if !starts.length}<p class="wait">The lists on For you are still being read. The first shelves are filled from them, so come back in a few minutes.</p>
    {:else}<form onsubmit={async e=>{e.preventDefault();if(await shop.act({do:'open',name,list:first}))drop()}}>
      <label class="named"><span>Name</span><input bind:value={name} maxlength="30" required placeholder="Your sign goes here" autocomplete="off"/></label>
      <fieldset><legend>What’s on the shelves</legend>
        <div class="starts">{#each starts as l (l.id)}<label class:on={first===l.id}><input type="radio" bind:group={first} value={l.id}/><span class="fan">{#each l.posters as p (p)}<img src={cover(p)} alt="" loading="lazy" onerror={missing}/>{/each}</span><strong>{l.name}</strong></label>{/each}</div>
      </fieldset>
      <div class="sure"><button class="fnaction" disabled={shop.busy||!name.trim()||!first}>Open the doors</button></div>
    </form>{/if}
  {:else}
    {#if floor}<header class="top"><h1>{s.name}</h1><button class="fnaction" onclick={drop}><DoorOpen size={19}/> Back to the floor</button></header>
    {:else}<div class="lot" class:dark={!s.lit} class:low={part!==''}>
      <button class="fnback" onclick={back}><ArrowLeft size={16}/> Video Store</button>
      <h1 style="--long:{Math.max(9,s.name.length)}">{s.name}</h1>
      {#if part===''}<div class="glass">{#each front as t (t.id)}<button onclick={()=>open(t)} aria-label={t.title}>{@render box(t.poster,t.title)}</button>{/each}
        <b class="door">{s.lit?'Open':'Closed'}</b></div>{/if}
    </div>{/if}
    <dl class="board" class:low={part!==''}>
      <div class="time"><dt>{dayOf(s.hour)}</dt><dd>{clockOf(s.hour+along)}</dd></div>
      <div><dt>Till</dt><dd class:red={s.cash<0}>{cash(s.cash)}</dd></div>
      <div class="rep"><dt>Reputation</dt><dd>{s.rep}</dd></div>
      <div><dt>{s.league.name}</dt><dd>{nth(place)}</dd></div>
      <div class="xp"><dt>Level {s.level}</dt><dd><i style="--n:{s.xp/s.need}"></i><small>{s.xp}/{s.need}</small></dd></div>
      {#if !floor}<button class="fnaction" onclick={drop}><DoorOpen size={19}/> {s.shift?'Work a shift':'Drop in'}</button>{/if}
    </dl>
    <Chips label="Part of the business" bind:value={()=>part,v=>{part=v;list='';typed='';many=48}} options={PARTS.map(([value,n])=>({value,name:n,count:value===''?waiting:undefined}))}/>
    {#if s.points>0&&part!=='team'}<button class="spend" onclick={()=>part='team'}><Star size={17} fill="currentColor"/> {s.points===1?'1 skill point':s.points+' skill points'} to spend</button>{/if}

    {#if part===''}
      <div class="office">
        <section class="live"><h2>On the floor</h2>
          <ol aria-live="off">{#each lines as l (l.key)}<li><small>{clockOf(l.h)}</small>{l.text}</li>{:else}<li>The first customers come in at noon.</li>{/each}</ol></section>
        <section class="mail"><h2>Mail</h2>
          <ul>{#each shownMail as m (m.id)}<li class:ask={m.choices.length&&m.chosen===null}>
            <small>{m.from} · {ago(m.hour)}</small><strong>{m.title}</strong><p>{m.text}</p>
            {#if m.choices.length}{#if m.chosen===null}<div>{#each m.choices as c,n (n)}<button disabled={shop.busy||c.cash<0&&s.cash+c.cash<-50} onclick={()=>shop.act({do:'answer',id:m.id,choice:n})}>{c.text}</button>{/each}</div>{:else}<p class="after">{m.choices[m.chosen].after}</p>{/if}{/if}
          </li>{/each}</ul></section>
        <div class="side">
          <section><h2>This week</h2><div class="match"><span><small>You</small><b>{s.week.rentals}</b></span><i>v</i><span><small>{s.league.rival}</small><b>{s.week.theirs}</b></span></div>
            <p>{cash(s.week.takings)} in, {cash(s.week.costs)} out. {s.week.turned} left with nothing. ${s.rent} rent and ${s.wages*7} wages a week.</p></section>
          {#if s.wishes.length}<section><h2>People ask for</h2><ul class="sales">{#each s.wishes as w (w.film.id)}{@render sale(w.film)}<li class="who">{w.who}, before {dayOf(w.until)}</li>{/each}</ul></section>{/if}
          <section><h2>To do</h2><ul class="goals">{#each [...s.goals].sort((a,b)=>Number(a.done)-Number(b.done)).slice(0,6) as g (g.what)}<li class:done={g.done}><span>{g.what}</span><b>{g.done?'Done':g.xp+' XP'}</b></li>{/each}</ul></section>
        </div>
      </div>
    {:else if part==='stock'}
      <div class="tools"><b>{s.tapes.length} of {s.space}</b>
        <select bind:value={sort} aria-label="Sort by">{#each Object.entries(SORTS) as [v,o] (v)}<option value={v}>{o.name}</option>{/each}</select>
        <select bind:value={aisle} aria-label="Aisle"><option value="">Every aisle</option>{#each s.aisles as a,n (a)}<option value={String(n)}>{a}</option>{/each}</select></div>
      <ul class="stock">{#each stock.slice(0,many) as t (t.id)}<li class:out={!t.home}>
        <button class="look" onclick={()=>open(t)} aria-label={t.title}>{@render box(t.poster,t.title)}{#if t.out}<em>{t.home?t.out+' of 3 out':'All out'}</em>{/if}</button>
        <div><strong>{t.title}</strong><small>{s.aisles[t.aisle]}{t.pick?' · Your pick':t.window?' · In the window':''}</small>
          <dl><div><dt>Week</dt><dd>{t.week}</dd></div><div><dt>Last</dt><dd>{t.last}</dd></div><div><dt>Earned</dt><dd>${t.earned}</dd></div><div><dt>Demand</dt><dd>{t.demand}</dd></div></dl>
          <span class="tapewear" role="img" aria-label="{t.wear}% worn"><i style="--n:{1-t.wear/100}"></i></span></div>
        <button class="sell" disabled={shop.busy||t.out>0} onclick={()=>sell(t)}>{selling===t.id?'Sure?':'Sell $'+t.worth}</button>
      </li>{/each}</ul>
      {#if stock.length>many}<button class="fnoutline more" onclick={()=>many+=96}>Show more</button>{/if}
    {:else if part==='buy'}
      <div class="tools"><b>{cash(s.cash)}</b><b>{s.space-s.tapes.length} free</b><label class="find"><Search size={18}/><input bind:value={typed} maxlength="80" placeholder="Find a film" aria-label="Find a film to buy"/>{#if typed}<button aria-label="Clear" onclick={()=>typed=''}><X size={18}/></button>{/if}</label></div>
      {#if closed}<p class="wait">The catalogue can’t be reached right now.</p>
      {:else if !market}<p class="wait" role="status">Loading…</p>
      {:else}
        {#if list||words}<div class="on"><h2>{words?'Found':market.name}</h2>{#if list&&!words}<button class="fnoutline" onclick={()=>list=''}><ArrowLeft size={17}/> All lists</button>{#if s.window===list}<b>In your window</b>{:else}<button class="fnoutline" disabled={shop.busy} onclick={()=>shop.act({do:'window',list})}>Put it in the window</button>{/if}{/if}</div>
          {#if !market.films.length}<p class="wait">Nothing by that name is on a list.</p>{/if}
        {:else if market.films.length}<h2 class="lone">Half price today</h2>{/if}
        <ul class="sales wide">{#each market.films as f (f.id)}{@render sale(f)}{/each}</ul>
        {#each groups as [g,all] (g)}<h2 class="lone">{g}</h2><div class="starts">{#each all as l (l.id)}<button onclick={()=>{list=l.id;(el?.closest('.office')??window).scrollTo({top:0,behavior:'instant'})}}><span class="fan">{#each l.posters as p (p)}<img src={cover(p)} alt="" loading="lazy" onerror={missing}/>{/each}</span><strong>{l.name}</strong></button>{/each}</div>{/each}
      {/if}
    {:else if part==='floor'}
      <div class="two">
        <section><h2>Window</h2><p>{s.window?s.windowName:'Nothing is in the window.'}</p>{#if s.window&&s.hour-s.windowSince>120}<p>It has been there a while, and people have stopped looking.</p>{/if}<button class="fnoutline" onclick={()=>part='buy'}>Pick a list</button></section>
        <section><h2>Prices</h2>{#each [['New tapes',0],['Everything else',1]] as const as [n,k] (k)}<div class="price"><span>{n}</span>
          <button aria-label="{n}: a dollar less" disabled={shop.busy||s.prices[k]<=1} onclick={()=>shop.act({do:'price',new:s.prices[0]-(k?0:1),old:s.prices[1]-(k?1:0)})}>−</button><b>${s.prices[k]}</b>
          <button aria-label="{n}: a dollar more" disabled={shop.busy||s.prices[k]>=9} onclick={()=>shop.act({do:'price',new:s.prices[0]+(k?0:1),old:s.prices[1]+(k?1:0)})}>+</button></div>{/each}</section>
      </div>
      <h2 class="lone">For the store</h2>
      <ul class="extras">{#each s.extras as e (e.id)}<li class:have={!e.more}><div><strong>{e.name}{e.have>1?' × '+e.have:''}</strong><small>{e.what}</small></div>
        {#if e.more}<button class="buy" disabled={shop.busy||s.cash<e.price} aria-label="Buy {e.name} for ${e.price}" onclick={()=>shop.act({do:'extra',id:e.id})}>${e.price}</button>{:else}<em>Yours</em>{/if}</li>{/each}</ul>
    {:else if part==='team'}
      <h2 class="lone">You, level {s.level}</h2>
      <ul class="skills">{#each SKILLS as [k,n,what] (k)}<li><b>{s.skills[k]}</b><div><strong>{n}</strong><small>{what}</small></div>{#if s.points>0&&s.skills[k]<10}<button class="buy" disabled={shop.busy} aria-label="Put a point into {n}" onclick={()=>shop.act({do:'skill',skill:k})}>+1</button>{/if}</li>{/each}</ul>
      <h2 class="lone">Staff, {s.staff.length} of {s.jobs}</h2>
      {#if s.staff.length}<ul class="people">{#each s.staff as w (w.id)}<li><strong>{w.name}</strong><small>{s.aisles[w.loves]} · ${w.wage} a day · {w.mood>70?'Happy':w.mood>40?'Fine':'Unhappy'}</small><div>{@render stat(w.speed,'Speed')}{@render stat(w.charm,'Charm')}{@render stat(w.care,'Care')}</div><button disabled={shop.busy} onclick={()=>shop.act({do:'fire',id:w.id})}>Let go</button></li>{/each}</ul>{:else}<p class="wait">You’re on your own.</p>{/if}
      <h2 class="lone">Looking for work</h2>
      <ul class="people">{#each s.applicants as w (w.id)}<li><strong>{w.name}</strong><small>{s.aisles[w.loves]} · ${w.wage} a day</small><div>{@render stat(w.speed,'Speed')}{@render stat(w.charm,'Charm')}{@render stat(w.care,'Care')}</div><button class="hire" disabled={shop.busy||s.staff.length>=s.jobs} onclick={()=>shop.act({do:'hire',id:w.id})}>Hire</button></li>{:else}<li>Nobody until next week.</li>{/each}</ul>
      <h2 class="lone">Regulars</h2>
      <ul class="regulars">{#each [...s.regulars].sort((a,b)=>b.bond-a.bond) as r (r.name)}<li><strong>{r.name}</strong><small>{s.aisles[r.loves]}{r.last?' · Last took '+r.last:''}</small><span class="bond"><i style="--n:{r.bond/100}"></i></span>{#if r.friend}<em>Friend</em>{/if}</li>{/each}</ul>
    {:else}
      <div class="tables">
        <section><h2>{s.league.name}</h2><p>Season {s.league.season}, week {s.league.round+1} of {s.league.rounds}. This week: {s.league.rival}.</p>
          <table><thead><tr><th></th><th>Store</th><th>W</th><th>D</th><th>L</th><th>Tapes</th><th>Pts</th></tr></thead>
            <tbody>{#each s.league.table as r,n (r.name)}<tr class:you={r.you} class:up={n<2&&s.league.tier<4} class:down={n>5&&s.league.tier>0}><td>{n+1}</td><th scope="row">{r.name}</th><td>{r.won}</td><td>{r.drawn}</td><td>{r.lost}</td><td>{r.rentals.toLocaleString('en')}</td><td>{r.points}</td></tr>{/each}</tbody></table>
          <p>The top two go up{s.league.tier?', the last two go down':''}.</p></section>
        <section><h2>Weeks</h2>{#if s.weeks.length}<ol class="weeks">{#each [...s.weeks].reverse().slice(0,14) as w (w.week)}{@const near=Math.abs(w.rentals-w.theirs)<=Math.max(w.rentals,w.theirs)*.02}<li><b class={near?'draw':w.rentals>w.theirs?'win':'loss'}>{near?'D':w.rentals>w.theirs?'W':'L'}</b><div><strong>{w.rival}</strong><i style="--n:{w.rentals/top}"></i><i class="them" style="--n:{w.theirs/top}"></i></div><span>{w.rentals}–{w.theirs}</span><em class:red={w.takings<w.costs}>{cash(w.takings-w.costs)}</em></li>{/each}</ol>{:else}<p>The first result comes in at the end of the week.</p>{/if}
          {#if s.brought.length}<h2 class="won">Films you brought</h2><ul class="brought">{#each [...s.brought].reverse() as b (b.id+'/'+b.week)}<li><button class="look" aria-label={b.title} onclick={()=>open({id:b.id,title:b.title,year:0,poster:b.poster})}>{@render box(b.poster,b.title)}</button><b class={b.verdict}>{b.verdict==='steady'?'Fine':b.verdict}</b></li>{/each}</ul>{/if}
          {#if s.trophies.length}<h2 class="won">Won</h2><ul class="cups">{#each s.trophies as t (t)}<li>{t}</li>{/each}</ul>{/if}</section>
      </div>
    {/if}
  {/if}
  {#if shop.error}<div class="oops" role="alert">{shop.error} <button aria-label="Dismiss" onclick={()=>shop.error=''}><X size={18}/></button></div>{/if}
</div>

<style>
  .manage{--line:#ffffff24;--card:#ffffff0f;padding-bottom:70px;font-variant-numeric:lining-nums tabular-nums}
  .manage :is(ul,ol){list-style:none;margin:0;padding:0}
  :global(:where(.fn .manage)) b{background:none;padding:0;color:inherit;font-size:inherit;text-transform:none}
  .manage small{margin:0;font-size:14px;font-weight:600;opacity:.8;line-height:1.3;color:inherit}
  .manage strong{font-size:17px;font-weight:800;line-height:1.15}
  .manage button:focus-visible,.manage select:focus-visible{outline:3px solid var(--ink);outline-offset:2px}

  /* The front of the store, seen from the parking lot. */
  .lot{position:relative;margin:0!important;display:grid;align-content:end;justify-items:center;gap:clamp(14px,2.4vw,30px);padding:calc(var(--bar,64px) + 62px) var(--pad) 0;background:radial-gradient(70% 62% at 50% 42%,color-mix(in oklab,var(--hot) 30%,var(--bg)),var(--bg));overflow:hidden;min-height:150px}
  .lot.empty{justify-items:start;padding-bottom:26px}
  .manage .lot h1{margin:0;color:var(--hot);font:900 min(calc(114vw/var(--long,9)),130px)/.86 var(--face);font-stretch:112%;letter-spacing:-.045em;text-transform:uppercase;text-align:center;text-shadow:0 0 .32em color-mix(in oklab,var(--hot) 55%,transparent);max-width:100%;text-wrap:balance}
  .manage .lot.empty h1{text-align:left;font-size:clamp(46px,9vw,140px)}
  .dark{background:var(--bg)}.manage .dark h1{color:color-mix(in oklab,var(--hot) 48%,var(--bg));text-shadow:none}
  .glass{position:relative;box-sizing:border-box;width:min(100%,1180px);display:flex;justify-content:center;gap:clamp(5px,.8vw,12px);padding:clamp(10px,1.5vw,20px) clamp(10px,1.5vw,20px) 0;border:clamp(5px,.6vw,9px) solid color-mix(in oklab,var(--ink) 20%,var(--bg));border-bottom:0;background:linear-gradient(#ffd58a,#ffb24d 70%,#d97f35)}
  .dark .glass{background:linear-gradient(#2b2438,#1c1526)}.dark .glass .box{filter:brightness(.42)}
  .glass button{all:unset;cursor:pointer;flex:1 1 0;min-width:0;max-width:112px;transition:translate .2s}
  .glass button:hover{translate:0 -7px}
  .door{position:absolute;right:clamp(8px,2vw,26px);top:-15px;padding:7px 12px 8px;background:var(--bg);color:var(--ink);border:2px solid currentColor;font-weight:900;font-stretch:84%;font-size:17px;line-height:1;text-transform:uppercase;rotate:3deg}
  .lot:not(.dark) .door{background:#ff4fa8;color:#24121f}
  .lot.low{min-height:0;padding-bottom:20px}.manage .low h1{font-size:min(calc(114vw/var(--long,9)),76px)}
  .box{position:relative;display:grid;place-items:center;aspect-ratio:2/3;overflow:hidden;background:#3a1f33;color:var(--ink)}
  .box img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover}
  .box b{padding:5px;font-size:12px;font-weight:800;line-height:1.05;overflow-wrap:anywhere;text-align:center}

  .board{display:flex;flex-wrap:wrap;align-items:stretch;margin:0 0 14px;background:var(--ink);color:var(--bg);padding:0 var(--pad)}
  .board>div{padding:12px 24px 12px 0;margin-right:24px;border-right:2px solid #0002;display:grid;align-content:center;gap:3px}
  .board dt{font-size:14px;font-weight:700;opacity:.75}
  .board dd{margin:0;font-weight:900;font-stretch:80%;font-size:31px;line-height:.95;white-space:nowrap}
  .time{min-width:122px}.xp{flex:1;border:0!important;min-width:110px;max-width:260px}
  .xp dd{display:flex;align-items:center;gap:9px}.xp i{flex:1;height:12px;background:linear-gradient(90deg,#ff4fa8 calc(var(--n)*100%),#0002 0)}
  .board small{opacity:.75}.board .red{color:#b3201a}
  .board .fnaction{margin:12px 0 12px auto;background:var(--bg);color:var(--hot);border-color:var(--bg)}
  .spend{all:unset;cursor:pointer;display:flex;align-items:center;gap:9px;margin:12px var(--pad) 0;padding:12px 15px;background:#ff4fa8;color:#24121f;font-weight:800;font-size:17px;width:fit-content}

  h2{width:fit-content;margin:0 0 12px;font-size:24px;line-height:1;text-transform:uppercase}
  .lone{margin:34px var(--pad) 13px}
  .wait{padding:22px var(--pad);margin:0;font-size:17px;max-width:60ch}
  section p{margin:0 0 12px;font-size:16px;line-height:1.45}

  .office{display:grid;grid-template-columns:minmax(230px,1fr) minmax(0,1.6fr) minmax(290px,1.15fr);gap:36px;padding:24px var(--pad) 0;align-items:start}
  .live ol{height:auto;overflow:hidden}
  .live li{display:grid;grid-template-columns:76px 1fr;gap:8px;padding:8px 0;border-top:1px solid var(--line);font-size:16px;font-weight:600;line-height:1.3;animation:enter .35s both}
  .live li small{color:var(--hot);opacity:1;line-height:1.5}
  @keyframes enter{from{opacity:0;translate:0 -9px}}
  .mail ul{display:grid;gap:10px}
  .mail li{display:grid;gap:4px;padding:14px 16px;background:var(--card)}
  .mail li p{margin:3px 0 0}
  .mail .ask{background:var(--ink);color:var(--bg)}
  .mail li div{display:flex;flex-wrap:wrap;gap:7px;margin-top:10px}
  .mail li button{all:unset;cursor:pointer;box-sizing:border-box;min-height:44px;display:flex;align-items:center;padding:7px 14px;background:var(--bg);color:var(--ink);font-size:16px;font-weight:700;line-height:1.2}
  .mail li button:hover:enabled{background:#ff4fa8;color:#24121f}.manage button:disabled{opacity:.42;cursor:default}
  .after{color:var(--hot);font-weight:700}
  .side{display:grid;gap:32px}
  .match{display:grid;grid-template-columns:1fr auto 1fr;align-items:end;gap:14px;padding:14px 16px;margin-bottom:12px;background:var(--hot);color:var(--bg)}
  .match span{display:grid;gap:2px;min-width:0}.match b{font-size:54px;font-weight:900;font-stretch:80%;line-height:.86}.match i{font:800 20px/1.5 var(--face)}.match span:last-child{text-align:right}
  .goals li{display:flex;justify-content:space-between;gap:12px;padding:10px 0;border-top:1px solid var(--line);font-size:16px;font-weight:600}.goals b{white-space:nowrap;color:var(--hot)}.goals .done{opacity:.55}.goals .done span{text-decoration:line-through}

  .sales{display:grid;gap:9px}
  .sales li,.stock li{display:grid;grid-template-columns:62px minmax(0,1fr) auto;gap:13px;align-items:center;background:var(--card);padding-right:12px}
  .sales .who{display:block;background:none;margin:-4px 0 6px;padding:0;font-size:15px;font-weight:700;color:var(--hot)}
  .sales li div,.stock li div{min-width:0;display:grid;gap:3px;padding:8px 0}
  .look{all:unset;cursor:pointer;position:relative;display:block;align-self:stretch}.look .box{height:100%;min-height:93px;aspect-ratio:auto}
  .wide{grid-template-columns:repeat(auto-fill,minmax(min(100%,340px),1fr));padding:0 var(--pad)!important}
  .want{display:flex;align-items:center;gap:8px}.want i{flex:1;max-width:130px;height:8px;background:linear-gradient(90deg,#ffffff24 var(--a),var(--hot) 0 var(--b),#ffffff24 0)}
  .buy{all:unset;cursor:pointer;box-sizing:border-box;min-width:62px;min-height:46px;display:grid;place-items:center;padding:0 12px;background:var(--hot);color:var(--bg);font-size:21px;font-weight:900;font-stretch:84%}
  .buy:hover:enabled{background:var(--ink)}.deal{background:#ff4fa8}
  .manage li em{font-style:normal;font-weight:800;font-size:15px;opacity:.7}

  .tools{display:flex;flex-wrap:wrap;align-items:center;gap:9px 14px;padding:20px var(--pad) 16px}
  .tools>b{font-size:25px;font-weight:900;font-stretch:82%}
  .tools select{min-height:46px;padding:0 12px;background:var(--bg);color:var(--ink);border:2px solid #ffffff4d;border-radius:0;font:700 16px/1 var(--face)}
  .find{display:flex;align-items:center;gap:9px;flex:1 1 230px;max-width:430px;min-height:46px;padding:0 0 0 12px;border:2px solid #ffffff4d}
  .find input{all:unset;flex:1;min-width:0;font-size:17px;height:46px}.find button{all:unset;cursor:pointer;display:grid;place-items:center;width:44px;height:44px}
  .find:focus-within{border-color:var(--hot)}
  .stock{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,370px),1fr));gap:10px;padding:0 var(--pad)!important}
  .stock .out .box{filter:grayscale(1) brightness(.6)}
  .look em{position:absolute;inset:auto 0 0;padding:4px 0 5px;background:#ff4fa8;color:#24121f;text-align:center;font-weight:900!important;font-size:14px!important;line-height:1;opacity:1!important;text-transform:uppercase}
  .stock dl{display:flex;gap:14px;margin:4px 0 5px}.stock dl div{padding:0;gap:0}.stock dt{font-size:12px;font-weight:700;opacity:.75}.stock dd{margin:0;font-weight:900;font-stretch:82%;font-size:18px;line-height:1.1}
  .tapewear{display:block;height:5px;background:#ffffff24}.tapewear i{display:block;height:100%;width:calc(var(--n)*100%);background:var(--ink)}
  .sell,.people button{all:unset;cursor:pointer;box-sizing:border-box;min-height:44px;display:grid;place-items:center;padding:0 11px;border:2px solid #ffffff4d;font-weight:800;font-size:15px;white-space:nowrap}
  .sell:hover:enabled,.people button:hover:enabled{border-color:var(--hot);color:var(--hot)}
  .more{margin:20px var(--pad)}
  .on{display:flex;flex-wrap:wrap;align-items:center;gap:10px 14px;padding:0 var(--pad) 16px}.on h2{margin:0}
  .starts{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,250px),1fr));gap:10px;padding:0 var(--pad)}
  .starts>*{all:unset;box-sizing:border-box;position:relative;cursor:pointer;display:grid;gap:10px;align-content:start;padding:0 0 13px;background:var(--card);min-width:0}
  .starts>*:hover{background:#ffffff1f}.starts strong{padding:0 13px}
  .starts .on{display:grid;background:var(--hot);color:var(--bg)}
  .starts input{position:absolute;opacity:0;inset:0;width:100%;height:100%;margin:0;cursor:pointer}.starts label:has(:focus-visible){outline:3px solid var(--ink)}
  .fan{display:grid;grid-template-columns:repeat(4,1fr);aspect-ratio:8/3;background:#3a1f33}.fan img{width:100%;height:100%;min-height:0;object-fit:cover;display:block}
  form{display:block;width:auto;border:0;background:none;color:inherit;padding:8px 0 0}form fieldset{border:0;margin:0;padding:0;min-width:0}
  form legend,.named span{display:block;padding:0 var(--pad);margin:20px 0 11px;font-size:20px;font-weight:800}
  .named{display:block}.named input{box-sizing:border-box;width:min(calc(100% - 2*var(--pad)),640px);margin:0 var(--pad);min-height:62px;padding:0 16px;background:var(--ink);color:var(--bg);border:0;border-radius:0;font:900 27px/1 var(--face);font-stretch:90%}
  .named input:focus-visible{outline:4px solid var(--hot)}
  .sure{position:sticky;bottom:0;z-index:3;padding:16px var(--pad) calc(16px + env(safe-area-inset-bottom));background:linear-gradient(transparent,var(--bg) 34%)}

  .two{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,340px),1fr));gap:32px;padding:24px var(--pad) 0}
  .price{display:flex;align-items:center;gap:7px;padding:6px 0;font-size:17px;font-weight:700}.price span{flex:1}.price b{min-width:46px;text-align:center;font-size:27px;font-weight:900;font-stretch:82%}
  .price button{all:unset;cursor:pointer;width:46px;height:46px;display:grid;place-items:center;background:var(--card);font-size:25px;font-weight:800}.price button:hover:enabled{background:var(--hot);color:var(--bg)}
  .extras,.skills,.people,.regulars{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(100%,340px),1fr));gap:10px;padding:0 var(--pad)!important}
  .extras li,.skills li{display:flex;align-items:center;gap:14px;background:var(--card);padding:14px 14px 14px 16px;min-height:52px}.extras li div,.skills li div{flex:1;display:grid;gap:3px}
  .extras .have{background:none;outline:1px solid var(--line);outline-offset:-1px}
  .skills li>b{font-size:46px;font-weight:900;font-stretch:80%;line-height:.85;color:var(--hot);min-width:32px}
  .people li{display:grid;gap:4px;background:var(--card);padding:15px 16px}.people li div{display:grid;grid-template-columns:repeat(3,1fr);gap:12px;margin:9px 0 10px}
  .stat{display:grid;grid-template-columns:1fr auto;align-items:end;gap:5px 8px}.stat b{font-size:25px;font-weight:900;font-stretch:80%;line-height:.9}.stat i{grid-column:1/-1;height:6px;background:linear-gradient(90deg,var(--hot) calc(var(--n)*100%),#ffffff24 0)}
  .people .hire{background:var(--hot);border-color:var(--hot);color:var(--bg)}.people .hire:hover:enabled{background:var(--ink);border-color:var(--ink);color:var(--bg)}
  .regulars li{position:relative;display:grid;gap:4px;background:var(--card);padding:13px 16px}.bond{height:6px;margin-top:6px;background:#ffffff24}.bond i{display:block;height:100%;width:calc(var(--n)*100%);background:#ff4fa8}
  .regulars em{position:absolute;right:14px;top:13px;color:#ff8cc4;opacity:1!important}

  .tables{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,430px),1fr));gap:40px;padding:24px var(--pad) 0}
  table{width:100%;border-collapse:collapse;margin-bottom:12px;font-size:16px;font-weight:600}
  thead th{font-size:13px;opacity:.75;font-weight:700}th,td{padding:11px 7px;text-align:right}tbody tr{border-top:1px solid var(--line)}th:nth-child(2),tbody th{text-align:left;font-weight:800}
  td:first-child{width:22px;font-weight:900;border-left:5px solid transparent}.up td:first-child{border-color:#4fd685}.down td:first-child{border-color:#ff6a5e}td:last-child{font-weight:900;font-size:20px;font-stretch:82%}
  .you{background:var(--hot);color:var(--bg)}
  .weeks li{display:grid;grid-template-columns:32px minmax(0,1fr) auto 62px;gap:12px;align-items:center;padding:9px 0;border-top:1px solid var(--line)}
  .weeks li>b{display:grid;place-items:center;width:32px;height:32px;color:#0f1a12;font-weight:900}.win{background:#4fd685}.loss{background:#ff6a5e}.draw{background:#cfc4b8}
  .weeks div{display:grid;gap:3px}.weeks i{height:5px;width:calc(var(--n)*100%);background:var(--hot)}.weeks .them{background:#ffffff59}
  .weeks span{font-weight:900;font-stretch:84%;font-size:19px}.weeks em{text-align:right;opacity:1!important}.weeks .red{color:#ff9a90}
  .brought{display:grid!important;grid-template-columns:repeat(auto-fill,minmax(78px,1fr));gap:10px}.brought .box{aspect-ratio:2/3}.brought b{display:block;padding:5px 0 6px!important;text-align:center;font-size:14px!important;font-weight:900;line-height:1;text-transform:capitalize!important;color:#120e18!important}.smash{background:#ff4f93!important}.hit{background:#4fd685!important}.steady{background:#cfc4b8!important}.flop{background:#8c93a8!important}
  .top{display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:10px 20px;padding:calc(14px + env(safe-area-inset-top)) var(--pad) 14px}.manage .top h1{margin:0;color:var(--hot);font:900 clamp(27px,5vw,46px)/.9 var(--face);font-stretch:112%;letter-spacing:-.04em;text-transform:uppercase}
  .manage .top .fnaction{flex:0 0 auto;min-height:46px;margin:0}
  .won{margin-top:28px}.cups li{padding:12px 15px;margin-bottom:7px;background:var(--hot);color:var(--bg);font-weight:800;font-size:17px}
  .oops button{all:unset;cursor:pointer;display:grid;place-items:center;width:44px;height:44px;margin:-10px -12px -10px 0}
  .oops{position:fixed;z-index:30;left:50%;translate:-50% 0;bottom:calc(86px + env(safe-area-inset-bottom));display:flex;align-items:center;gap:10px;box-sizing:border-box;width:max-content;max-width:calc(100vw - 28px);padding:13px 16px;background:#ff6a8a;color:#24121f;font-weight:800;font-size:16px;line-height:1.25}

  @media(max-width:1099px){.office{grid-template-columns:1fr 1fr}.side{grid-column:1/-1;grid-template-columns:repeat(auto-fit,minmax(280px,1fr))}.mail{grid-row:1;grid-column:2}}
  @media(max-width:699px){
    .office{grid-template-columns:minmax(0,1fr);gap:28px}.mail{grid-area:auto;order:-1}.mail li:not(.ask):nth-child(n+4){display:none}.live li:nth-child(n+8){display:none}
    .glass button:nth-of-type(n+6){display:none}
    .board{display:grid;grid-template-columns:repeat(3,auto);padding:4px var(--pad) 12px;gap:0 12px}.board>div{margin:0;padding:8px 0;border:0;min-width:0}.board dd{font-size:27px}.board dt{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
    .board.low :is(.xp,.rep){display:none}.board.low{grid-template-columns:repeat(3,auto)}
    .xp{grid-column:2/-1;max-width:none}.board .fnaction{grid-column:1/-1;margin:6px 0 0}
    .stock li{grid-template-columns:62px minmax(0,1fr)}.sell{grid-column:2;justify-self:start;margin:0 0 11px;min-height:40px}
    .starts{grid-template-columns:1fr 1fr;gap:8px}.starts strong{font-size:15px;padding:0 10px}
    th,td{padding:10px 4px}
  }
  @media(prefers-reduced-motion:reduce){.live li{animation:none}.glass button{transition:none}}
</style>
