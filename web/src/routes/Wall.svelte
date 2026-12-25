<script lang="ts">
  // A leaning wall of posters, for the screens that aren't about one title.
  let {art}:{art:string[]}=$props();
  // Enough to fill the wall, however few there are to start with.
  const wall=$derived.by(()=>{const few=[...new Set(art)].slice(0,28);return few.length?[...Array(28)].map((_,n)=>few[(n*5+Math.floor(n/7)*3)%few.length]):[]});
</script>
<div class="wall" aria-hidden="true">
  {#each [0,1,2,3] as row (row)}<div>{#each wall.slice(row*7,row*7+7) as src,n (n)}<img {src} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')}/>{/each}</div>{/each}
</div>
<style>
  .wall{position:absolute;right:-7%;top:-24%;width:76%;display:grid;gap:14px;transform:rotate(-9deg);transform-origin:60% 40%}
  .wall div{display:flex;gap:14px}
  .wall div:nth-child(even){translate:-8% 0}
  img{flex:1 1 0;min-width:0;width:0;aspect-ratio:2/3;object-fit:cover;background:#ffffff0d;animation:hang .7s cubic-bezier(.2,.7,.1,1) both}
  img:global([hidden]){display:block!important;visibility:hidden}
  @keyframes hang{from{opacity:0;translate:0 26px}}
  @media(max-width:860px){.wall{width:128%;right:-14%;top:-4%;gap:8px}.wall div{gap:8px}}
  @media(prefers-reduced-motion:reduce){img{animation:none}}
</style>
