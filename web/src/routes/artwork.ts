import {cardSources} from './shelfWindow';
import {loadInfo} from './titles';
import type {Shown} from './Shelf.svelte';

// Leave room for navigation and playback while a long shelf scrolls past.
const pending=new Set<()=>Promise<void>>();
let running=0;
function drain(){
  while(running<4&&pending.size){
    const next=pending.values().next().value!;
    pending.delete(next);
    running++;
    void next().finally(()=>{running--;drain()});
  }
}

// Only fetch art for curated picks approaching the viewport, sharing the title cache.
export function artwork(node:HTMLImageElement,card:Shown){
  let active=true;
  const load=async()=>{
    try{
      const {card:found}=await loadInfo(card);
      if(active&&found?.poster){node.sizes='clamp(142px, 13vw, 266px)';node.srcset=cardSources(found.poster)??'';node.src=found.poster;node.hidden=false}
    }catch{/* Keep the title fallback. */}
  };
  const observer=new IntersectionObserver(entries=>{
    if(!entries.some(e=>e.isIntersecting))return;
    observer.disconnect();
    pending.add(load);
    drain();
  },{rootMargin:'100px'});
  observer.observe(node.parentElement??node);
  return {destroy(){active=false;pending.delete(load);observer.disconnect()}};
}
