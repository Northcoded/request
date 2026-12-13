<script lang="ts">
import { Aperture, Compass, Film, Tv, Headphones, Music2, ArrowUpRight, Search } from 'lucide-svelte';
import { onMount } from 'svelte';
import '../app.css';
const sections = [{name:'Movies',icon:Film,desc:'Stories worth watching'},{name:'Series',icon:Tv,desc:'Your next obsession'},{name:'Audiobooks',icon:Headphones,desc:'Get lost in a story'},{name:'Music',icon:Music2,desc:'Find your next favourite'}];
type Book = {key:string;title:string;author_name:string[];first_publish_year:number|null;cover_i:number|null};
type AudioBook = {id:string;title:string;language:string;totaltime:string;authors:{first_name:string;last_name:string}[]};
let audio = $state<AudioBook[]>([]);
let mode = $state<'books'|'audio'>('books');
function changeMode(next:'books'|'audio') { generation++; mode=next; loading=false; searched=false; error=''; books=[]; audio=[]; }
let books = $state<Book[]>([]);
let loading = $state(false);
let searched = $state(false);
let error = $state('');
let bookQuery = $state('');
let generation = 0;
async function searchBooks(event: SubmitEvent) {
  event.preventDefault();
  const id = ++generation;
  loading = true; searched = true; error = ''; books = []; audio = [];
  try {
    const response = await fetch((mode==='audio'?'/api/v1/audiobooks/public-domain?q=':'/api/v1/books/search?q=')+encodeURIComponent(bookQuery.trim()), {signal:AbortSignal.timeout(15000)});
    if (!response.ok) throw new Error(await response.text());
    const results = await response.json();
    if(id===generation) { if(mode==='audio') audio=results as AudioBook[]; else books=results as Book[]; }
  } catch(e) { if(id===generation) error=e instanceof Error ? e.message : 'Search failed'; }
  finally { if(id===generation) loading=false; }
}
let selected = $state('Discover');
let query = $state('');
let status = $state('Checking API');
let filtered = $derived(sections.filter(s=>s.name.toLowerCase().includes(query.toLowerCase())));
onMount(async()=>{try{const r=await fetch('/api/v1/health',{signal:AbortSignal.timeout(5000)});status=r.ok?'API online':'API unavailable'}catch{status='API unavailable'}});
function navigate(name:string){selected=name;query=''}
</script>
<svelte:head><title>Request — Discover something great</title></svelte:head>
<div class="shell"><aside><button class="brand" onclick={()=>navigate('Discover')}><Aperture/> request<span>.</span></button><nav aria-label="Media"><button class:active={selected==='Discover'} onclick={()=>navigate('Discover')}><Compass size={19}/> Discover</button>{#each sections as s}<button class:active={selected===s.name} onclick={()=>navigate(s.name)}><s.icon size={19}/>{s.name}</button>{/each}</nav><small>{status} · Foundation preview</small></aside>
<main><header><label><Search size={18}/><input aria-label="Filter media sections" placeholder="Find a media section" bind:value={query} oninput={()=>selected='Discover'}/></label><span class="tag">PREVIEW</span></header>
{#if selected==='Discover'}
{#if !query}<section class="hero"><div class="eyebrow">YOUR MEDIA. REIMAGINED.</div><h1>Your next<br/><em>obsession.</em></h1><p>Movies, series, audiobooks and music.<br/>One beautifully connected place.</p><button class="primary" onclick={()=>navigate('Audiobooks')}>Explore audiobooks <ArrowUpRight size={18}/></button></section>{/if}
<h2>{query?'Matching sections':'Explore your world'}</h2><div class="grid">{#each filtered as s}<button class="card" onclick={()=>navigate(s.name)}><div class="art"><s.icon size={52} strokeWidth={1.2}/></div><strong>{s.name}</strong><small>{s.desc}</small></button>{:else}<p>No matching sections.</p>{/each}</div>
{:else if selected==='Audiobooks'}
<section class="hero book-hero"><div class="eyebrow">THE LISTENING ROOM</div><h1>Find your next<br/><em>great story.</em></h1><p>Discover books and public-domain audiobook recordings. Choose a catalog below.</p>
<div class="book-search" aria-label="Catalog"><button class="primary" aria-pressed={mode==='books'} onclick={()=>changeMode('books')}>Books · Open Library</button><button class="primary" aria-pressed={mode==='audio'} onclick={()=>changeMode('audio')}>Audiobooks · LibriVox</button></div>
<form class="book-search" onsubmit={searchBooks}><label><Search size={18}/><input aria-label="Book title or author" placeholder={mode==='audio'?'Search audiobook title':'Search title or author'} bind:value={bookQuery} required minlength={2} maxlength={120}/></label><button class="primary" disabled={loading || bookQuery.trim().length<2}>Search</button></form></section>
<div aria-live="polite">{#if loading}<p>Searching catalog…</p>{:else if error}<p role="alert">{error}</p>{:else if mode==='audio' && audio.length}<h2>Public-domain recordings · {audio.length} results</h2><div class="book-grid">{#each audio as item (item.id)}<article class="book-card"><div class="book-fallback"><Headphones size={38}/></div><strong>{item.title}</strong><small>{item.authors.map(a=>[a.first_name,a.last_name].filter(Boolean).join(' ')).join(', ') || 'Unknown author'}</small><small>{item.language} · {item.totaltime || 'Duration unknown'}</small><a href={'https://librivox.org/search?title='+encodeURIComponent(item.title)} target="_blank" rel="noreferrer">Find recording on LibriVox ↗</a></article>{/each}</div><p class="credit">Recordings listed by LibriVox. Verify public-domain status in your country before downloading.</p>{:else if searched && !books.length}<p>No matching books. Try another title or author.</p>{:else if books.length}<h2>Book discovery · {books.length} results</h2><div class="book-grid">{#each books as book (book.key)}<article class="book-card">{#if book.cover_i}<img src={'https://covers.openlibrary.org/b/id/'+book.cover_i+'-M.jpg'} alt="" loading="lazy" referrerpolicy="no-referrer"/>{:else}<div class="book-fallback"><Headphones size={38}/></div>{/if}<strong>{book.title}</strong><small>{book.author_name.join(', ') || 'Unknown author'}{book.first_publish_year ? ' · '+book.first_publish_year : ''}</small>{#if /^\/works\/OL[0-9]+W$/.test(book.key)}<a href={'https://openlibrary.org'+book.key} target="_blank" rel="noreferrer">Book details ↗</a>{/if}</article>{/each}</div><p class="credit">Metadata and covers from <a href="https://openlibrary.org" target="_blank" rel="noreferrer">Open Library</a>. Book results are not confirmed audiobook editions.</p>{/if}</div>
{:else}<section class="hero"><div class="eyebrow">COMING IN A FUTURE MILESTONE</div><h1>{selected}</h1><p>Live catalog and requests are not connected yet.</p><button class="primary" onclick={()=>navigate('Discover')}>Back to discover</button></section>{/if}
<footer>Request · Foundation preview. Open Library and LibriVox discovery · Acquisition disabled.</footer></main></div>
