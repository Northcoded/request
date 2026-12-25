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
  crew?:{id:number;name:string;jobs:string;photo?:string|null}[];collection?:{id:number;name:string}|null;
  /** When a movie can be watched at home, and whether that day has come. */
  home?:{on:string|null;out:boolean}|null;
  season_list?:Season[];card?:{title:string|null;year:number|null;overview:string|null;poster:string|null;backdrop:string|null};
  tagline:string|null;minutes:number|null;seasons:number|null;genres:string[];certificate:string|null;makers:string[];
  cast:Star[];trailer:{key:string;name:string|null}|null;related:Card[];imdb:string|null;score:number|null;votes:number;
};
export type Scores = {imdb:number|null;imdb_votes:number|null;critics:number|null;metacritic:number|null;letterboxd?:number|null;awards:string|null;box_office?:string|null};
export type Review = {stars:number|null;text:string;critic:string|null;paper:string;url:string};
export type Honour = {body:string;won:number;nominated:number;best:string|null};
export type Person = {name:string;photo:string|null;born:string|null;died:string|null;place:string|null;about:string|null;titles:Card[]};

// Kept for the visit, so going back to a title is instant. A failure is forgotten and can be retried.
const held=new Map<string,Promise<unknown>>();
function once<T>(path:string):Promise<T>{
  const known=held.get(path);
  if(known)return known as Promise<T>;
  const job=(async()=>{
    const r=await appFetch('/api/v1/'+path,{signal:AbortSignal.timeout(14000)});
    if(!r.ok)throw new Error(String(r.status));
    return await r.json() as T;
  })();
  if(held.size>300)held.clear();
  held.set(path,job);
  job.catch(()=>held.delete(path));
  return job;
}
export const canDetail=(i:{kind:string;tmdb?:string}|undefined)=>!!i&&(i.kind==='movie'||i.kind==='tv')&&/^\d+$/.test(i.tmdb??'');
export const loadInfo=(i:{kind:string;tmdb?:string})=>once<Info>('cinema/title/'+i.kind+'/'+i.tmdb);
/** The film's own lettering, from TMDB or else from fanart.tv. */
export const loadLogo=(i:{kind:string;tmdb?:string},info:Info):Promise<Info['logo']>=>info.logo||!info.lettering?Promise.resolve(info.logo):once<Info['logo']>('cinema/lettering/'+i.kind+'/'+i.tmdb);
export const loadScores=(imdb:string)=>once<Scores>('cinema/ratings/'+imdb);
export const loadAwards=(imdb:string)=>once<Honour[]>('cinema/awards/'+imdb);
export const loadReview=(i:{kind:string;tmdb?:string})=>once<Review|null>('cinema/review/'+i.kind+'/'+i.tmdb);
export const loadCollection=(id:number)=>once<{name:string|null;titles:Card[]}>('cinema/collection/'+id);
export const loadEpisodes=(tmdb:string,season:number)=>once<Episode[]>('cinema/episodes/'+tmdb+'/'+season);
export const loadPerson=(id:number)=>once<Person>('cinema/person/'+id);
// A book: what listeners made of it, what readers did, and where else it went.
export type Written = {title:string;author:string;work?:string};
export type Mark = {value:number;count:number};
export type Sound = {overall:Mark|null;voice:Mark|null;story:Mark|null;readers:string[];minutes:number|null;about:string|null;series:string|null;place:string|null};
export type World = {honours:Honour[];screen:Card[]};
const book=<T,>(part:string,b:Written)=>once<T>('books/about/'+part+'?'+new URLSearchParams({title:b.title.slice(0,200),author:b.author.slice(0,200),work:/^\/works\/OL\d+W$/.test(b.work??'')?b.work!:''}));
export const loadSound=(b:Written)=>book<Sound|null>('sound',b);
export const loadReaders=(b:Written)=>book<Mark|null>('readers',b);
export const loadWorld=(b:Written)=>book<World>('world',b);
export const loadBookReview=(b:Written)=>book<Review|null>('review',b);
export const runtime=(m:number)=>m<60?m+' min':Math.floor(m/60)+' h'+(m%60?' '+m%60+' min':'');
