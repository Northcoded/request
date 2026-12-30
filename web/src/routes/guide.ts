import { appFetch } from './session';

export type Entry = {
  state: 'ready'|'watched'|'resume'|'unknown'|'searching'|'working'|'failed'|'lost';
  link?: string; name?: string; progress?: number; retry?: number;
  message?: string; ask?: number; lost?: number; other?: boolean;
};
export type Guide = {episodes:Record<number,Entry>; incomplete:boolean};
export type Tracked = {
  kind:string; title:string; tmdb?:string; season?:number; last?:string|null;
  poster?:string|null; backdrop?:string|null; art?:string|null; state:string; batch?:boolean;
  calendar?:{day:string;season:number;episode:number}[];
};

const cache = new Map<string,{at:number;data:Guide}>();
export async function guide(id:string, season:number, signal:AbortSignal, fresh=false):Promise<Guide> {
  const key=id+'/'+season;
  const previous=cache.get(key);
  if(!fresh && previous && Date.now()-previous.at<60000) return previous.data;
  const r=await appFetch('/api/v1/shows/guide/'+key,{signal:AbortSignal.any([signal,AbortSignal.timeout(20000)])});
  if(!r.ok) throw Error('Guide unavailable');
  const data:Guide=await r.json();
  if(!data.episodes) throw Error('No episode data');
  if(cache.size>=150)cache.delete(cache.keys().next().value!);
  cache.set(key,{at:Date.now(),data});
  return data;
}
export function localDay(offset=0){
  const d=new Date();
  d.setDate(d.getDate()+offset);
  return [d.getFullYear(),String(d.getMonth()+1).padStart(2,'0'),String(d.getDate()).padStart(2,'0')].join('-');
}
