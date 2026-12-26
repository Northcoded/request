<script lang="ts">
  // A title's own disc, spinning while it is on its way. The real one where fanart.tv has it, or else one
  // printed with the poster. Once a disc is in the tray, it isn't swapped.
  import { gallery, galleryAt, pieceOf, ready } from './gallery.svelte';
  import { follow } from './titles';
  let {kind,tmdb,poster,share}:{kind:string;tmdb?:string;poster?:string;share?:number}=$props();
  let print=$state<string>(), real=$state(false), shown=$state(false);
  // Compared by value: fresh numbers about the same title arrive every few seconds, and the disc turns on.
  const which=$derived(gallery.on&&kind==='movie'?tmdb:undefined), plain=$derived(poster);
  $effect(()=>{
    const ask=which, own=plain;
    let live=true, done=false;
    print=undefined;shown=real=false;
    const put=async(src?:string,theirs=false)=>{
      if(src)try{await ready(src)}catch{if(theirs)return put(own);src=undefined}
      if(live&&!done){done=true;print=src;real=theirs;shown=true}
    };
    if(!ask){void put(own);return ()=>{live=false}}
    const late=setTimeout(()=>void put(own),6000);
    const stop=follow(galleryAt('movie',ask),g=>void put(g.disc?pieceOf('movie',ask,'disc'):own,g.disc),()=>void put(own));
    return ()=>{live=false;clearTimeout(late);stop()};
  });
</script>
{#if shown}
  <span class="disc" class:real style:--share={share??0} aria-hidden="true">
    {#if share}<i class="ring"></i>{/if}
    <span class="plate">{#if print}<img src={print} alt="" referrerpolicy="no-referrer"/>{/if}</span><i class="sheen"></i>
  </span>
{/if}
<style>
  .disc{--hole:6.4%;position:relative;display:block;width:100%;aspect-ratio:1;border-radius:50%;filter:drop-shadow(0 14px 26px #0009);animation:load .75s cubic-bezier(.2,.8,.2,1) backwards}
  @keyframes load{from{opacity:0;translate:45% 0;rotate:-120deg}}
  .plate,.sheen{position:absolute;inset:0;border-radius:50%;overflow:hidden;-webkit-mask:radial-gradient(circle,#0000 var(--hole),#000 calc(var(--hole) + .5%));mask:radial-gradient(circle,#0000 var(--hole),#000 calc(var(--hole) + .5%))}
  .plate{background:conic-gradient(#b9bcc4,#eceef2,#a9adb7,#e2e4ea,#b9bcc4);animation:spin 2.6s linear infinite}
  @keyframes spin{to{transform:rotate(1turn)}}
  img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;object-position:50% 30%}
  /* The clear hub and the rim of a printed disc. A real one has its own. */
  .disc:not(.real) .plate:after{content:"";position:absolute;inset:0;border-radius:50%;background:radial-gradient(circle,#fffc 7.4%,#ffffff40 8% 15.4%,#fff9 16% 16.7%,#0000 17.4% 68.4%,#ffffff8c 69.4%)}
  /* The light stays where it is while the disc turns under it. */
  .sheen{background:conic-gradient(from 18deg,#fff0 7%,#ffffff6b 12.5%,#fff0 19% 43%,#7cc7ff33 50%,#ffffff5c 56%,#ff9fdc33 62%,#fff0 70%);mix-blend-mode:screen}
  .ring{position:absolute;inset:-5.2%;border-radius:50%;background:conic-gradient(var(--hot,var(--accent,#ff9466)) calc(var(--share)*1turn),#ffffff30 0);-webkit-mask:radial-gradient(closest-side,#0000 calc(100% - 5px),#000 calc(100% - 4px));mask:radial-gradient(closest-side,#0000 calc(100% - 5px),#000 calc(100% - 4px));transition:--share .9s ease}
  @media(prefers-reduced-motion:reduce){.disc,.plate{animation:none}.ring{transition:none}}
</style>
