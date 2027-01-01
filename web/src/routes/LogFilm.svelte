<script lang="ts">
  import {forYou,keyOf,type Rateable} from './foryou.svelte';
  import {localDate,reasons} from './taste';
  let {item,genres=[]}:{item:Rateable;genres?:number[]}=$props();
  let day=$state(localDate()),message=$state('');
  const reason=$derived(forYou.profile.reasons[keyOf(item)]?.reason||'');
  const count=$derived(forYou.profile.diary.filter(d=>keyOf(d.card)===keyOf(item)).length);
  async function log(){
    message='';
    if(await forYou.change(item,'log',day))message='Logged for '+day;
  }
</script>
<details>
  <summary>Film diary {count?'· '+count+' logged':''} &amp; feedback</summary>
  <div class="fields">
    <input aria-label="Viewing date" type="date" max={localDate()} bind:value={day}/>
    <button class="fnoutline" disabled={!day||forYou.saving} onclick={log}>Log viewing</button>
    <select aria-label="Recommendation feedback" value={reason} disabled={forYou.saving}
      onchange={e=>forYou.change({...item,genreIds:item.genreIds?.length?item.genreIds:genres},'reason',e.currentTarget.value)}>
      <option value="">No feedback</option>
      {#each Object.entries(reasons) as [key,label]}<option value={key}>{label}</option>{/each}
    </select>
  </div>
  <span role="status">{forYou.problem||message}</span>
</details>
<style>
  summary{display:flex;align-items:center;min-height:44px;font-weight:700;cursor:pointer}
  summary::after{content:' +';margin-left:.6rem}details[open] summary::after{content:' −'}
  .fields{display:flex;flex-wrap:wrap;gap:8px}input,select{background:var(--bg);color:inherit;border:1px solid #fff6;min-height:44px;padding:0 .6rem;font:600 15px var(--face);color-scheme:dark}
</style>
