// What is on a tape, asked for when it comes on screen.
import { SvelteMap } from 'svelte/reactivity';
import { appFetch } from './session';
type Line = {title:string|null;text:string|null};
const name=(id:string)=>id.replace(/^archive:/,'');
class Inside {
  #lines=new SvelteMap<string,Line>();
  #wanted=new Set<string>();
  /** Being written better at home, and since when. */
  #waiting=new Map<string,number>();
  #soon:ReturnType<typeof setTimeout>|undefined;
  #later:ReturnType<typeof setTimeout>|undefined;
  /** One file of a set, or an old web page, has no notes of its own. */
  has=(i:{id:string;kind:string;file?:string|null;url?:string|null;tmdb?:string})=>i.kind==='archive'&&!i.file&&!i.url&&/^archive:[\w.-]{1,120}$/.test(i.id);
  of=(id:string)=>this.#lines.get(name(id));
  /** For a tile. It asks a little before the tile is on screen, and together with its neighbours. */
  see=(node:HTMLElement,id:string|undefined)=>{
    if(!id)return;
    const eye=new IntersectionObserver(all=>{
      if(!all.some(e=>e.isIntersecting))return;
      eye.disconnect();
      if(this.#lines.has(name(id)))return;
      this.#wanted.add(name(id));
      clearTimeout(this.#soon);
      this.#soon=setTimeout(()=>void this.#ask([...this.#wanted]),120);
    },{rootMargin:'500px 300px'});
    eye.observe(node);
    return {destroy(){eye.disconnect()}};
  };
  async #ask(items:string[]){
    this.#wanted.clear();
    for(let n=0;n<items.length;n+=40){
      const some=items.slice(n,n+40);
      try{
        const r=await appFetch('/api/v1/archive/inside',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({items:some})});
        if(!r.ok)continue;
        const d:{items:Record<string,Line>;writing:boolean}=await r.json();
        for(const [id,line] of Object.entries(d.items)){
          const had=this.#lines.get(id);
          if(!had||had.text!==line.text||had.title!==line.title)this.#lines.set(id,line);
        }
        for(const id of some)if(!d.writing)this.#waiting.delete(id);else if(!this.#waiting.has(id))this.#waiting.set(id,Date.now());
      }catch{/* A tile is fine without. */}
    }
    clearTimeout(this.#later);
    if(this.#waiting.size)this.#later=setTimeout(()=>{
      for(const [id,since] of this.#waiting)if(Date.now()-since>600e3)this.#waiting.delete(id);
      void this.#ask(document.hidden?[]:[...this.#waiting.keys()]);
    },document.hidden?30000:9000);
  }
}
export const inside=new Inside();
