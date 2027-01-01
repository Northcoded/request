import type {Rateable} from './foryou.svelte';
/** The one little panel with stars that any cover can open. */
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
}
export const quick=new Quick();
type Some={id:string;kind:string;title:string;tmdb?:string;guess?:boolean};
export const rateable=(i:Some)=>i.kind==='book'||(i.kind==='movie'||i.kind==='tv')&&!!i.tmdb;
/** A tap on the star rates. Anywhere else on the cover opens it, as always. */
export const tapped=(e:MouseEvent,i:Some,open:()=>void)=>{
  if((e.target as Element).closest?.('.qr')&&rateable(i))quick.show(i as unknown as Rateable,e.currentTarget as HTMLElement);
  else open();
};
/** The same from a keyboard: R on a cover. */
export const keyed=(e:KeyboardEvent,i:Some)=>{
  if(e.key.toLowerCase()==='r'&&!e.ctrlKey&&!e.metaKey&&!e.altKey&&rateable(i)){e.preventDefault();quick.show(i as unknown as Rateable,e.currentTarget as HTMLElement)}
};
