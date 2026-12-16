<script lang="ts">
  import { onMount } from "svelte";
  import { X } from "lucide-svelte";
  import Soulseek, {type Folder} from "./Soulseek.svelte";

  let {title, author, direct, torrent, search, select, close, size}: {
    title:string; author:string; direct:boolean; torrent:boolean;
    search:(query:string)=>Promise<Folder[]>;
    select:(folder:Folder)=>Promise<void>;
    close:()=>void; size:(bytes:number)=>string;
  }=$props();

  let drawer:HTMLDialogElement;
  const clean=(s:string)=>s.replace(/[^\p{L}\p{N}]+/gu," ").trim().slice(0,120);
  const full=$derived(clean(title+" "+author));
  const short=$derived(clean(title));
  let query=$state(""), loading=$state(false), saving=$state(false);
  let results=$state<Folder[]>([]), issue=$state(""), searched=$state("");
  let m4b=$state(false), free=$state(false);
  let closed=false;
  const single=(f:Folder)=>f.files.length===1 && /\.m4b$/i.test(f.files[0]);
  const filtered=$derived(results.filter(f=>(!m4b || f.files.some(n=>/\.m4b$/i.test(n))) &&
    (!free || f.free===true)).sort((a,b)=>Number(b.likely)-Number(a.likely) ||
      Number(single(b))-Number(single(a)) || Number(b.free===true)-Number(a.free===true)));

  async function run(text:string, broaden=false) {
    if (loading || saving || text.trim().length<2) return;
    loading=true;
    issue="";
    results=[];
    searched="";
    query=text.trim();
    m4b=free=false;
    try {
      const first=await search(query);
      if (closed) return;
      results=first;
      searched=query;
      if (broaden && !first.some(f=>f.likely) && query!==full) {
        query=full;
        const next=await search(query);
        if (closed) return;
        results=[...new Map([...first,...next].map(f=>[f.id,f])).values()];
        searched=full;
      }
    } catch(e) {
      issue=e instanceof Error ? e.message : "Soulseek search failed. Try again.";
    } finally {loading=false;}
  }
  async function save(folder:Folder) {
    if(saving || loading) return;
    saving=true;
    issue="";
    try {await select(folder);}
    catch(e) {issue=e instanceof Error ? e.message : "Couldn’t start this download.";}
    finally {saving=false;}
  }
  onMount(()=>{
    drawer.showModal();
    void run(full.length<=110 && !/\baudiobook\b/i.test(full) ? full+" audiobook" : full,true);
    return ()=>{closed=true;drawer.close();};
  });
</script>

<dialog bind:this={drawer} aria-label="Search Soulseek" oncancel={e=>{e.preventDefault(); if(!saving)close();}}>
  <button class="close" aria-label="Close Soulseek search" disabled={saving} onclick={close}><X size={20}/></button>
  <h2>Search Soulseek</h2>
  <p>{title}{author ? " · "+author : ""}</p>
  {#if torrent}<small>Searching leaves the torrent alone. You can review a recording before switching.</small>{/if}
  <div class="query" role="search">
    <input aria-label="Soulseek search terms" bind:value={query} disabled={loading || saving} maxlength="120"
      onkeydown={e=>{if(e.key==="Enter" && !e.isComposing)void run(query);}}/>
    <button class="primary" disabled={loading || saving || query.trim().length<2} onclick={()=>run(query)}>Search</button>
  </div>
  <div class="choices">
    {#if author && short!==full}
      <button class="soft" disabled={loading || saving || short.length<2} onclick={()=>run(short)}>Title only</button>
      <button class="soft" disabled={loading || saving} onclick={()=>run(full)}>Title + author</button>
    {/if}
    {#if results.length}
      <label><input type="checkbox" bind:checked={m4b}/> M4B only</label>
      <label><input type="checkbox" bind:checked={free}/> Available now</label>
    {/if}
  </div>
  {#if issue}<p role="alert">{issue}</p>{/if}
  {#if loading}<p role="status">{searched ? "Trying without “audiobook”…" : "Looking for recordings…"}</p>
  {:else if searched}
    {#if results.length && !filtered.length}
      <p role="status">No recordings match these filters.</p>
      <button class="soft" onclick={()=>{m4b=false;free=false;}}>Clear filters</button>
    {:else}
      {#key searched}<Soulseek folders={filtered} {direct} busy={saving} {save} {size} notice="" compact/>{/key}
    {/if}
  {/if}
  {#if saving}<p role="status">Checking the transfer and queuing your recording…</p>{/if}
</dialog>

<style>
  dialog {width:min(100vw,760px);padding:clamp(16px,4vw,32px)}
  h2 {padding-right:48px;margin:0}
  .query,.choices,label {display:flex;align-items:center;gap:10px}
  .query {margin:20px 0 8px}
  .query input {min-width:0;flex:1;padding:10px 12px;height:46px;background:var(--panel);border:1px solid var(--line);border-radius:8px;color:inherit}
  .choices {flex-wrap:wrap;gap:6px 14px;margin-bottom:18px}
  .choices label {min-height:44px;font-size:14px}
  button {margin:0}
  [role="alert"],[role="status"] {position:sticky;top:0;background:var(--panel);padding:12px 0;color:var(--accent);z-index:1}
</style>
