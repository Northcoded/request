// Synthetic held-out relevance. No household data or network access.
// All candidates have identical popularity, ratings and genres. Only the
// credited collaborator distinguishes the withheld favourites.
import assert from 'node:assert/strict';
import {build,defaults,mergeFilms,precompute,programme} from '../web/src/routes/deepCuts.ts';

const movie=(id,extra={})=>({kind:'movie',tmdb:String(id),id:'tmdb:movie:'+id,title:'Film '+id,
  rating:7.5,votes:450,year:1999,genreIds:[18],...extra});
const roles=['Writer','Cinematography','Music','Director','Studio'];
let hits=0,control=0,total=0;
for(const role of roles){
  const group=i=>role==='Studio'?{studio:'House '+i}:{people:[[i,'Person '+i,role]]};
  const pool=Array.from({length:100},(_,n)=>movie(n+1,group(1+n%10)));
  for(let target=1;target<=10;target++){
    const love=movie(101,group(target)),avoid=movie(102,group(1+target%10));
    const all=[...pool,love,avoid];
    const scored=precompute(all,[],[{...love,halves:10},{...avoid,halves:1}]);
    const watched=new Set(['101','102']);
    const rank=scores=>build(all,[],watched,[],defaults(),20000+target,scores).ranked.slice(0,5);
    const relevant=i=>1+(Number(i.tmdb)-1)%10===target;
    const picks=rank(scored);
    assert.ok(picks.every(i=>!watched.has(i.tmdb)&&(!relevant(i)||i.why.includes(love.title))),role);
    hits+=picks.filter(relevant).length;
    control+=rank(new Map()).filter(relevant).length;
    total+=5;
    assert.ok(scored.get(avoid.tmdb).points<0);
  }
}
assert.ok(hits/total>=.9&&hits-control>=total*.5);
const large=Array.from({length:5000},(_,n)=>movie(n+1,{votes:n+20,minutes:90,year:1970+n%45,link:n%2?'ready':undefined}));
const mixed=mergeFilms([large,large,[{...large[0],kind:'tv'}]]);
assert.equal(mixed.length,5000);
const start=performance.now();
const cached=precompute(mixed,[],[]);
const rank=(depth,more={})=>build(mixed,[],new Set(['2']),[['4',3,20000*86400]],{...defaults(),depth,...more},20000,cached);
const popular=rank(0),rare=rank(3),limited=rank(2,{novel:true,ready:true});
assert.ok(rare.ranked[0].votes<popular.ranked[0].votes);
assert.deepEqual(rare.ranked,rank(3).ranked);
const shown=limited.rows.flatMap(r=>r.items.map(i=>i.tmdb));
assert.equal(new Set(shown).size,shown.length);
assert.ok(shown.every(id=>Number(id)%2===0&&Number(id)>4));
const roll=programme(limited.ranked,'roulette',0);
assert.equal(new Set(roll.items.map(i=>i.tmdb)).size,3);
assert.notEqual(roll.items[0],programme(limited.ranked,'roulette',1).items[0]);
const pair=programme(limited.ranked,'pair',0);
assert.equal(pair.items.length,2);
assert.match(pair.note,/180 min/);
assert.equal(programme([movie(1),movie(2,{genreIds:[80]})],'pair',0).items.length,0);
console.log({syntheticPrecisionAt5:hits/total,unpersonalized:control/total,cases:total/5,films:large.length,elapsedMs:Math.round(performance.now()-start)});

// Predictions must respect conflicting preferences, evidence thresholds and feedback.
const {model,together}=await import('../web/src/routes/taste.ts');
const dramas=[1,2,3].map(n=>movie(n,{people:[[14,'Lee','Director']],countries:['CA']}));
const horrors=[4,5,6].map(n=>movie(n,{genreIds:[27],year:1964}));
const sample=[...dramas,...horrors];
const history=sample.map(i=>({...i,halves:dramas.includes(i)?10:2}));
const viewer=model(sample,history,[{reason:'shorter',card:{}},{reason:'genre',card:horrors[0]}]);
assert.equal(model(sample,history.slice(0,2)).predict(movie(7)),undefined);
assert.equal(viewer.groups.get('Directors')[0].label,'Lee');
assert.equal(viewer.groups.get('Countries')[0].label,'Canada');
assert.ok(viewer.predict(movie(7)).stars>viewer.predict(movie(8,{genreIds:[27]})).stars);
assert.ok(viewer.penalty({...horrors[0],minutes:145})>viewer.penalty(horrors[0]));
assert.ok(together(4,4)>together(5,2));
assert.equal(together(3,4),together(4,3));

const {neighbours,occasion,context,discovery,varied}=await import('../web/src/routes/taste.ts');
const flight={keywords:[{id:11,name:'flight'}],plotCode:'a'.repeat(192)};
const mystery=movie(97,{...flight,genreIds:[9648]}),comedy=movie(98,{...flight,genreIds:[35]});
const closest=neighbours([mystery]);
assert.equal(closest(comedy).source.title,mystery.title);
assert.equal(closest({...comedy,plotCode:'5'.repeat(192)}),undefined);
assert.equal(closest(movie(99)),undefined);
const disliked=model([mystery],[],[{reason:'dislike',card:mystery}]);
assert.ok(disliked.penalty(comedy)>0);
assert.equal(disliked.penalty(movie(85,{year:2005,genreIds:[9648]})),0);
assert.equal(context(new Date(2026,11,25,20)),'Friday night');
assert.equal(context(new Date(2026,11,27,14)),'Sunday afternoon');
assert.ok(occasion(mystery,'Late night')>occasion(mystery,'Friday night'));
assert.ok(discovery(movie(88,{votes:75}),4,0,'Any time')>discovery(movie(88,{votes:75000}),4,0,'Any time'));
assert.equal(varied([...dramas,...horrors],4)[1].tmdb,horrors[0].tmdb);
const now=2e9;
const examples=Array.from({length:10},(_,n)=>movie(n+20,{...flight,updated:n<5?now-365*86400:now,halves:n<5?2:10}));
const fresh=model(examples,examples,[],now);
assert.ok(fresh.predict(movie(88,flight)).stars>model(examples,examples.map(i=>({...i,updated:now})),[],now).predict(movie(88,flight)).stars);
assert.equal(fresh.trials,7);
assert.ok(fresh.mae>0);
assert.ok(fresh.groups.get('Combinations').some(v=>v.label.includes('flight')));
const uniform=model(examples,examples.map(i=>({...i,halves:9})),[],now);
assert.equal(uniform.predict(movie(81,flight)).confidence,'Strong');
assert.equal(fresh.predict(movie(81,flight)).confidence,'Tentative');
console.log('Temporal calibration, negative feedback, diversity, context and plot matching passed');

// Cross-format evidence must survive colliding TMDB numbers and missing vectors.
const {linkStories}=await import('../web/src/routes/storyLinks.ts');
const seed={...movie(80),key:'movie:80',title:'The Shore',style:{structure:'ensemble'}};
const book={key:'book:shore',kind:'book',title:'The Shore',poster:'cover',author:'J. Smith'};
const series={key:'tv:80',kind:'tv',tmdb:'80',title:'The Hill',poster:'art',style:{structure:'ensemble'}};
const film={...movie(81),key:'movie:81',poster:'cover',genreIds:[35],plotCode:'a'.repeat(64)};
const items=[seed,book,series,film];
const linked=linkStories(seed,items,new Map([[seed.key,10]]),new Set());
assert.equal(linked.adaptations[0].key,book.key);
assert.equal(linked.rows.find(i=>i.kind==='tv').items[0].key,series.key);
assert.equal(linked.companion,undefined);
const audio=linkStories({...book,plotCode:film.plotCode},items,new Map(),new Set([seed.key]));
assert.equal(audio.rows.find(r=>r.kind==="movie").items[0].key,film.key);
assert.equal(audio.adaptations.length,0);
assert.equal(linkStories(series,items,new Map([[seed.key,2]]),new Set()).rows.flatMap(r=>r.items).length,0);
const dune={...seed,tmdb:'438631',title:'Dune'};
const original={...book,title:'Dune',author:'Frank Herbert'};
const unrelated={...original,key:'another',author:'Someone Else'};
const works=linkStories(dune,[original,unrelated],new Map(),new Set());
assert.equal(works.confirmed[0].tag,'Source book');
assert.equal(works.adaptations[0].key,'another');
const homage={...film,title:'Obsession',year:1976,people:[[44,'Brian De Palma','Director']]};
assert.equal(linkStories({...seed,tmdb:'426'},[homage],new Map(),new Set()).confirmed[0].tag,'Influenced by Vertigo');
