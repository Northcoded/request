import {SvelteSet} from 'svelte/reactivity';

// Keep the buttons, labels, snap points and aspect ratios in the document for
// keyboard navigation, find-in-page and history. Only mount nearby artwork.
export function shelfWindow(row:HTMLElement, active:SvelteSet<number>){
  // A previously short shelf may have hidden its navigation arrows.
  row.parentElement?.classList.remove('still');
  let frame=0, near=false;
  const paint=()=>{
    frame=0;
    if(!near){active.clear();return}
    const children=row.children;
    const first=children[0] as HTMLElement, second=children[1] as HTMLElement;
    if(!second)return;
    const stride=second.offsetLeft-first.offsetLeft;
    if(stride<=0)return;
    const start=Math.max(0,Math.floor((row.scrollLeft-row.clientWidth)/stride)-1);
    const end=Math.min(children.length,Math.ceil((row.scrollLeft+2*row.clientWidth)/stride)+1);
    for(const n of active)if(n<start||n>=end)active.delete(n);
    for(let n=start;n<end;n++)active.add(n);
  };
  const schedule=()=>{if(!frame)frame=requestAnimationFrame(paint)};
  const page=new IntersectionObserver(([e])=>{near=e.isIntersecting;schedule()},{rootMargin:'500px 0px'});
  const resize=new ResizeObserver(schedule);
  const children=new MutationObserver(schedule);
  page.observe(row);
  resize.observe(row);
  children.observe(row,{childList:true});
  row.addEventListener('scroll',schedule,{passive:true});
  return {destroy(){
    page.disconnect();resize.disconnect();children.disconnect();
    row.removeEventListener('scroll',schedule);
    cancelAnimationFrame(frame);
    active.clear();
  }};
}

// Only rewrite known TMDB size paths. Jellyfin, books and original artwork
// keep their own URLs and authorization rules.
export function cachedArt(url?:string){
  return url?.replace(/^https:\/\/image\.tmdb\.org\/t\/p\/(?=(?:w500|w1280|original)\/[a-zA-Z0-9_-]{1,80}\.(?:jpg|png|webp)$)/, '/api/v1/art/');
}
export function cardSources(url:string){
  const match=/^https:\/\/image\.tmdb\.org\/t\/p\/(w500|w1280)\//.exec(url);
  if(!match)return undefined;
  const widths=match[1]==='w500'?[185,342,500]:[300,780,1280];
  return widths.map(w=>(cachedArt(url)??url).replace('/'+match[1]+'/', '/w'+w+'/')+' '+w+'w').join(', ');
}

/** Same-origin versions of the covers, so they can be painted on a box. */
export function printable(url?:string,size='w185'){
  const film=/^(?:https:\/\/image\.tmdb\.org\/t\/p|\/api\/v1\/art)\/w500\/([\w-]{1,80}\.(?:jpg|png|webp))$/.exec(url??'');
  if(film)return '/api/v1/art/'+size+'/'+film[1];
  const tape=/^https:\/\/archive\.org\/services\/img\/([\w.-]{1,120})$/.exec(url??'');
  if(tape)return '/api/v1/art/tape/'+tape[1]+'.jpg';
  return url?.startsWith('/')?url:undefined;
}
