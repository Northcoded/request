import type {Movie} from './deepCuts';

export type Story=Movie & {author?:string;style?:Record<string,string>;key:string};
export const adaptations:[string,string,number,string][]=[
  ['Pride and Prejudice','Jane Austen',4348,'Pride & Prejudice'],
  ['Frankenstein','Mary Shelley',3035,'Frankenstein'],
  ['Dracula','Bram Stoker',6114,'Bram Stoker’s Dracula'],
  ['The Time Machine','H. G. Wells',2135,'The Time Machine'],
  ['Alice’s Adventures in Wonderland','Lewis Carroll',12092,'Alice in Wonderland'],
  ['The Martian','Andy Weir',286217,'The Martian'],
  ['Dune','Frank Herbert',438631,'Dune'],
  ['The Shining','Stephen King',694,'The Shining'],
  ['The Handmaid’s Tale','Margaret Atwood',-69478,'The Handmaid’s Tale']
];

export const media=['movie','tv','book'];
const normal=(s:string)=>s.normalize('NFKD').toLowerCase().replace(/[^\p{L}\p{N}]+/gu,' ').trim();
const bits=[0,1,1,2,1,2,2,3,1,2,2,3,2,3,3,4];
function sourceLink(a:Story,b:Story){
  const book=a.kind==='book'?a:b,screen=a.kind==='book'?b:a;
  if(book.kind!=='book'||!screen.tmdb)return false;
  const author=normal(book.author??'').replaceAll(' ','');
  const title=normal(book.title);
  if(screen.kind==='movie'&&screen.tmdb==='426'&&['vertigo','d entre les morts','the living and the dead'].includes(title))
    return author.includes('boileau')&&author.includes('narcejac');
  return adaptations.some(([name,by,id])=>screen.kind===(id<0?'tv':'movie')&&screen.tmdb===String(Math.abs(id))
    &&normal(name)===title&&normal(by).replaceAll(' ','')===author);
}
// Directed editorial links. Similarity on its own never establishes influence.
function influence(a:Story,b:Story){
  if(a.kind!=='movie'||b.kind!=='movie')return;
  const homage=(i:Story)=>i.year===1976&&i.title==='Obsession'&&i.people?.some(([,name,job])=>name==='Brian De Palma'&&job.includes('Director'));
  if(a.tmdb==='426'&&homage(b))return 'Influenced by Vertigo';
  if(b.tmdb==='426'&&homage(a))return 'An influence on Obsession';
}
function plot(a?:string,b?:string){
  if(!a||!b||a.length!==b.length)return 0;
  let diff=0;
  for(let j=0;j<a.length;j++)diff+=bits[parseInt(a[j],16)^parseInt(b[j],16)];
  return Math.max(0,1-diff/(4*a.length)-.64)*9;
}
type Clue={id:string;label:string;points:number};
function clues(i:Story){
  const out:Clue[]=[];
  if(i.author)out.push({id:'author:'+normal(i.author),label:i.author,points:5});
  for(const [id,name,job] of i.people??[]){
    if(!id||!name)continue;
    const role=job.split(', ').find(t=>['Cinematography','Writer','Director','Cast','Music','Creator'].includes(t));
    if(role)out.push({id:role+id,label:role+' · '+name,points:role==='Cast'?1.6:4});
  }
  for(const k of (i.keywords??[]).slice(0,16)){
    const term=normal(k.name??'');
    if(term.length>2&&!['fiction','books','audiobooks','based on novel or book','accessible book','protected daisy','in library'].includes(term))
      out.push({id:'topic:'+term,label:k.name,points:2});
  }
  for(const [key,value] of Object.entries(i.style??{}))out.push({id:key+':'+value,label:'Ollama · '+value,points:1.5});
  for(const id of i.genreIds??[])out.push({id:'genre'+id,label:'Shared genre',points:.45});
  return [...new Map(out.map(c=>[c.id,c])).values()];
}
export function linkStories(seed:Story,pool:Story[],ratings:Map<string,number>,excluded:Set<string>){
  const traits=new Map<string,number>();
  const signals=new Set(clues(seed).map(c=>c.id));
  const name=normal(seed.title);
  for(const i of pool){
    const halves=ratings.get(i.key);
    if(halves)for(const c of clues(i))traits.set(c.id,(traits.get(c.id)??0)+(halves-6)/4);
  }
  const scored=[];
  for(const i of pool){
    if(i.key===seed.key||ratings.has(i.key)||excluded.has(i.key)||!i.poster||i.watched)continue;
    const source=sourceLink(seed,i);
    const inspired=influence(seed,i);
    const title=!source&&name.length>=3&&normal(i.title)===name&&i.kind!==seed.kind;
    const features=clues(i);
    const shared=features.filter(c=>signals.has(c.id)).sort((a,b)=>b.points-a.points);
    const similarity=plot(seed.plotCode,i.plotCode);
    if(!source&&!inspired&&!title&&!shared.length&&similarity<.35)continue;
    const personal=features.reduce((sum,c)=>sum+Math.tanh(traits.get(c.id)??0)*c.points,0);
    const why=source?(i.kind==='book'?'Source book':'Screen adaptation'):inspired?inspired:title?'Same title · possible adaptation':similarity>(shared[0]?.points??0)?'Similar plot · Ollama':shared[0]?.label;
    const rare=!!i.votes&&i.votes<(i.kind==='book'?500:1500);
    const score=similarity+shared.slice(0,5).reduce((sum,c)=>sum+c.points,0)+Math.tanh(personal/4)*2+(rare?.55:0);
    scored.push({item:{...i,tag:why,why},score,title,rare,source,inspired});
  }
  scored.sort((a,b)=>b.score-a.score);
  const other=scored.filter(s=>!s.title&&!s.source&&!s.inspired);
  const companion=other.find(s=>s.rare&&s.item.kind===seed.kind&&s.score>=2)??other.find(s=>s.score>=2&&s.item.kind===seed.kind)??other.find(s=>s.score>=2&&other.some(t=>t!==s&&t.item.kind===s.item.kind));
  return {confirmed:scored.filter(s=>s.source||s.inspired).map(s=>s.item),companion:companion?.item,adaptations:scored.filter(s=>s.title).slice(0,8).map(s=>s.item),
    rows:media.map(kind=>({kind,items:other.filter(s=>s!==companion&&s.item.kind===kind).slice(0,14).map(s=>s.item)}))};
}
