<script lang="ts">
  // Two places to go from the Archive, with a look at what is behind each.
  let {park,guide}:{/** To the drive-in. */park:()=>void;/** To the 90s movie guide. */guide:()=>void}=$props();
  const still=(item:string)=>'https://archive.org/services/img/'+item;
  const gone=(e:Event)=>(e.currentTarget as HTMLElement).setAttribute('data-gone','');
</script>
<div class="doors">
  <button onclick={park}>
    <span class="look strip" aria-hidden="true">{#each ['Drive-inOurFeaturePresentation-colorSwirl','DriveInIntermission24','Drive-inFeaturePresentation-RedCurtain-searchlights'] as item (item)}<img src={still(item)} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={gone}/>{/each}</span>
    <strong>Drive-in night</strong>
    <span class="what">Pick a film and get a newsreel, a cartoon, old trailers and snack bar ads from its own year before it starts. Plays here or on the TV.</span>
  </button>
  <button onclick={guide}>
    <span class="look case" aria-hidden="true"><img src={still('cinemania-95')} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={gone}/></span>
    <strong>Cinemania ’95</strong>
    <span class="what">Microsoft’s movie guide on CD-ROM, running on Windows 3.11. Look up 19,667 movies, read Leonard Maltin’s reviews and play the film clips.</span>
  </button>
</div>
<style>
  .doors{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,330px),1fr));gap:26px 17px;margin:14px var(--pad) 44px}
  button{display:block!important;min-width:0;padding:0!important;text-align:left}
  .look{display:flex;height:clamp(150px,15vw,250px);overflow:hidden;background:#ffffff12;transition:transform .22s}
  .strip{gap:4px}
  .strip img{flex:1;min-width:0;width:0;height:100%;object-fit:cover;scale:1.03}
  .case{position:relative;align-items:center;background:linear-gradient(112deg,#123f3c,#2f7a6d 46%,#9c8fc4)}
  .case img{position:absolute;right:7%;height:128%;aspect-ratio:1;object-fit:cover;border-radius:50%;box-shadow:0 10px 40px #0008;transition:rotate 1.1s cubic-bezier(.2,.7,.2,1)}
  img:global([data-gone]){visibility:hidden}
  strong{display:block;margin:15px 0 7px;font:900 clamp(25px,2.3vw,42px)/.95 var(--face);font-stretch:112%;letter-spacing:-.03em;text-transform:uppercase}
  .what{display:block;max-width:60ch;color:var(--ink);font-size:clamp(15.5px,1.05vw,18px);line-height:1.45;text-wrap:pretty}
  @media(hover:hover){button:hover .look{transform:translateY(-5px)}button:hover .case img{rotate:150deg}}
  @media(prefers-reduced-motion:reduce){.look,.case img{transition:none}}
</style>
