<script lang="ts">
  // A title in its own lettering. That takes the place of ours, in the same space. The title stays blank until
  // it is known which of the two it will be, so one never turns into the other.
  import { untrack } from 'svelte';
  import { canDetail, follow, infoAt, loadLogo, type Info } from './titles';
  // `ask`: whether it is close enough to the screen to look for the lettering.
  let {title,kind,tmdb,id,ask=true,small=false}:{title:string;kind:string;tmdb?:string;id?:string;ask?:boolean;small?:boolean}=$props();
  type Lettering={key:string;as:'wait'|'text'|'art';logo?:Info['logo'];ink?:boolean;full?:boolean};
  const key=$derived(canDetail({kind,tmdb})?kind+'/'+tmdb:'');
  let found=$state.raw<Lettering>({key:'',as:'wait'});
  const now=$derived<Lettering>(!key?{key,as:'text'}:found.key===key?found:{key,as:'wait'});
  $effect(()=>{
    const mine=key;
    if(!mine||!ask)return;
    const [kind,tmdb]=mine.split('/');
    const words=()=>{if(untrack(()=>now).as==='wait')found={key:mine,as:'text'}};
    let current=true, begun=false;
    const stop=follow(infoAt({kind,tmdb}),async v=>{
      if(begun)return;
      begun=true;
      const logo=await loadLogo({kind,tmdb},v).catch(()=>null);
      if(!current||untrack(()=>now).as!=='wait')return;
      if(logo)found={key:mine,as:'wait',logo};else words();
    },words);
    const enough=setTimeout(words,3000);
    return ()=>{current=false;stop();clearTimeout(enough)};
  });
  /** The small copy shows as soon as it is in. The full one fades in over it. */
  async function letter(img:HTMLImageElement,mine:string,full:boolean){
    await img.decode().catch(()=>{});
    const was=found;
    if(was.key!==mine||was.as==='text')return;
    found={...was,as:'art',ink:was.as==='art'?was.ink:isInk(img),full:was.full||full};
  }
  function noLetter(mine:string){if(found.key===mine&&found.as==='wait')found={key:mine,as:'text'}}
  /** Lettering too dark to read is turned white: black, or one dull middling colour. Vivid and many-coloured logos keep theirs. */
  function isInk(img:HTMLImageElement){
    try{
      const c=document.createElement('canvas');c.width=48;c.height=24;
      const x=c.getContext('2d');x?.drawImage(img,0,0,48,24);
      const d=x?.getImageData(0,0,48,24).data??new Uint8ClampedArray();
      let light=0,squares=0,vivid=0,seen=0;
      for(let n=0;n<d.length;n+=4)if(d[n+3]>128){
        const l=(d[n]*3+d[n+1]*6+d[n+2])/10;
        seen++;light+=l;squares+=l*l;vivid+=Math.max(d[n],d[n+1],d[n+2])-Math.min(d[n],d[n+1],d[n+2]);
      }
      if(!seen)return false;
      light/=seen;
      const spread=Math.sqrt(Math.max(0,squares/seen-light*light));
      return light<70||light<125&&vivid/seen<80&&spread<28;
    }catch{return false/* Shown as it is. */}
  }
</script>
<svelte:element this={small?'strong':'h1'} {id} tabindex={small?undefined:-1} class:fncall={small} class:waiting={now.as==='wait'} class:lettered={now.as==='art'} class:long={title.length>22}><span>{title}</span>
  {#if now.logo}{@const logo=now.logo}{@const mine=now.key}{#key logo.src}<i class="fnletters" class:ink={now.ink} class:full={now.full} aria-hidden="true" style="--r:{logo.ratio||3}">
    {#if logo.small&&!small}<img src={logo.small} alt="" crossorigin="anonymous" referrerpolicy="no-referrer" onload={e=>letter(e.currentTarget as HTMLImageElement,mine,false)}/>{/if}
    <img class="sharp" src={small&&logo.small?logo.small.replace('/w300/','/w500/'):logo.src} alt="" crossorigin="anonymous" referrerpolicy="no-referrer" onload={e=>letter(e.currentTarget as HTMLImageElement,mine,true)} onerror={()=>noLetter(mine)}/></i>{/key}{/if}</svelte:element>
