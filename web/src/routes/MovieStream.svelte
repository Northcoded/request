<script lang="ts">
  import { onMount } from "svelte";
  import { appFetch } from "./session";

  type Transfer = {id:number; title:string; media_type:string; state:string; remote_id:number|null};
  type Movie = {id:number; title:string; year:number; state:string};
  type Video = {id:number; name:string; size:number};
  const transfers = "debrid/transfers";
  const movies = "stream-poc/movies";
  let enabled = $state(false), busy = $state(false), error = $state(""), status = $state("");
  let recent = $state<Transfer[]>([]), published = $state<Movie[]>([]), files = $state<Video[]>([]);
  let title = $state(""), hash = $state(""), rights = $state(""), authorized = $state(false);
  let year = $state<number>(), selected = $state<number>(), transfer = $state<number>();

  async function request<T>(path:string, method="GET", data?:object):Promise<T> {
    const res = await appFetch("/api/v1/" + path, {
      method, signal:AbortSignal.timeout(45000),
      ...(data ? {headers:{"Content-Type":"application/json"},body:JSON.stringify(data)} : {})
    });
    if (!res.ok) {
      const messages:Record<number,string> = {
        409:"Already submitted or unavailable. Reload the lists before retrying.",
        422:"Check the title and year against the video filename. Minimum size is 10 MB.",
        429:"TorBox is busy. Wait before checking again.",
        503:"Check the server configuration and movie folder permissions."
      };
      throw new Error(messages[res.status] || "Request failed (HTTP " + res.status + "). Reload the lists to check progress.");
    }
    return res.status === 204 ? undefined as T : res.json();
  }
  async function run(action:()=>Promise<void>) {
    if (busy) return;
    busy=true; error=""; status="";
    try { await action(); }
    catch (e) { error=e instanceof Error ? e.message : "Could not reach Request."; }
    finally { busy=false; }
  }
  async function reload() {
    published=await request<Movie[]>(movies);
    recent=(await request<Transfer[]>(transfers)).filter(t=>t.media_type==="movie" && t.state!=="deleted");
  }
  let {seedTitle="",seedYear}: {seedTitle?:string;seedYear?:number}=$props();
  let expanded=$state(false);
  onMount(()=>{
    title=seedTitle; year=seedYear;
    expanded=!!title;
    void run(async()=>{
      enabled=(await request<{stream_poc:boolean}>("debrid/capabilities")).stream_poc;
      if(enabled) {
        if(seedTitle) requestAnimationFrame(()=>document.querySelector(".stream-test")?.scrollIntoView());
        await reload();
      }
    });
  });
  async function inspect(t:Transfer) {
    selected=undefined; files=[]; transfer=t.id; title=t.title;
    const data=await request<{transfer:Transfer;files:Video[]}>(transfers+"/"+t.id);
    if(data.transfer.state==="ready") {
      files=data.files.filter(f=>f.size>=10000000 && /\.(mp4|mkv|avi|ts|webm|m4v)$/i.test(f.name));
      status=files.length ? "Choose the full movie and verify the release year." : "No eligible video of at least 10 MB.";
    } else status="Transfer status is "+data.transfer.state+". Check again later.";
  }
  async function submit() {
    if(!authorized || !title.trim() || !rights.trim() || !/^[a-f0-9]{40}$/i.test(hash.trim())) return;
    const t=await request<Transfer>(transfers,"POST",{title:title.trim(),media_type:"movie",hash:hash.trim(),rights:rights.trim(),authorized});
    hash="";
    recent=[t,...recent];
    await inspect(t);
  }
  async function publish() {
    if(!authorized || !transfer || selected==null || !Number.isInteger(year)) return;
    const movie=await request<Movie>(movies,"POST",{transfer_id:transfer,file_id:selected,title:title.trim(),year,authorized});
    published=[movie,...published]; selected=undefined; files=[]; authorized=false;
    status="Stream created. Check the library after Jellyfin scans.";
  }
  async function check(m:Movie,refresh=false) {
    const row=await request<Movie>(movies+"/"+m.id+(refresh?"/refresh":""),refresh?"POST":"GET");
    published=published.map(item=>item.id===row.id?row:item);
    status=row.state==="available" ? "Found in Jellyfin. Open Movies to test playback." : "Library status is "+row.state+".";
  }
</script>

{#if enabled}
  <details class="stream-test" bind:open={expanded}>
    <summary>Jellyfin · Test a cached TorBox movie</summary>
    <p>Use a movie you have permission to stream. This adds the cached torrent to your TorBox account.</p>
    <fieldset disabled={busy}>
      <button type="button" onclick={()=>run(reload)}>Reload lists</button>
      {#each published as m (m.id)}
        <article>
          <strong>{m.title} ({m.year}) · {m.state}</strong>
          <button onclick={()=>run(()=>check(m))}>Check library</button>
          <button onclick={()=>run(()=>check(m,true))}>Rescan Jellyfin</button>
        </article>
      {:else}<small>No published movies yet.</small>{/each}
      {#each recent as t (t.id)}
        <article>
          <strong>{t.title} · #{t.id}</strong>
          {#if t.remote_id != null}
            <button onclick={()=>run(()=>inspect(t))}>Check files</button>
          {:else}<span>{t.state}</span>{/if}
        </article>
      {/each}
      <label>Movie title<input bind:value={title} maxlength="160" /></label>
      <label>Release year<input type="number" bind:value={year} min="1900" max="2100" /></label>
      <label><input type="checkbox" bind:checked={authorized} /> I have permission to stream this movie</label>
      {#if files.length}
        <label>Video file
          <select bind:value={selected}>
            <option value={undefined}>Select a video</option>
            {#each files as file}
              <option value={file.id}>{file.name} ({Math.round(file.size/1000000)} MB)</option>
            {/each}
          </select>
        </label>
        <button disabled={!authorized || !title.trim() || selected==null || !year || !Number.isInteger(year) || year<1900 || year>2100} onclick={()=>run(publish)}>Add to Jellyfin</button>
        <button onclick={()=>{files=[];selected=undefined;authorized=false;status="";}}>Clear selection</button>
      {:else}
        <label>Torrent info hash<input bind:value={hash} placeholder="40 hexadecimal characters" autocomplete="off" /></label>
        <label>Permission details<input bind:value={rights} maxlength="500" placeholder="For example, my own film" /></label>
        <button disabled={!authorized || !title.trim() || !rights.trim() || !/^[a-f0-9]{40}$/i.test(hash.trim())} onclick={()=>run(submit)}>Add cached torrent to TorBox</button>
      {/if}
    </fieldset>
    <span role="status">{busy?"Checking…":status}</span>
    {#if error}<p role="alert">{error}</p>{/if}
  </details>
{/if}

<style>
  .stream-test {margin:0 0 10px;overflow-wrap:anywhere;min-width:0}
  .stream-test[open] {background:#ffffff0b;padding-bottom:18px}
  .stream-test>:global(:not(summary)) {margin-inline:16px}
  fieldset {display:grid;gap:14px;justify-items:start;min-width:0;grid-template-columns:minmax(0,1fr);border:0;padding:4px 0 14px}
  article {display:flex;flex-wrap:wrap;align-items:center;gap:10px}
  strong {min-width:0}
  label {width:min(100%,460px)}
  label:has([type=checkbox]) {display:flex;gap:10px;align-items:center;min-height:44px}
  [type=checkbox] {flex:none;width:20px;height:20px;accent-color:var(--accent)}
  input:not([type=checkbox]),select {display:block;margin-top:6px;padding:10px 12px;min-height:46px;width:100%;box-sizing:border-box;min-width:0;background:none;color:inherit;border:2px solid #ffffff4d;font:inherit}
  option {color:#15100c;background:#f6f3ec}
  button {background:none;color:inherit;border:2px solid currentColor;padding:0 18px;min-height:46px;font:inherit;font-weight:700;cursor:pointer}
  button:hover:not(:disabled) {background:#ffffff26}
  button:disabled {opacity:.55;cursor:default}
</style>
