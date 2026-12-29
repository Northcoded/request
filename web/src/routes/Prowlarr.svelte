<script lang="ts">
  import { onMount } from "svelte";
  import { appFetch } from "./session";
  import Folded from "./Folded.svelte";
  type Indexer = {id:number;name:string;state:"ready"|"failing"|"off";until:string|null;kind:string;uses:string[];by_id:boolean;approved:boolean;private:boolean;redirects:boolean};
  type Status = {configured:boolean;connected:boolean;message:string;version?:string;movies_ready?:boolean;indexers:Indexer[];health:{level:string;message:string}[]};
  type Result = {ok:boolean;title:string;message:string;indexers:{name:string;found:number;problem:string|null}[]};
  let status=$state<Status>(), error=$state(""), loading=$state(false);
  let kind=$state("movies"), testing=$state(false), result=$state<Result>(), testError=$state("");
  const kindOf=(i:Indexer)=>"ID "+i.id+" · "+i.kind+" · "+(i.uses.join(", ")||"No matching categories")+(i.by_id?" · searches by movie ID":"")+(i.approved?" · approved for movies":"");
  const notes=(i:Indexer)=>[...(i.private?["Private tracker. TorBox rarely has its releases cached, and Request won’t fetch its torrent files."]:[]),
    ...(i.redirects?["Redirect is on, so results without a hash can’t be used. Turn off Redirect for this indexer in Prowlarr."]:[])];
  // One that can't be used as it is needs someone, even when it answers.
  const failing=$derived(status?.indexers.filter(i=>i.state==="failing"||i.state==="ready"&&i.redirects)??[]);
  const folded=(state:Indexer["state"])=>(status?.indexers??[]).filter(i=>i.state===state&&!failing.includes(i)).map(i=>({name:i.name,about:[kindOf(i)+".",...notes(i)].join(" ")}));
  async function load() {
    if(loading) return;
    loading=true; error="";
    try {
      const r=await appFetch("/api/v1/prowlarr",{signal:AbortSignal.timeout(16000)});
      if(!r.ok) throw new Error();
      status=await r.json();
    } catch { error="Prowlarr status is unavailable. Try again."; }
    finally { loading=false; }
  }
  async function test() {
    if(testing) return;
    testing=true; testError=""; result=undefined;
    try {
      const r=await appFetch("/api/v1/prowlarr/test",{method:"POST",headers:{"Content-Type":"application/json"},
        body:JSON.stringify({kind}),signal:AbortSignal.timeout(60000)});
      if(r.status===429) throw new Error("Wait 10 seconds between tests.");
      if(!r.ok) throw new Error("The test search didn’t finish.");
      result=await r.json();
    } catch(e) { testError=e instanceof Error&&e.name==="Error"?e.message:"The test search didn’t finish."; }
    finally { testing=false; }
  }
  const later=(raw:string)=>{const d=new Date(raw);return isNaN(+d)?"":" Prowlarr tries again "+d.toLocaleString([],{dateStyle:"medium",timeStyle:"short"})+"."};
  onMount(load);
</script>
<section id="prowlarr" class="prowlarr" aria-busy={loading}>
  <div class="head">
    <h2>Prowlarr</h2>
    <button class="fnoutline" onclick={load} disabled={loading}>{loading?"Checking…":"Check again"}</button>
  </div>
  {#if error}<p role="alert">{error}</p>
  {:else if !status}<p>Checking Prowlarr…</p>
  {:else}
    <p role="status"><b class="state" class:ok={status.connected}>{status.connected?"Connected":status.configured?"Not connected":"Not set up"}</b>
      {status.connected?(status.version?"Version "+status.version:""):status.message}</p>
    {#each status.health as h}<p class="warn">{h.message}</p>{/each}
    {#if status.connected&&!status.movies_ready}<p>Movie search is off until you add approved indexer IDs to <code>MOVIE_INDEXERS</code>.</p>{/if}
    {#if status.indexers.length}
      {#if failing.length}<ul class="tiles">
        {#each failing as i (i.id)}
          <li class="tile">
            <em class="state bad">{i.state==="failing"?"Failing":"Check this"}</em>
            <strong>{i.name}</strong>
            <small>{kindOf(i)}</small>
            {#if i.state==="failing"}<small>Request skips it for now.{i.until?later(i.until):""}</small>{/if}
            {#each notes(i) as n}<small>{n}</small>{/each}
          </li>
        {/each}
      </ul>{/if}
      <Folded word={folded("ready").length+" ready"} tone="ok" rows={folded("ready")}/>
      <Folded word={folded("off").length+" off in Prowlarr"} rows={folded("off")}/>
    {:else if status.connected}<p>No indexers yet. Add one in Prowlarr.</p>{/if}
    {#if status.connected}
      <div class="test">
        <label>Test search <select bind:value={kind} disabled={testing}>
          <option value="movies">Movies</option><option value="tv">TV season</option><option value="audiobooks">Audiobooks</option>
        </select></label>
        <button class="fnoutline" onclick={test} disabled={testing}>{testing?"Searching…":"Run test"}</button>
      </div>
      <div aria-live="polite">
        {#if testError}<p class="warn">{testError}</p>{/if}
        {#if result}
          <p><strong>{result.title}</strong> · {result.message}</p>
          <ul>{#each result.indexers as r}<li><div><span>{r.name}</span><span>{r.problem?"Problem":r.found+" suitable"}</span></div>{#if r.problem}<small>{r.problem}</small>{/if}</li>{/each}</ul>
        {/if}
      </div>
    {/if}
  {/if}
</section>
<style>
  .prowlarr{margin:46px 0 0;min-width:0;overflow-wrap:anywhere}
  .head,.test,li div{display:flex;gap:.8rem;align-items:center;justify-content:space-between;flex-wrap:wrap}
  .test{justify-content:flex-start;margin-top:1rem}
  .head{align-items:flex-end;margin-bottom:12px}
  .head h2{margin:0!important}
  .head button{flex:none}
  ul{list-style:none;margin:.8rem 0;padding:0}
  li:not(.tile){padding:.7rem 0;border-top:1px solid color-mix(in srgb,currentColor 18%,transparent);max-width:860px}
  small{display:block;margin-top:.25rem}
  p>.state{display:inline-block;margin:0 8px 0 0}
  li div>span{background:#ffffff2e;color:inherit;font-weight:900;font-stretch:80%;font-size:15px;line-height:1;text-transform:uppercase;padding:5px 7px 6px}
  .warn{font-weight:650;text-decoration:underline;text-decoration-thickness:1px;text-underline-offset:3px}
  button{background:none;color:inherit;font-weight:700;border:2px solid currentColor;padding:.7rem 1rem;min-height:44px;cursor:pointer}
  button:hover:not(:disabled){background:#f6f3ec;border-color:#f6f3ec;color:#0d0a08}
  button:disabled{opacity:.55;cursor:default}
  select{min-height:44px;padding:.5rem;margin-left:.4rem}
</style>
