<script lang="ts">
import { Aperture, Compass, Film, Tv, Headphones, Music2, ArrowUpRight, Search, Settings } from 'lucide-svelte';
import { onMount } from 'svelte';
import '../app.css';
const sections = [{name:'Movies',icon:Film,desc:'Stories worth watching'},{name:'Series',icon:Tv,desc:'Your next obsession'},{name:'Audiobooks',icon:Headphones,desc:'Get lost in a story'},{name:'Music',icon:Music2,desc:'Find your next favourite'}];
type Book = {key:string;title:string;author_name:string[];first_publish_year:number|null;cover_i:number|null};
type AudioBook = {id:string;title:string;language:string;totaltime:string;authors:{first_name:string;last_name:string}[]};
type BayResult = {title:string;url:string;cover:string|null;details:string|null};
let bayResults = $state<BayResult[]>([]);
let audio = $state<AudioBook[]>([]);
let mode = $state<'books'|'audio'|'bay'>('books');
function changeMode(next:'books'|'audio'|'bay') { generation++; mode=next; loading=false; searched=false; error=''; books=[]; audio=[]; bayResults=[]; }
let books = $state<Book[]>([]);
let preview = $state<Book|null>(null);
let requestMessages = $state<Record<string,string>>({});
let requestBusy = $state(false);
let requests = $state<{id:number;title:string;external_id:string;state:string}[]>([]);
let queueError = $state('');
type Activity = {job_id:number;request_id:number;title:string;provider:string;state:string;updated_at:number;attempt:number};
let activity = $state<Activity[]>([]);
let activityFilter = $state('all');
let activityBusy = $state(false);
let history = $state<Record<number,{state:string;created_at:number}[]>>({});
let historyError = $state('');
const terminal = ['completed','failed','cancelled'];
let visibleActivity = $derived(activity.filter(a=>activityFilter==='all'||(activityFilter==='active'?!terminal.includes(a.state):activityFilter==='history'?terminal.includes(a.state):a.state==='transferring')));
async function loadActivity(){
 if(activityBusy)return;
 activityBusy=true;
 try{
 const r=await fetch('/api/v1/activity',{signal:AbortSignal.timeout(5000)});
 if(!r.ok)throw new Error(r.status===403?'LAN queue disabled by administrator':'Activity unavailable');
 activity=await r.json();queueError='';
 }catch(e){queueError=e instanceof Error?e.message:'Activity unavailable'}
 finally{activityBusy=false}
}
async function loadHistory(id:number){
 historyError='';
 try{
 const r=await fetch('/api/v1/activity/'+id+'/history',{signal:AbortSignal.timeout(5000)});
 if(!r.ok)throw new Error('History unavailable');
 history[id]=await r.json();
 }catch(e){historyError=e instanceof Error?e.message:'History unavailable'}
}
$effect(()=>{
 if(selected!=='Requests')return;
 void loadActivity();
 const timer=setInterval(()=>void loadActivity(),3000);
 return ()=>clearInterval(timer);
});
async function cancelRequest(id:number){
 try{
 const r=await fetch('/api/v1/requests/'+id+'/cancel',{method:'POST',signal:AbortSignal.timeout(5000)});
 if(!r.ok)throw new Error('Unable to cancel request');
 await loadActivity();
 }catch(e){queueError=e instanceof Error?e.message:'Cancellation failed'}
}
async function loadQueue(){
 queueError='';
 try{
 const r=await fetch('/api/v1/requests',{signal:AbortSignal.timeout(5000)});
 if(!r.ok)throw new Error(r.status===403?'LAN queue disabled by administrator':'Queue unavailable');
 requests=await r.json();
 }catch(e){queueError=e instanceof Error?e.message:'Queue unavailable'}
}
async function requestBook(book:Book){
 requestBusy=true;
 try{
 const r=await fetch('/api/v1/requests',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({key:book.key,title:book.title}),signal:AbortSignal.timeout(5000)});
 if(!r.ok)throw new Error(r.status===403?'LAN queue disabled by administrator':'Request failed');
 requestMessages[book.key]='Saved to request queue · Downloads disabled';
 }catch(e){requestMessages[book.key]=e instanceof Error?e.message:'Request failed'}
 finally{requestBusy=false}
}
let ownership = $state<Record<string,{state:string;count?:number;links?:{item_id:string;url:string}[]}>>({});
async function checkOwnership(book:Book){
 if(ownership[book.key]?.state==='checking' || ownership[book.key]?.state==='found')return;
 if(!book.author_name.length){ownership[book.key]={state:'Author unavailable'};return}
 ownership[book.key]={state:'checking'};
 try{
 const params=new URLSearchParams({title:book.title,author:book.author_name.join(', ')});
 const response=await fetch('/api/v1/library/matches?'+params,{signal:AbortSignal.timeout(20000)});
 if(!response.ok)throw new Error('Library check unavailable');
 const matches=await response.json();
 if(!Array.isArray(matches))throw new Error('Unexpected library response');
 ownership[book.key]={state:matches.length?'found':'No exact match found',count:matches.length,links:matches};
 }catch{ownership[book.key]={state:'Library check unavailable'}}
}
let dialog: HTMLDialogElement;
let summaries = $state<Record<string,{text:string|null,error?:string}>>({});
const pending = new Set<string>();
let hoverTimer: ReturnType<typeof setTimeout>;
let hovered = $state('');
async function loadSummary(book:Book) {
  if(summaries[book.key] && !summaries[book.key].error || pending.has(book.key)) return;
  const id = book.key.match(/^\/works\/(OL[0-9]+W)$/)?.[1];
  if(!id) { summaries[book.key]={text:null}; return; }
  pending.add(book.key); delete summaries[book.key];
  try {
    const response = await fetch('/api/v1/books/'+id,{signal:AbortSignal.timeout(15000)});
    if(!response.ok) throw new Error(await response.text());
    const data = await response.json();
    summaries[book.key]={text:data.description};
  } catch(e) { summaries[book.key]={text:null,error:e instanceof Error?e.message:'Description unavailable'}; }
  finally { pending.delete(book.key); }
}
function startHover(book:Book,event:PointerEvent) {
  if(event.pointerType!=='mouse') return;
  clearTimeout(hoverTimer);
  hoverTimer=setTimeout(()=>{hovered=book.key;void loadSummary(book)},600);
}
function endHover(){clearTimeout(hoverTimer);hovered=''}
function openPreview(book:Book){endHover();preview=book;dialog.showModal();void loadSummary(book);void checkOwnership(book)}

let loading = $state(false);
let searched = $state(false);
let error = $state('');
let bookQuery = $state('');
let generation = 0;
async function searchBooks(event: SubmitEvent) {
  event.preventDefault();
  const id = ++generation;
  loading = true; searched = true; error = ''; books = []; audio = []; bayResults = [];
  try {
    const response = await fetch((mode==='audio'?'/api/v1/audiobooks/public-domain?q=':mode==='bay'?'/api/v1/audiobooks/audiobookbay?q=':'/api/v1/books/search?q=')+encodeURIComponent(bookQuery.trim()), {signal:AbortSignal.timeout(15000)});
    if (!response.ok) throw new Error(await response.text());
    const results = await response.json();
    if(id===generation) { if(mode==='audio') audio=results as AudioBook[]; else if(mode==='bay') bayResults=results as BayResult[]; else books=results as Book[]; }
  } catch(e) { if(id===generation) error=e instanceof Error ? e.message : 'Search failed'; }
  finally { if(id===generation) loading=false; }
}
type Integration = {name:string;setting:string;configured:boolean};
type Provider = {name:string;discovery:boolean;acquisition:boolean};
let integrations = $state<Integration[]>([]);
let providers = $state<Provider[]>([]);
let settingsError = $state('');
let libraryStatus = $state('');
let libraryTesting = $state(false);
async function checkLibrary(){
 libraryTesting=true;libraryStatus='';
 try {
 const response=await fetch('/api/v1/library/status',{signal:AbortSignal.timeout(8000)});
 if(!response.ok)throw new Error('Library check unavailable');
 const result=await response.json();
 libraryStatus=result.authenticated ? result.message+' · '+result.library_count+' accessible libraries' : result.message;
 }catch(e){libraryStatus=e instanceof Error?e.message:'Library check failed'}
 finally{libraryTesting=false}
}
let testResults = $state<Record<string,string>>({});
let testing = $state<Record<string,boolean>>({});
const testable = ['REQUEST_ABS_URL','REQUEST_OLLAMA_URL','REQUEST_OIDC_ISSUER'];
async function testConnection(setting:string){
 testing[setting]=true;
 try{
 const response=await fetch('/api/v1/integrations/'+setting+'/test',{method:'POST',signal:AbortSignal.timeout(8000)});
 if(!response.ok)throw new Error('Test unavailable or invalid configuration');
 const result=await response.json();
 testResults[setting]=result.message;
 }catch(e){testResults[setting]=e instanceof Error?e.message:'Connection failed'}
 finally{testing[setting]=false}
}
let engines = $state<{name:string;configured:boolean;reachable:boolean;message:string}[]>([]);
let enginesError = $state('');
async function loadEngines(){
 try{const r=await fetch('/api/v1/engines',{signal:AbortSignal.timeout(8000)});if(!r.ok)throw new Error('Engine check failed');engines=await r.json();enginesError=''}catch{enginesError='Engine check unavailable'}
}
let settingsLoading = $state(false);
async function loadSettings(){
 settingsLoading=true;settingsError='';
 try {
 const responses=await Promise.all(['/api/v1/integrations','/api/v1/providers'].map(url=>fetch(url,{signal:AbortSignal.timeout(5000)})));
 if(responses.some(r=>!r.ok))throw new Error('Unable to load integrations');
 [integrations,providers]=await Promise.all(responses.map(r=>r.json()));
 }catch(e){settingsError=e instanceof Error?e.message:'Unable to load integrations'}
 finally{settingsLoading=false}
}
let selected = $state('Discover');
let query = $state('');
let status = $state('Checking API');
let filtered = $derived(sections.filter(s=>s.name.toLowerCase().includes(query.toLowerCase())));
onMount(async()=>{try{const r=await fetch('/api/v1/health',{signal:AbortSignal.timeout(5000)});status=r.ok?'API online':'API unavailable'}catch{status='API unavailable'}});
function navigate(name:string){selected=name;query='';if(name==='Settings'){void loadSettings();void loadEngines();}}
</script>
<svelte:head><title>Request — Discover something great</title></svelte:head>
<div class="shell"><aside><button class="brand" onclick={()=>navigate('Discover')}><Aperture/> request<span>.</span></button><nav aria-label="Media"><button class:active={selected==='Discover'} onclick={()=>navigate('Discover')}><Compass size={19}/> Discover</button>{#each sections as s}<button class:active={selected===s.name} onclick={()=>navigate(s.name)}><s.icon size={19}/>{s.name}</button>{/each}<button class:active={selected==='Settings'} onclick={()=>navigate('Settings')}><Settings size={19}/> Integrations</button><button class:active={selected==='Requests'} onclick={()=>navigate('Requests')}>Activity</button></nav><small>{status} · Foundation preview</small></aside>
<main><header><label><Search size={18}/><input aria-label="Filter media sections" placeholder="Find a media section" bind:value={query} oninput={()=>selected='Discover'}/></label><span class="tag">PREVIEW</span></header>
{#if selected==='Discover'}
{#if !query}<section class="hero"><div class="eyebrow">YOUR MEDIA. REIMAGINED.</div><h1>Your next<br/><em>obsession.</em></h1><p>Movies, series, audiobooks and music.<br/>One beautifully connected place.</p><button class="primary" onclick={()=>navigate('Audiobooks')}>Explore audiobooks <ArrowUpRight size={18}/></button></section>{/if}
<h2>{query?'Matching sections':'Explore your world'}</h2><div class="grid">{#each filtered as s}<button class="card" onclick={()=>navigate(s.name)}><div class="art"><s.icon size={52} strokeWidth={1.2}/></div><strong>{s.name}</strong><small>{s.desc}</small></button>{:else}<p>No matching sections.</p>{/each}</div>
{:else if selected==='Requests'}
<section class="settings-head"><div class="eyebrow">YOUR MEDIA PIPELINE</div><h1>Activity</h1><p>Live request and acquisition history. Download workers are not connected yet.</p><button class="primary" onclick={loadActivity} disabled={activityBusy}>Refresh</button></section>
<div class="integration-grid"><article class="integration-card"><strong>{activity.filter(a=>!terminal.includes(a.state)).length}</strong><small>Active jobs</small></article><article class="integration-card"><strong>{activity.filter(a=>a.state==='transferring').length}</strong><small>Downloading</small></article><article class="integration-card"><strong>{activity.filter(a=>a.state==='completed').length}</strong><small>Completed</small></article></div>
<div class="book-search">{#each ['all','active','downloading','history'] as filter}<button class="primary" aria-pressed={activityFilter===filter} onclick={()=>activityFilter=filter}>{filter}</button>{/each}</div>
{#if queueError}<p role="alert">{queueError}</p>{:else if !visibleActivity.length}<p>No matching activity.</p>{:else}<div class="integration-grid">{#each visibleActivity as item (item.job_id)}<article class="integration-card"><strong>{item.title}</strong><small>{item.provider} · {item.state.replaceAll('_',' ')}</small><small>{new Date(item.updated_at*1000).toLocaleString()}</small>{#if item.state==='requested'}<small>Awaiting acquisition worker</small><button class="preview-link" onclick={()=>cancelRequest(item.request_id)}>Cancel request</button>{/if}<button class="preview-link" onclick={()=>loadHistory(item.job_id)}>View history</button>{#each history[item.job_id] || [] as event}<small>{event.state} · {new Date(event.created_at*1000).toLocaleString()}</small>{/each}</article>{/each}</div>{/if}{#if historyError}<p role="alert">{historyError}</p>{/if}
{:else if selected==='Settings'}
<section class="settings-head"><div class="eyebrow">YOUR SERVER</div><h1>Integrations</h1><p>Manage your media ecosystem. Configuration status is not a connectivity test.</p><button class="primary" onclick={loadSettings} disabled={settingsLoading}>Refresh status</button></section>
{#if settingsError}<p role="alert">{settingsError}</p>{:else if settingsLoading}<p>Loading integrations…</p>{:else}
<h2>Catalog providers</h2><div class="integration-grid">{#each providers as provider}<article class="integration-card"><strong>{provider.name}</strong><small>{provider.discovery?'Discovery available':'Discovery pending'}</small><small>{provider.acquisition?'Acquisition available':'Acquisition disabled'}</small></article>{/each}</div>
<h2>Acquisition engines</h2><button class="primary" onclick={loadEngines}>Check engines</button>{#if enginesError}<p role="alert">{enginesError}</p>{/if}<div class="integration-grid">{#each engines as engine}<article class="integration-card"><strong>{engine.name}</strong><small>{engine.message}</small></article>{/each}</div><h2>Server connections</h2><div class="integration-grid">{#each integrations as integration}<article class="integration-card"><strong>{integration.name}</strong><small>{integration.configured?'Configured · untested':'Not configured'}</small><code>{integration.setting}</code>{#if integration.setting==='REQUEST_ABS_URL'}<button class="primary" disabled={libraryTesting || !integration.configured} onclick={checkLibrary}>{libraryTesting?'Checking…':'Verify library access'}</button>{#if libraryStatus}<small aria-live="polite">{libraryStatus}</small>{/if}{/if}{#if testable.includes(integration.setting)}<button class="primary" disabled={!integration.configured || testing[integration.setting]} onclick={()=>testConnection(integration.setting)}>{testing[integration.setting]?'Testing…':'Test connection'}</button>{#if testResults[integration.setting]}<small aria-live="polite">{testResults[integration.setting]}</small>{/if}{:else}<small>Connection adapter pending</small>{/if}</article>{/each}</div>{/if}
{:else if selected==='Audiobooks'}
<section class="hero book-hero"><div class="eyebrow">THE LISTENING ROOM</div><h1>Find your next<br/><em>great story.</em></h1><p>Discover books, public-domain recordings and optional external audiobook listings. Choose a catalog below.</p>
<div class="book-search" aria-label="Catalog"><button class="primary" aria-pressed={mode==='books'} onclick={()=>changeMode('books')}>Books · Open Library</button><button class="primary" aria-pressed={mode==='audio'} onclick={()=>changeMode('audio')}>Audiobooks · LibriVox</button><button class="primary" aria-pressed={mode==='bay'} onclick={()=>changeMode('bay')}>AudiobookBay · Listings</button></div>
<form class="book-search" onsubmit={searchBooks}><label><Search size={18}/><input aria-label="Book title or author" placeholder={mode==='audio'?'Search audiobook title':'Search title or author'} bind:value={bookQuery} required minlength={2} maxlength={120}/></label><button class="primary" disabled={loading || bookQuery.trim().length<2}>Search</button></form></section>
<div aria-live="polite">{#if loading}<p>Searching catalog…</p>{:else if error}<p role="alert">{error}</p>{:else if mode==='bay' && bayResults.length}
<h2>AudiobookBay listings · {bayResults.length} results</h2>
<div class="book-grid">{#each bayResults as item (item.url)}
<article class="book-card">{#if item.cover}<img src={item.cover} alt="" loading="lazy" referrerpolicy="no-referrer"/>{:else}<div class="book-fallback"><Headphones size={38}/></div>{/if}
<strong>{item.title}</strong>{#if item.details}<small>{item.details}</small>{/if}
<a href={item.url} target="_blank" rel="noopener noreferrer">View listing on source ↗</a></article>
{/each}</div>
<p class="credit">External search listings. Availability, rights and audiobook editions are not verified. No downloads are started by Request.</p>
{:else if mode==='audio' && audio.length}<h2>Public-domain recordings · {audio.length} results</h2><div class="book-grid">{#each audio as item (item.id)}<article class="book-card"><div class="book-fallback"><Headphones size={38}/></div><strong>{item.title}</strong><small>{item.authors.map(a=>[a.first_name,a.last_name].filter(Boolean).join(' ')).join(', ') || 'Unknown author'}</small><small>{item.language} · {item.totaltime || 'Duration unknown'}</small><a href={'https://librivox.org/search?title='+encodeURIComponent(item.title)} target="_blank" rel="noreferrer">Find recording on LibriVox ↗</a></article>{/each}</div><p class="credit">Recordings listed by LibriVox. Verify public-domain status in your country before downloading.</p>{:else if searched && mode==='bay'}<p>No matching AudiobookBay listings or the source returned an empty page.</p>{:else if searched && mode==='audio'}<p>No matching LibriVox recordings.</p>{:else if searched && !books.length}<p>No matching books. Try another title or author.</p>{:else if books.length}<h2>Book discovery · {books.length} results</h2><div class="book-grid">{#each books as book (book.key)}<article class="book-card"><button class="cover-button" aria-label={"Preview "+book.title} onpointerenter={(event)=>startHover(book,event)} onpointerleave={endHover} onclick={()=>openPreview(book)}>{#if book.cover_i}<img src={'https://covers.openlibrary.org/b/id/'+book.cover_i+'-M.jpg'} alt="" loading="lazy" referrerpolicy="no-referrer"/>{:else}<div class="book-fallback"><Headphones size={38}/></div>{/if}{#if hovered===book.key}<span class="hover-summary">{summaries[book.key]?.error || summaries[book.key]?.text || (summaries[book.key] ? "No synopsis available" : "Loading synopsis…")}</span>{/if}</button><strong>{book.title}</strong><small>{book.author_name.join(', ') || 'Unknown author'}{book.first_publish_year ? ' · '+book.first_publish_year : ''}</small>{#if ownership[book.key]?.state==='found'}<small>✓ In your library</small>{/if}<button class="preview-link" onclick={()=>openPreview(book)}>Quick preview ↗</button></article>{/each}</div><p class="credit">Metadata and covers from <a href="https://openlibrary.org" target="_blank" rel="noreferrer">Open Library</a>. Book results are not confirmed audiobook editions.</p>{/if}</div>
{:else}<section class="hero"><div class="eyebrow">COMING IN A FUTURE MILESTONE</div><h1>{selected}</h1><p>Live catalog and requests are not connected yet.</p><button class="primary" onclick={()=>navigate('Discover')}>Back to discover</button></section>{/if}
<footer>Request · Open Library, LibriVox and optional AudiobookBay discovery · Acquisition disabled.</footer></main></div>

<dialog bind:this={dialog} class="preview-dialog" onclose={()=>preview=null}>
{#if preview}
<div class="preview-body">
<button class="close-preview" aria-label="Close preview" onclick={()=>dialog.close()}>×</button>
{#if preview.cover_i}<img src={'https://covers.openlibrary.org/b/id/'+preview.cover_i+'-M.jpg'} alt="" referrerpolicy="no-referrer"/>{/if}
<div><span class="eyebrow">BOOK PREVIEW</span><h2>{preview.title}</h2><p>{preview.author_name.join(', ')} {preview.first_publish_year || ''}</p>
<div class="library-match" aria-live="polite"><strong>Audiobookshelf</strong><p>{ownership[preview.key]?.state==='found'?'Already in your library · '+ownership[preview.key].count+' matching item(s)':ownership[preview.key]?.state==='checking'?'Checking library…':ownership[preview.key]?.state || 'Not checked'}</p>{#each ownership[preview.key]?.links || [] as match}<a href={match.url} target="_blank" rel="noreferrer">Open in Audiobookshelf ↗</a>{/each}<button class="preview-link" disabled={ownership[preview.key]?.state==='checking'} onclick={()=>preview && checkOwnership(preview)}>Check library</button></div><button class="primary" disabled={requestBusy || ownership[preview.key]?.state==='found'} onclick={()=>preview && requestBook(preview)}>Request audiobook</button>{#if requestMessages[preview.key]}<p aria-live="polite">{requestMessages[preview.key]}</p>{/if}<h3>Synopsis</h3>
<div class="synopsis" aria-live="polite">{#if summaries[preview.key]?.error}<p>{summaries[preview.key].error}</p><button class="primary" onclick={()=>preview && loadSummary(preview)}>Retry</button>{:else if summaries[preview.key]}<p>{summaries[preview.key].text || 'No synopsis is available from Open Library.'}</p>{:else}<p>Loading synopsis…</p>{/if}</div>
<small>Source: Open Library · Audiobook edition not verified</small></div></div>
{/if}
</dialog>
