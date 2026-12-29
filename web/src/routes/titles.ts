import { appFetch } from './session';

export type Card = {id:string;title:string;year?:number;kind:string;overview?:string;poster?:string;backdrop?:string;tmdb?:string;imdb?:string;genreIds?:number[];link?:string};
export type Star = {id:number;name:string;role:string|null;photo:string|null};
export type Season = {season:number;episodes:number|null;year:string|null;finished:boolean};
export type Episode = {number:number;name:string|null;date:string|null;minutes:number|null;overview:string|null;still:string|null;score?:number|null};
export type Airing = {state:'airing'|'between'|'ended'|'cancelled'|'coming';next:string|null;season:number|null;episode:number|null;out:number|null;of:number|null;last:string|null};
type Facts = {released:string|null;ended:string|null;studio:string|null;network:string|null;language:string|null;country:string|null;budget:number|null;takings:number|null;episodes:number|null;airing?:Airing|null};
export type Info = {
  logo?:{src:string;small?:string|null;ratio:number}|null;facts?:Facts;
  /** TMDB has no lettering for it, but there may be some elsewhere. */
  lettering?:boolean;
  keywords?:{id:number;name:string}[];
  crew?:{id:number;name:string;jobs:string;photo?:string|null}[];collection?:{id:number;name:string}|null;
  /** When a movie can be watched at home, and whether that day has come. */
  home?:{on:string|null;out:boolean;cinema?:string|null}|null;
  subscribe_from?:number|null;season_list?:Season[];card?:{title:string|null;year:number|null;overview:string|null;poster:string|null;backdrop:string|null};
  tagline:string|null;minutes:number|null;seasons:number|null;genres:string[];certificate:string|null;makers:string[];
  cast:Star[];trailer:{key:string;name:string|null}|null;related:Card[];imdb:string|null;score:number|null;votes:number;
};
/** Who a title suits. `from` says who thinks so: Common Sense Media, or else an estimate. */
export type Age = {age:number;from:'csm'|'imdb'|'ai'|'mdblist';pick:boolean;others:{age:number;votes:number|null}|null;parts:{key:string;score:number;about:string|null}[]};
/** What MDBList knows about a movie's days at home. */
export type Coming = {on:string|null;via:string|null;disc:{on:string;uhd:boolean;vision:boolean}|null};
export type Scores = {imdb:number|null;imdb_votes:number|null;critics:number|null;metacritic:number|null;letterboxd?:number|null;awards:string|null;box_office?:string|null;age?:Age|null;home?:Coming|null};
/** The worlds a title belongs to, and what it came from or led to. `count` is how many a world has in all. */
export type Saga = {worlds:{name:string;list:number|null;count:number;titles:Card[]}[]|null;kin:(Card&{tag?:string})[]|null};
/** A shelf the server filled. `tag` takes the place of the line under a title. */
export type Filled = {name:string;note:string;items:(Card&{tag?:string;age?:number})[]};
export type Review = {stars:number|null;text:string;critic:string|null;paper:string;url:string};
export type Honour = {body:string;won:number;nominated:number;best:string|null};
export type Person = {name:string;photo:string|null;born:string|null;died:string|null;place:string|null;about:string|null;titles:Card[]};

// Kept for the visit, so going back to a title is instant. A failure is forgotten and can be retried.
// The server marks an answer that is past its time. It is shown all the same, and once the newer one
// is in, whoever still shows the old one gets it.
export type At<T> = string&{readonly of?:T};
type Held = {at:number;job:Promise<unknown>;text?:string;busy?:boolean};
// eslint-disable-next-line @typescript-eslint/no-explicit-any
const held=new Map<string,Held>(), ears=new Map<string,Set<(v:any)=>void>>();
// What is in Jellyfin changes at home, the rest out there.
const LIBRARY='cinema/library?page=', later=(path:string)=>path.startsWith(LIBRARY)?15e3:3600e3;
async function read(path:string,newest:boolean){
  const r=await appFetch('/api/v1/'+path,{signal:AbortSignal.timeout(newest?25000:14000),headers:newest?{'x-newest':'1'}:{}});
  if(!r.ok)throw new Error(String(r.status));
  return {text:await r.text(),old:r.headers.has('x-old')};
}
async function renew(path:string){
  const mine=held.get(path);
  if(!mine||mine.busy||mine.text===undefined)return;
  mine.busy=true;
  try{
    const {text}=await read(path,true);
    mine.at=Date.now();
    if(text===mine.text)return;
    const value=JSON.parse(text);
    mine.text=text;mine.job=Promise.resolve(value);
    for(const hear of [...ears.get(path)??[]])hear(value);
  }catch{/* What is on screen stays. */}
  finally{mine.busy=false}
}
export function once<T>(path:At<T>):Promise<T>{
  const known=held.get(path);
  if(known){
    held.delete(path);held.set(path,known);
    if(Date.now()-known.at>later(path))void renew(path);
    return known.job as Promise<T>;
  }
  const mine:Held={at:Date.now(),job:read(path,false).then(({text,old})=>{
    mine.text=text;
    if(old)void renew(path);
    return JSON.parse(text) as T;
  })};
  // Evict cold answers individually. Keep live subscriptions and in-flight reads.
  if(held.size>=300)for(const [key,value] of held){
    if(!ears.has(key)&&value.text!==undefined&&!value.busy)held.delete(key);
    if(held.size<300)break;
  }
  held.set(path,mine);
  mine.job.catch(()=>{if(held.get(path)===mine)held.delete(path)});
  return mine.job as Promise<T>;
}
/** Hands over the answer, and again whenever a newer one comes in. Returns how to stop listening. */
export function follow<T>(path:At<T>,say:(v:T)=>void,fail?:(why:Error)=>void):()=>void{
  let on=true;
  const hear=(v:T)=>{if(on)say(v)}, all=ears.get(path)??new Set();
  all.add(hear);ears.set(path,all);
  once(path).then(hear,why=>{if(on)fail?.(why)});
  return ()=>{on=false;all.delete(hear);if(!all.size)ears.delete(path)};
}
// A phone keeps the app open for days. Coming back to it checks whatever is on screen.
if(typeof document!=='undefined')document.addEventListener('visibilitychange',()=>{
  if(document.visibilityState==='visible')for(const path of ears.keys())if(Date.now()-(held.get(path)?.at??Infinity)>later(path))void renew(path);
});
type Named = {kind:string;tmdb?:string};
export const canDetail=(i:{kind:string;tmdb?:string}|undefined)=>!!i&&(i.kind==='movie'||i.kind==='tv')&&/^\d+$/.test(i.tmdb??'');
export const infoAt=(i:Named):At<Info>=>'cinema/title/'+i.kind+'/'+i.tmdb;
export const scoresAt=(imdb:string):At<Scores>=>'cinema/ratings/'+imdb;
export const awardsAt=(imdb:string):At<Honour[]>=>'cinema/awards/'+imdb;
export const reviewAt=(i:Named):At<Review|null>=>'cinema/review/'+i.kind+'/'+i.tmdb;
export const collectionAt=(id:number):At<{name:string|null;titles:Card[]}>=>'cinema/collection/'+id;
export const sagaAt=(imdb:string):At<Saga>=>'cinema/saga/'+imdb;
export const universeAt=(list:number):At<Card[]>=>'cinema/world/'+list;
export const episodesAt=(tmdb:string,season:number):At<Episode[]>=>'cinema/episodes/'+tmdb+'/'+season;
export const personAt=(id:number):At<Person>=>'cinema/person/'+id;
export const discoverAt=<T,>(shelf:string):At<T[]>=>'cinema/discover/'+shelf;
export const libraryAt=<T,>(page:number):At<{items:T[];total:number}>=>LIBRARY+page;
export const shelfAt=(name:string):At<Filled>=>'cinema/shelf/'+name;
export const fittingAt=(kind:string,age:number):At<Filled[]>=>'cinema/fitting/'+kind+'/'+age;
export const loadInfo=(i:Named)=>once(infoAt(i));
export const loadScores=(imdb:string)=>once(scoresAt(imdb));
/** The film's own lettering, from TMDB or else from fanart.tv. */
export const loadLogo=(i:Named,info:Info):Promise<Info['logo']>=>info.logo||!info.lettering?Promise.resolve(info.logo):once<Info['logo']>('cinema/lettering/'+i.kind+'/'+i.tmdb);
// A book: what listeners made of it, what readers did, and where else it went.
export type Written = {title:string;author:string;work?:string};
export type Mark = {value:number;count:number};
export type Sound = {overall:Mark|null;voice:Mark|null;story:Mark|null;readers:string[];minutes:number|null;about:string|null;series:string|null;place:string|null};
export type World = {honours:Honour[];screen:Card[]};
const book=(part:string,b:Written)=>'books/about/'+part+'?'+new URLSearchParams({title:b.title.slice(0,200),author:b.author.slice(0,200),work:/^\/works\/OL\d+W$/.test(b.work??'')?b.work!:''});
export const soundAt=(b:Written):At<Sound|null>=>book('sound',b);
export const readersAt=(b:Written):At<Mark|null>=>book('readers',b);
export const worldAt=(b:Written):At<World>=>book('world',b);
export const bookReviewAt=(b:Written):At<Review|null>=>book('review',b);
export const runtime=(m:number)=>m<60?m+' min':Math.floor(m/60)+' h'+(m%60?' '+m%60+' min':'');
