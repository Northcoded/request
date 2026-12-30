import type {Shown} from './Shelf.svelte';

export type Movie=Omit<Shown,"book"> & {guest?:boolean;theatrical?:boolean;worth?:number;lists?:number;released?:string;genreIds?:number[];genres?:string[];minutes?:number;rating?:number;votes?:number;
  language?:string;countries?:string[];budget?:number;people?:[number,string,string][];
  keywords?:{id:number;name:string}[];via?:string;overview?:string;backdrop?:string;imdb?:string};
export type Film=Movie & {tmdb:string};

export type Catalogue={films:Film[];played:string[];visits:[string,number,number][]};
export const levels=['Familiar','Explore','Deep Cuts','Obscure','Absolute Wildcard'];
export const defaults=()=>({depth:2,unwatched:true,novel:false,ready:false,short:false,stars:0,decade:0,language:'',country:'',roll:0});
export type Options=ReturnType<typeof defaults>;
export function mergeFilms(groups:Movie[][]){
  const map=new Map<string,Film>();
  for(const group of groups)for(const i of group){
    if(i.kind!=='movie'||!i.tmdb||!i.title)continue;
    const old=map.get(i.tmdb);
    const film={...old,...i,tmdb:i.tmdb};
    if(old)for(const k of Object.keys(old) as (keyof Film)[])if(film[k]==null)Object.assign(film,{[k]:old[k]});
    map.set(i.tmdb,film);
  }
  return [...map.values()];
}
function noise(id:string,seed:number){
  let x=Number(id)^Math.imul(seed+1,0x9e3779b1);
  x=Math.imul(x^(x>>>16),0x7feb352d);
  x=Math.imul(x^(x>>>15),0x846ca68b);
  return ((x^(x>>>16))>>>0)/4294967296;
}
export function build(pool:Film[],seeds:Film[],played:Set<string>,visits:Catalogue['visits'],f:Options,day:number,ratings:{genreIds?:number[];halves:number}[]=[]){
  const weights=new Map<number,number>();
  for(const r of ratings)for(const g of r.genreIds??[])weights.set(g,(weights.get(g)??0)+r.halves-6);
  const exposure=new Map(visits.map(([id,count,last])=>[id,{count,last}]));
  const genres=new Map<number,string>(),crew=new Map<number,[string,string,number]>(),topics=new Map<number,string>();
  for(const seed of seeds){
    for(const id of seed.genreIds??[])genres.set(id,seed.title);
    for(const [id,,job] of seed.people??[])crew.set(id,[seed.title,job,seed.year??0]);
    for(const k of seed.keywords??[])topics.set(k.id,seed.title);
  }
  const date=new Date().toISOString().slice(0,10);
  const ranked=pool.filter(i=>!(f.unwatched&&(i.watched||played.has(i.tmdb)))&&
    !(f.novel&&exposure.has(i.tmdb))&&(!f.ready||i.link)&&(!f.short||i.minutes&&i.minutes<120)&&
    (!f.stars||Number(i.rating)>=f.stars)&&(!f.decade||Math.floor(Number(i.year)/10)*10===f.decade)&&
    (!f.language||f.language===i.language)&&(!f.country||i.countries?.includes(f.country))&&
    (!i.released||i.released<=date)&&(!i.year||i.year<=Number(date.slice(0,4)))).map(i=>{
      const votes=i.votes??0,score=i.rating??0;
      const overlap=i.genreIds?.filter(g=>genres.has(g))??[];
      const person=i.people?.find(([id])=>crew.has(id));
      const topic=i.keywords?.find(k=>topics.has(k.id));
      const cast=i.people?.find(([id,,job])=>job==='Cast'&&crew.get(id)?.[1]==='Cast');
      const director=i.people?.find(([id,,job])=>job.includes('Director')&&crew.get(id)?.[1].includes('Director'));
      const similar=Boolean(person||topic||i.via||overlap.length);
      const reason=person?person[1]+' · '+crew.get(person[0])?.[0]:topic?topic.name+' · '+topics.get(topic.id):
        i.via?({with_cast:'Shared cast',with_keywords:'Shared themes',with_crew:'Shared filmmakers'}[i.via]):
        overlap.length?'Like '+genres.get(overlap[0]):'';
      const evidence=votes/(votes+40);
      const consensus=Math.log2(1+(i.lists||0));
      const quality=(score-6)*evidence+(i.worth??0)*.35+consensus*(.25-f.depth*.14);
      const popularity=Math.log10(Math.max(1,votes));
      const band=votes?Math.abs(popularity-[4.4,3.6,2.65,1.7,2][f.depth]):2;
      const seen=exposure.get(i.tmdb);
      const penalty=seen?Math.min(5,1+Math.log2(seen.count))*(day-seen.last/86400<7?1:.5):0;
      const preference=(i.genreIds??[]).reduce((sum,id)=>sum+Math.tanh((weights.get(id)??0)/4),0);
      const affinity=preference/Math.sqrt(i.genreIds?.length||1)+(person?2:0)+(topic?1.4:0)+(i.via?1.2:0)+Math.min(2,overlap.length)*.45;
      const random=noise(i.tmdb,day+f.roll*313);
      const value=(f.depth===4?random*10:quality+affinity-band*1.65+random*(f.roll?4:1.4))-penalty;
      const text=[i.title,...(i.keywords??[]).map(k=>k.name),i.overview].join(' ').toLowerCase();
      return {i,value,votes,score,similar,reason,cast,director,random,text,seen};
    }).sort((a,b)=>b.value-a.value);
  const rows:{name:string;note:string;items:Film[]}[]=[];
  type Ranked=typeof ranked[number];
  const used=new Set<string>();
  function row(name:string,note:string,check:(r:Ranked)=>unknown,limit=10,list=ranked){
    const items:Film[]=[];
    for(const x of list){
      if(!check(x)||used.has(x.i.tmdb))continue;
      used.add(x.i.tmdb);
      items.push({...x.i,tag:x.i.guest?x.i.tag:x.reason||x.i.tag});
      if(items.length>=limit)break;
    }
    if(items.length)rows.push({name,note,items});
  }
  const has=(i:Film,...ids:number[])=>i.genreIds?.some(g=>ids.includes(g));
  const era=(i:Film,a:number,b:number)=>Number(i.year)>=a&&Number(i.year)<=b;
  const foreign=(x:Ranked)=>x.similar&&x.i.language&&x.i.language!==(seeds[0]?.language||'en');
  // Reserve scarce matches for the shelves that explain their connection.
  row('Guest collection','Selected films.',x=>x.i.guest,20);
  row('Before they were famous','Earlier roles from familiar faces.',x=>x.cast&&Number(x.i.year)+5<crew.get(x.cast[0])![2]||/with_cast/.test(x.i.via||'')&&Number(x.i.year)+5<Number(seeds[0]?.year),5);
  row('The director’s forgotten film','A familiar director, a much smaller audience.',x=>x.director&&x.votes>0&&x.votes<2500,5);
  row('The other movie that actor was in','Follow a cast member into a different story.',x=>x.cast||x.i.via==='with_cast',6);
  row('Made for $1 million and somehow incredible','Reported production budget up to $1M.',x=>x.i.budget&&x.i.budget<=1000000&&x.score>=7);
  row('Straight-to-video masterpieces','Direct-to-video picks and cult sequels.',x=>/direct.to.video|straight.to.video/.test(x.text));
  row('Small-town secrets and bad decisions','Trouble behind the picket fence.',x=>/small town|rural|small village/.test(x.text)&&has(x.i,9648,53,80,18));
  row('Movies that feel like a fever dream','Surreal worlds and unreliable memories.',x=>/surreal|hallucin|dream|psychedelic|nightmare/.test(x.text));
  row('You probably rented this in 1998','Weekend rentals from 1994–98.',x=>era(x.i,1994,1998));
  row('Forgotten HBO-era thrillers','Late-night cable energy, 1980–2002.',x=>era(x.i,1980,2002)&&has(x.i,53)&&x.votes<2000);
  row('Cult classics before they became cult classics','Oddball sci-fi, horror and comedy from the video era.',x=>era(x.i,1960,2000)&&has(x.i,878,27,35)&&x.votes<800);
  row('Under the radar in theatres','A second look at low-profile theatrical releases.',x=>x.i.theatrical&&x.votes>0&&x.votes<200);
  row('Movies that feel like a rainy Sunday','Slow mysteries, romances and old dramas.',x=>has(x.i,9648,10749)||has(x.i,18)&&Number(x.i.year)<1970);
  row('A different language, a familiar story','International matches for your favourites.',foreign);
  row('If you liked this, go deeper',seeds.length?'Connections to '+seeds[0].title:'Follow a film to discover connections.',x=>x.similar,12);
  row('Essential movies you’ve somehow missed','High ratings and a broad audience.',x=>x.votes>=1000&&x.score>=7.5&&!played.has(x.i.tmdb)&&!x.i.watched);
  row('Movies that deserve a second chance','Well-rated films you passed over at least twice.',x=>x.seen&&x.seen.count>=2&&x.score>=6.5&&!f.novel);
  row('Films with fewer than 1,000 ratings','At least 20 audience votes on TMDB.',x=>x.votes>=20&&x.votes<1000,14);
  // Lead with the dial ranking even when every candidate also fits a theme.
  const front=ranked.slice(0,Math.min(14,Math.max(1,Math.ceil(ranked.length/5))));
  const frontIds=new Set(front.map(x=>x.i.tmdb));
  for(const r of rows)r.items=r.items.filter(i=>!frontIds.has(i.tmdb));
  if(front.length)rows.unshift({name:levels[f.depth],note:'Picked from your current mix.',items:front.map(x=>({...x.i,tag:x.i.guest?x.i.tag:x.reason||x.i.tag}))});
  frontIds.forEach(id=>used.add(id));
  row('Wildcards','A detour from your usual picks.',x=>!x.similar,8,[...ranked].sort((a,b)=>b.random-a.random));
  row('Keep digging','More films from this mix.',()=>true,24);
  return {rows:rows.filter(r=>r.items.length),total:ranked.length};
}

// Parse exported histories locally. A title/year match is safe only when
// exactly one catalogue item matches. Never upload the user's file.
export function imports(text:string,pool:Film[]){
  const ids=new Set<number>();
  const valid=(v:unknown)=>{const id=Number(v);if(Number.isInteger(id)&&id>0&&id<=999999999)ids.add(id)};
  if(text.trimStart().startsWith('[')){
    const rows=JSON.parse(text);
    for(const r of rows)if(r?.movie||r?.type==='movie')valid((r.movie??r).ids?.tmdb);
  }else{
    const lines=text.trim().split(/\r?\n/);
    const split=(s:string)=>(s.match(/("(?:[^"]|"")*"|[^,]*)(,|$)/g)??[]).map(v=>v.replace(/,$/,'').replace(/^"|"$/g,'').replaceAll('""','"').trim().toLowerCase());
    const header=split(lines.shift()??'');
    const names=new Map<string,number>();
    for(const i of pool){
      if(!i.year)continue;
      const key=i.title.toLowerCase()+'|'+i.year;
      names.set(key,names.has(key)?0:Number(i.tmdb));
    }
    for(const line of lines){
      const row=split(line);
      const direct=row[header.indexOf('tmdb')];
      if(direct)valid(direct);
      else valid(names.get(row[header.indexOf('name')]+'|'+row[header.indexOf('year')]));
    }
  }
  return [...ids];
}
