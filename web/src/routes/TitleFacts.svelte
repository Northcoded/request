<script lang="ts">
  // What the paper ticket used to say, on the first screen.
  import { runtime, type Info, type Scores } from './titles';
  let {kind,info,scores,look='strip'}:{kind:string;info?:Info;scores?:Scores;look?:string}=$props();
  const facts=$derived(info?.facts);
  const day=(d:string|null|undefined)=>d?new Date(d+'T12:00:00').toLocaleDateString('en-CA',{year:'numeric',month:'short',day:'numeric'}):'';
  const money=(n:number|null|undefined)=>n?new Intl.NumberFormat('en-US',{style:'currency',currency:'USD',notation:'compact',maximumFractionDigits:1}).format(n):'';
  const people=(job:string)=>(info?.crew??[]).filter(c=>c.jobs.split(', ').includes(job)).map(c=>c.name).slice(0,2).join(' & ');
  const maker=$derived((info?.makers??[]).slice(0,2).join(' & '));
  const took=$derived(money(facts?.takings)||(kind==='movie'&&scores?.box_office?scores.box_office:''));
  const credits=$derived([
    [kind==='tv'?'Created by':'Directed by',maker],['Written by',people('Writer')],['Music by',people('Music')],['Photographed by',people('Cinematography')],
  ].filter(r=>r[1]) as string[][]);
  const rows=$derived([
    [kind==='tv'?'Created by':'Directed by',maker],
    [facts?.ended?'Ran':'Opened',facts?.ended?day(facts.released).slice(-4)+' to '+day(facts.ended).slice(-4):day(facts?.released)],
    [kind==='tv'?'On':'Studio',(kind==='tv'&&facts?.network)||facts?.studio||''],
    ['Cost',money(facts?.budget)],['Took in',took],
    ['From',facts?.country??''],
  ].filter(r=>r[1]) as string[][]);
</script>
{#if look==='bill'}
  <div class="bill" aria-label="Details" role="group">
    <p>{#each credits as [job,name] (job)}<span><small>{job}</small> {name}</span> {/each}</p>
    <p class="fine">{rows.filter(r=>!/by$/.test(r[0])).map(r=>r[0]==='Opened'?r[1]:r[0]==='Cost'?'Made for '+r[1]:r[0]==='Took in'?'took in '+r[1]:r[1]).join('  ·  ')}</p>
    {#if scores?.awards}<p class="fine won">{scores.awards}</p>{/if}
  </div>
{:else}
  <dl class={look} aria-label="Details">
    {#each rows as [name,value] (name)}<div><dt>{name}</dt><dd>{value}</dd></div>{/each}
    {#if scores?.awards}<div class="won"><dt>Awards</dt><dd>{scores.awards}</dd></div>{/if}
  </dl>
{/if}
<style>
  dl,dd,dt{margin:0}
  dt{font-size:13px;opacity:.68;line-height:1.4}
  dd{font-weight:600;font-size:15px;line-height:1.35;text-wrap:balance}
  .strip{align-self:stretch;margin:auto var(--pad) 0;display:grid;grid-auto-flow:column;grid-auto-columns:auto;justify-content:space-between;gap:12px 28px;padding:16px 0 20px;border-top:1px solid #ffffff26}
  .strip .won{max-width:230px}
  .card{position:absolute;right:var(--pad);bottom:34px;width:min(330px,24vw);padding:6px 20px;border-radius:16px;background:rgba(var(--tone),.62);backdrop-filter:blur(22px) saturate(1.3);border:1px solid #ffffff1c}
  .card div{display:grid;grid-template-columns:92px 1fr;gap:12px;padding:10px 0;border-top:1px solid #ffffff17}
  .card div:first-child{border:0}
  .card dd{font-size:14.5px}
  .bill{align-self:stretch;margin-top:auto;padding:0 var(--pad) 22px;text-align:center}
  .bill p{margin:0 auto;max-width:1150px!important;font:400 clamp(23px,1.85vw,33px)/1.16 'League Gothic','DM Sans',sans-serif;text-transform:uppercase;letter-spacing:.02em;opacity:.93;text-wrap:balance}
  .bill span{white-space:nowrap;margin:0 .32em}
  .bill small{all:unset;font-size:.62em;vertical-align:.12em;opacity:.8}
  .bill .fine{font:500 14px/1.5 'DM Sans',sans-serif;text-transform:none;letter-spacing:0;margin-top:9px;opacity:.85}
  @media(max-width:760px){
    .strip,.card{position:static;width:auto;display:grid;grid-auto-flow:row;grid-template-columns:1fr 1fr;gap:14px 18px;margin:0 var(--pad) 26px;padding:16px 0 0;border:0;border-top:1px solid #ffffff26;border-radius:0;background:none;backdrop-filter:none}
    .card div{display:block;padding:0;border:0}
    .won{grid-column:1/-1;max-width:none!important}
    .bill{position:static;text-align:left;padding:0 var(--pad) 26px}
    .bill p{font-size:23px;margin-left:0}.bill span{white-space:normal;margin:0 .5em 0 0}
  }
</style>
