<script lang="ts">
import { Aperture, Compass, Film, Tv, Headphones, Music2, ArrowUpRight, Search } from 'lucide-svelte';
import { onMount } from 'svelte';
import '../app.css';
const sections = [{name:'Movies',icon:Film,desc:'Stories worth watching'},{name:'Series',icon:Tv,desc:'Your next obsession'},{name:'Audiobooks',icon:Headphones,desc:'Get lost in a story'},{name:'Music',icon:Music2,desc:'Find your next favourite'}];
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
{:else}<section class="hero"><div class="eyebrow">COMING IN A FUTURE MILESTONE</div><h1>{selected}</h1><p>Live catalog and requests are not connected yet.</p><button class="primary" onclick={()=>navigate('Discover')}>Back to discover</button></section>{/if}
<footer>Request · Foundation preview. No live media integrations enabled.</footer></main></div>
