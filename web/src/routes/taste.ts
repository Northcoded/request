import type {Film} from './deepCuts';

export type Mark={tmdb:string;halves:number;genreIds?:number[]};
export type Preference={label:string;category:string;sum:number;count:number;importance:number};
export const reasons:Record<string,string>={later:'Maybe later',genre:'Less of this genre',shorter:'Too long',dislike:'Not for me'};
const genres:Record<number,string>={28:'Action',12:'Adventure',16:'Animation',35:'Comedy',80:'Crime',99:'Documentary',18:'Drama',10751:'Family',14:'Fantasy',36:'History',27:'Horror',10402:'Music',9648:'Mystery',10749:'Romance',878:'Science fiction',53:'Thriller',10752:'War',37:'Western',10770:'TV movie'};
const names=new Intl.DisplayNames(['en'],{type:'region'});
function features(f:Film){
  const out:[string,string,string,number][]=[];
  for(const id of f.genreIds??[])if(genres[id])out.push(['genre'+id,genres[id],'Genres',1]);
  if(f.year)out.push(['year'+Math.floor(f.year/10),Math.floor(f.year/10)*10+'s','Decades',.45]);
  for(const c of f.countries??[])if(/^[A-Z]{2}$/.test(c))out.push(['country'+c,names.of(c)??c,'Countries',.45]);
  for(const [id,name,job] of f.people??[]){
    if(job==='Cast')out.push(['cast'+id,name,'Actors',1.25]);
    if(job?.split(', ').includes('Director'))out.push(['director'+id,name,'Directors',2]);
  }
  return out;
}
export function model(pool:Film[],marks:Mark[],feedback:{reason:string;card:{genreIds?:number[]}}[]=[]){
  const index=new Map(pool.map(i=>[i.tmdb,i]));
  const traits=new Map<string,Preference>();
  const weights=new Map<number,number>();
  let short=0;
  for(const {reason,card} of feedback){
    if(reason==='shorter')short++;
    if(reason==='genre'||reason==='dislike')for(const g of card.genreIds??[])weights.set(g,(weights.get(g)??0)+(reason==='genre'?.45:.16));
  }
  const mean=(marks.reduce((sum,r)=>sum+r.halves/2,0)+3*3.25)/(marks.length+3);
  for(const mark of marks){
    const film=index.get(mark.tmdb)??{...mark,title:'',kind:'movie',id:mark.tmdb};
    for(const [key,label,category,importance] of features(film)){
      const v=traits.get(key)??{label,category,importance,sum:0,count:0};
      v.sum+=mark.halves/2;v.count++;traits.set(key,v);
    }
  }
  const groups=new Map<string,Preference[]>();
  for(const v of traits.values()){
    if(v.sum/v.count<=3)continue;
    const list=groups.get(v.category)??[];list.push(v);groups.set(v.category,list);
  }
  const strength=(v:Preference)=>(v.sum-3*v.count)/(v.count+2);
  for(const values of groups.values())values.sort((a,b)=>strength(b)-strength(a));
  function predict(i:Film){
    if(marks.length<3)return;
    let weighted=0,total=0,why='',best=-Infinity;
    for(const [key,label] of features(i)){
      const v=traits.get(key);if(!v)continue;
      const power=v.importance*v.count/(v.count+2);
      weighted+=(v.sum/v.count-mean)*power;total+=power;
      if(power>best){why=label;best=power}
    }
    if(!total)return;
    const stars=Math.max(.5,Math.min(5,mean+weighted/(.8+total)));
    return {stars,why};
  }
  function penalty(i:{minutes?:number;genreIds?:number[]}){
    return Math.min(2,(i.genreIds??[]).reduce((n,g)=>n+(weights.get(g)??0),0)+(i.minutes&&i.minutes>120?short*.4:0));
  }
  return {groups,predict,mean,penalty};
}
export function together(a:number,b:number){return .75*Math.min(a,b)+.25*Math.max(a,b)}
export function localDate(){
  const today=new Date();
  return new Date(today.getTime()-today.getTimezoneOffset()*60000).toISOString().slice(0,10);
}
