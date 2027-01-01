import type {Rateable} from './foryou.svelte';
import {entry,hidden} from './hidden.svelte';
/** The one little panel with stars and Hide that any cover can open. */
class Quick {
  item=$state.raw<Rateable>();
  at=$state.raw<DOMRect>();
  from?:HTMLElement;
  show(item:Rateable,el:HTMLElement){
    this.from=el;
    this.at=(el.querySelector('.fnart')??el).getBoundingClientRect();
    this.item=item;
  }
  close(back=false){
    if(back)this.from?.focus({preventScroll:true});
    this.item=undefined;
  }
  /** What was just hidden, for as long as it can be taken back here. */
  gone=$state.raw<ReturnType<typeof entry>>();
  #later:ReturnType<typeof setTimeout>|undefined;
  async hide(item:Rateable){
    const e=entry(item);
    await hidden.set(e,true);
    // The panel stays open and says so when it didn't work.
    if(hidden.error)return;
    this.close();
    this.gone=e;
    clearTimeout(this.#later);this.#later=setTimeout(()=>this.gone=undefined,7000);
  }
  async undo(){
    if(!this.gone)return;
    await hidden.set(this.gone,false);
    if(!hidden.error)this.gone=undefined;
  }
}
export const quick=new Quick();
type Some={id:string;kind:string;title:string;tmdb?:string;guess?:boolean};
export const rateable=(i:Some)=>i.kind==='book'||(i.kind==='movie'||i.kind==='tv')&&!!i.tmdb;
/** A tap on the star rates. Anywhere else on the cover opens it, as always. */
export const tapped=(e:MouseEvent,i:Some,open:()=>void)=>{
  if((e.target as Element).closest?.('.qr')&&rateable(i))quick.show(i as unknown as Rateable,e.currentTarget as HTMLElement);
  else open();
};
/** The same from a keyboard: R on a cover, and H to hide it. */
export const keyed=(e:KeyboardEvent,i:Some)=>{
  if(e.key.toLowerCase()==='h'&&!e.ctrlKey&&!e.metaKey&&!e.altKey&&rateable(i)){e.preventDefault();void quick.hide(i as unknown as Rateable);return}
  if(e.key.toLowerCase()==='r'&&!e.ctrlKey&&!e.metaKey&&!e.altKey&&rateable(i)){e.preventDefault();quick.show(i as unknown as Rateable,e.currentTarget as HTMLElement)}
};
