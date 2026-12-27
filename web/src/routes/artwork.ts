import {loadInfo} from './titles';
import type {Shown} from './Shelf.svelte';

// Only fetch art for curated picks approaching the viewport, sharing the title cache.
export function artwork(node:HTMLImageElement,card:Shown){
  let active=true;
  const observer=new IntersectionObserver(entries=>{
    if(!entries.some(e=>e.isIntersecting))return;
    observer.disconnect();
    void loadInfo(card).then(({card:found})=>{
      if(active&&found?.poster){node.src=found.poster;node.hidden=false}
    }).catch(()=>{});
  },{rootMargin:'100px'});
  observer.observe(node.parentElement??node);
  return {destroy(){active=false;observer.disconnect()}};
}
