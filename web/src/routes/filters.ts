import type {Discovery} from './explore';
export type Filters={genres:string[];year:number;decade:boolean;minutes:number;gems:boolean};
export const emptyFilters=():Filters=>({genres:[],year:0,decade:true,minutes:0,gems:false});
export const genres:Record<string,number>={
  Action:28,Adventure:12,Animation:16,Comedy:35,Crime:80,Documentary:99,Drama:18,
  Family:10751,Fantasy:14,History:36,Horror:27,Music:10402,Mystery:9648,Romance:10749,
  'Science Fiction':878,Thriller:53,War:10752,Western:37
};
export const active=(f:Filters)=>!!(f.year||f.minutes||f.gems||f.genres.length);
export function queryFor(kind:string,f:Filters){
  const ids=f.genres.map(g=>genres[g]);
  if(kind==='tv'){
    // TMDB combines action with adventure and science fiction with fantasy on TV.
    for(const [n,id] of ids.entries()){
      if([28,12].includes(id))ids[n]=10759;
      else if([14,878].includes(id))ids[n]=10765;
      else if(id===10752)ids[n]=10768;
      else if([27,36,10402,10749,53].includes(id))return '';
    }
  }
  const q=new URLSearchParams({genres:[...new Set(ids)].sort().join(','),year:String(f.year),decade:String(f.decade),minutes:String(f.minutes),gems:String(f.gems)});
  return 'cinema/explore/'+kind+'?'+q;
}
type Item=Discovery&{minutes?:number;genreIds?:number[];genres?:string[];rating?:number;votes?:number};
export function matches(i:Item,f:Filters){
  if(f.year&&(!i.year||i.year<f.year||i.year>f.year+(f.decade?9:0)))return false;
  if(f.minutes&&(!i.minutes||i.minutes>f.minutes))return false;
  if(f.gems&&(!(i.rating&&i.rating>=7)||!(i.votes&&i.votes>=20&&i.votes<=1000)))return false;
  return f.genres.every(g=>i.genreIds?.includes(genres[g])||i.genres?.some(x=>x.toLowerCase().includes(g.toLowerCase())));
}
export function describe(f:Filters){
  return [f.year?String(f.year)+(f.decade?'s':''):'',...f.genres,f.minutes?'≤ '+f.minutes+' min':'',f.gems?'Hidden gems':''].filter(Boolean).join(' · ');
}
