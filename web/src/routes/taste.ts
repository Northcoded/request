import type {Film} from './deepCuts';

export type Mark={updated?:number;tmdb:string;halves:number;genreIds?:number[]};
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
  for(const [id,name,job] of f.people??[])if(job?.includes('Cinematography'))out.push(['lens'+id,name,'Cinematographers',1.4]);
  for(const k of (f.keywords??[]).slice(0,10))if(k.id&&k.name)out.push(['theme'+k.id,k.name,'Themes',1.15]);
  // Pair the strongest signals with genre and era. Bound work on cast-heavy films.
  const primary=out.filter(t=>['Genres','Decades'].includes(t[2])).slice(0,5);
  for(const a of out.slice(0,22))for(const b of primary){
    if(a[0]===b[0]||primary.includes(a)&&a[0]>b[0])continue;
    const [first,last]=a[0]<b[0]?[a,b]:[b,a];
    out.push([first[0]+'|'+last[0],first[1]+' × '+last[1],'Combinations',1.35]);
  }
  return out;
}

const bits=[0,1,1,2,1,2,2,3,1,2,2,3,2,3,3,4];
function unpack(code:string){
  return Uint8Array.from(code.split('').map(c=>parseInt(c,16)));
}
// Fraction of matching sign bits. Only compare vectors from the same model.
export function neighbours(seeds:Film[]){
  const refs=seeds.filter(s=>s.plotCode).slice(0,12).map(s=>({film:s,code:unpack(s.plotCode!)}));
  return (film:Film)=>{
    if(!refs.length||!film.plotCode)return;
    const code=unpack(film.plotCode);
    let best=.64,source:Film|undefined;
    for(const ref of refs){
      if(ref.film.tmdb===film.tmdb||code.length!==ref.code.length)continue;
      let distance=0;
      for(let j=0;j<code.length;j++)distance+=bits[code[j]^ref.code[j]];
      const similarity=1-distance/(code.length*4);
      if(similarity>best){best=similarity;source=ref.film}
    }
    if(source)return {source,weight:Math.min(1,(best-.64)*5)};
  };
}
export function context(now=new Date()){
  const hour=now.getHours(),day=now.getDay();
  if(hour>=22||hour<5)return 'Late night';
  if(day===5&&hour>=17)return 'Friday night';
  if(day===0&&hour>=12&&hour<18)return 'Sunday afternoon';
  return 'Any time';
}
export function occasion(i:Film,when:string){
  const has=(...ids:number[])=>i.genreIds?.some(id=>ids.includes(id));
  if(when==='Late night')return (has(27,9648,53,878)?.24:0)+(i.minutes&&i.minutes<100?.18:0);
  if(when==='Friday night')return has(35,28,12,80)?.34:0;
  if(when==='Sunday afternoon')return has(10751,16,99,10749)||i.year&&i.year<1980?.34:0;
  return 0;
}
type Evidence=Preference & {mass:number;weighted:number;low:number;high:number};
type Feedback={reason:string;card:{tmdb?:string;genreIds?:number[]}};
export function model(pool:Film[],marks:Mark[],feedback:Feedback[]=[],now=Date.now()/1000){
  const index=new Map(pool.map(i=>[i.tmdb,i]));
  const traits=new Map<string,Evidence>(),weights=new Map<number,number>(),avoid=new Map<string,number>();
  let short=0;
  for(const {reason,card} of feedback){
    if(reason==='shorter')short++;
    if(reason==='genre')for(const g of card.genreIds??[])weights.set(g,(weights.get(g)??0)+.45);
    if(reason==='dislike'){
      const film=index.get(card.tmdb??'')??{...card,tmdb:card.tmdb??'',title:'',kind:'movie',id:''};
      for(const [k,,group] of features(film))if(['Themes','Combinations','Directors'].includes(group))avoid.set(k,(avoid.get(k)??0)+.24);
    }
  }
  let sum=3*3.25,mass=3,count=0,bias=0,absolute=0,trials=0;
  function estimate(i:Film){
    if(count<3)return;
    const mean=sum/mass;
    let weighted=0,total=0,why='',best=-Infinity,support=0,conflict=0;
    for(const [key,label] of features(i)){
      const v=traits.get(key);
      if(!v||v.category==='Combinations'&&v.count<2)continue;
      const power=v.importance*v.mass/(v.mass+2);
      const effect=v.weighted/v.mass-mean;
      weighted+=effect*power;total+=power;
      support=Math.max(support,v.mass);
      conflict+=Math.min(v.low,v.high)*2/v.mass*power;
      if(power*(.25+Math.abs(effect))>best){why=label;best=power*(.25+Math.abs(effect))}
    }
    if(!total)return;
    const stars=Math.max(.5,Math.min(5,mean+weighted/(.8+total)+Math.max(-.45,Math.min(.45,bias/(trials+6)))));
    const confidence=conflict/total>.45||support<2?'Tentative':support>=5&&total>=1.4&&conflict/total<.2?'Strong':'Moderate';
    return {stars,why,confidence};
  }
  // Replay ratings in time order. A prediction never trains on its own answer.
  const ordered=marks.slice().sort((a,b)=>(a.updated??0)-(b.updated??0));
  for(const mark of ordered){
    const film=index.get(mark.tmdb)??{...mark,title:'',kind:'movie',id:mark.tmdb};
    const actual=mark.halves/2;
    const w=mark.updated ? .35+.65*2**(-Math.max(0,now-mark.updated)/(180*86400)):1;
    if(count>=ordered.length-60){
      const before=estimate(film);
      if(before){bias+=actual-before.stars;absolute+=Math.abs(actual-before.stars);trials++}
    }
    sum+=actual*w;mass+=w;count++;
    for(const [key,label,category,importance] of features(film)){
      const v=traits.get(key)??{label,category,importance,sum:0,count:0,mass:0,weighted:0,low:0,high:0};
      v.sum+=actual;v.count++;v.mass+=w;v.weighted+=actual*w;
      if(actual<=2.5)v.low+=w;
      if(actual>=3.5)v.high+=w;
      traits.set(key,v);
    }
  }
  const groups=new Map<string,Preference[]>();
  for(const v of traits.values()){
    if(v.weighted/v.mass<=3||v.category==='Combinations'&&v.count<2)continue;
    const list=groups.get(v.category)??[];list.push(v);groups.set(v.category,list);
  }
  const strength=(v:Preference)=>(v.sum-3*v.count)/(v.count+2);
  for(const values of groups.values())values.sort((a,b)=>strength(b)-strength(a));
  function penalty(i:{tmdb?:string;minutes?:number;genreIds?:number[];kind?:string}){
    if(i.kind&&i.kind!=='movie')return 0;
    let n=i.minutes&&i.minutes>120?short*.4:0;
    for(const g of i.genreIds??[])n+=weights.get(g)??0;
    if(avoid.size&&i.tmdb)for(const [key] of features(index.get(i.tmdb)??{id:'',kind:'movie',title:'',...i,tmdb:i.tmdb}))n+=avoid.get(key)??0;
    return Math.min(2,n);
  }
  return {groups,predict:estimate,mean:sum/mass,penalty,trials,mae:trials?absolute/trials:0};
}

// Penalize recent repetitions without permanently excluding a filmmaker or genre.
export function varied<T extends {genreIds?:number[];title:string;people?:Film['people'];year?:number}>(sorted:T[],limit:number){
  const recent:T[]=[],rest=sorted.slice(0,limit*4);
  while(recent.length<limit&&rest.length){
    let best=0,min=Infinity;
    for(let n=0;n<Math.min(rest.length,24);n++){
      const i=rest[n],director=i.people?.find(p=>p[2]?.includes('Director'))?.[0];
      let cost=n;
      for(const p of recent.slice(-5)){
        if(i.genreIds?.length&&i.genreIds[0]===p.genreIds?.[0])cost+=5;
        if(director&&p.people?.some(r=>r[0]===director&&r[2]?.includes('Director')))cost+=12;
        if(i.title.split(/:| \d+$/)[0]===p.title.split(/:| \d+$/)[0])cost+=16;
      }
      if(cost<min){min=cost;best=n}
    }
    recent.push(rest.splice(best,1)[0]);
  }
  return recent;
}
export function together(a:number,b:number){return .75*Math.min(a,b)+.25*Math.max(a,b)}
export function localDate(){
  const today=new Date();
  return new Date(today.getTime()-today.getTimezoneOffset()*60000).toISOString().slice(0,10);
}

export const rangeNames=['Safe bets','Familiar','Balanced','Hidden gems','Uncharted'];
export function discovery(i:Film,depth:number,fit:number,when:string){
  const novelty=i.votes?Math.max(-1,Math.min(1,3-Math.log10(i.votes))):0;
  const quality=i.rating&&i.votes?Math.max(-1,Math.min(1,i.rating-6.5))*i.votes/(i.votes+60):0;
  return fit*(1.4-depth*.25)+(depth-2)*.48*novelty+.28*quality+occasion(i,when);
}
