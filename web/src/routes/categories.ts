
import type {Discovery} from './explore';
import {ages} from './ages.svelte';

export type Category={name:string;code:string;group?:string;path?:string};
export function credits(name:string){
  const found=/^(.+?) (starring|directed by) (.+)$/.exec(name);
  return found?{genre:found[1],path:'discover/'+(found[2]==='starring'?'cast':'director')+'?q='+encodeURIComponent(found[3])}:undefined;
}
type Candidate=Discovery & {genreIds?:number[];genres?:string[];language?:string;countries?:string[]};
const genre:Record<number,string>={
  28:'action',12:'adventure',16:'animation',35:'comedy',80:'crime',99:'documentary',18:'drama',
  10751:'family',14:'fantasy',36:'history',27:'horror',10402:'music',9648:'mystery',10749:'romance',
  878:'science fiction',53:'thriller',10752:'war',37:'western',10759:'action adventure',10762:'kids',
  10764:'reality',10765:'science fiction fantasy',10768:'war politics'
};
const region:Record<string,string>={
  African:'ZA NG KE EG GH MA',Asian:'JP KR CN HK TW IN TH ID VN',Australian:'AU',Belgian:'BE',British:'GB',
  Chinese:'CN HK TW',Dutch:'NL','Eastern European':'PL CZ SK HU UA RO BG',French:'FR',German:'DE',Greek:'GR',
  Indian:'IN',Irish:'IE',Italian:'IT',Japanese:'JP',Korean:'KR','Latin American':'MX BR AR CO CL PE',
  'Middle Eastern':'IR IL LB SA EG TR','New Zealand':'NZ',Russian:'RU',Scandinavian:'DK SE NO FI IS',
  'Southeast Asian':'TH ID PH MY SG VN',Spanish:'ES'
};
const tags:Record<string,string>={
  '115':'cult comedy crime late night','10147':'action crime comedy late night','9571':'teen cult comedy late night',
  '11282':'comedy late night','1092':'classic mystery thriller noir','963':'classic mystery crime noir','996':'classic crime thriller noir',
  '567':'classic mystery thriller','771':'family comedy slapstick','1585':'classic family drama','10719':'family comedy fantasy',
  '562':'action thriller','348':'alien science fiction horror creature','286217':'science fiction adventure drama',
  '62':'classic science fiction epic','137':'comedy romance fantasy','137113':'science fiction action alien','105':'science fiction adventure comedy',
  '694':'horror supernatural cult','141':'cult science fiction drama','578':'horror adventure shark creature','597':'romance epic drama',
  '22':'fantasy adventure action','4348':'period romance drama based on books','120467':'comedy adventure','546554':'mystery crime comedy',
  '210577':'psychological thriller mystery based on books','78':'cult science fiction thriller noir','264660':'science fiction thriller',
  '6114':'vampire horror romance','923':'zombie horror cult','-107113':'mystery comedy crime','-1920':'cult crime mystery drama',
  '-63639':'science fiction drama','-84977':'comedy drama','-83631':'comedy vampire horror mockumentary',
  '-66732':'science fiction horror teen','-33907':'period drama british','-19885':'crime mystery british','-42009':'science fiction thriller'
};
const terms:Record<string,RegExp>={
  'action & adventure':/action|adventure/,'sci-fi & fantasy':/sci.fi|science fiction|fantasy/,
  'sci-fi':/sci.fi|science fiction/,'gay & lesbian':/gay|lesbian|lgbt|queer/, 'film noir':/noir/,
  'children & family':/kids|family|children/,'comic book and superhero':/superhero|comic book/,
  'martial arts, boxing & wrestling':/martial arts|boxing|wrestling/,'sports & fitness':/sports?|fitness/,
  'slasher & serial killer':/slasher|serial killer/,'science & nature':/science|nature|wildlife/,
  'faith & spirituality':/faith|spiritual|religio/,'food & travel':/food|travel|chef/,
  'music & concert':/music|concert/,'travel & adventure':/travel|adventure/,'social & cultural':/social|cultur/,
  'deep sea':/ocean|deep sea|underwater|shark/,'creature features':/creature|monster|shark/,
  'witchcraft & the dark arts':/witch|wizard|witchcraft/,'stand-up':/stand.up/,'animal tales':/animal|dog|cat |horse/,
  'based on real life':/true story|based on (real|actual)|biograph/,'based on books':/based on (a |the )?(novel|book)|adaptation/,
  'period pieces':/period|victorian|regency/,'country & western\/folk':/country music|folk music/,
  'jazz & easy listening':/jazz|easy listening/,'rock & pop':/rock|pop music/,'urban & dance':/dance|hip.hop/,
  'late night':/late night|stoner|weed|marijuana/,'adult animation':/adult animation|animated sitcom/,
  'sports':/sport|football|baseball|boxing|basketball|soccer|hockey/,'spy':/spy|espionage|secret agent/,
  'military':/military|army|soldier|war\b/,'historical':/histor(y|ical)/,'kids':/kids|children|family/,
  'romantic':/romance|romantic/,'satirical':/satir/,'biographical':/biograph|biopic/,'political':/politic/,
};
export function inCategory(item:Candidate,name:string){
  const text=[item.title,item.overview,...(item.genres??[]),...(item.genreIds??[]).map(n=>genre[n]),
    item.tmdb&&item.kind!=='book'?tags[(item.kind==='tv'?'-':'')+item.tmdb]:''].join(' ').toLowerCase();
  const decade=/ from the (\d{4})s/i.exec(name);
  if(decade){
    if(!item.year||item.year<+decade[1]||item.year>=+decade[1]+10)return false;
    name=name.replace(decade[0],'');
  }
  const agesFor=/for Ages (\d+) to (\d+)/i.exec(name);
  if(agesFor){const age=ages.of(item);return item.kind==='movie'&&age!=null&&age>=+agesFor[1]&&age<=+agesFor[2]}
  if(/\bTV\b|Series|Miniseries/.test(name)&&item.kind!=='tv')return false;
  if(/\bMovies\b|Features/.test(name)&&item.kind!=='movie')return false;
  let label=name.replace(/\b(TV|Shows|Series|Movies)\b/g,'').trim();
  for(const [prefix,codes] of Object.entries(region)){
    if(!(label===prefix||label.startsWith(prefix+' ')))continue;
    if(!item.countries?.some(c=>codes.split(' ').includes(c))&&!text.includes(prefix.toLowerCase()))return false;
    label=label.slice(prefix.length).trim();
    break;
  }
  if(label.includes('Foreign')&&(!item.language||item.language==='en'))return false;
  if(label.includes('Classic')&&!(item.year&&item.year<1980)&&!text.includes('classic'))return false;
  let rest=label.toLowerCase().replace(/\b(foreign|classic|favorites)\b/g,'').replace(/comedies/g,'comedy')
    .replace(/documentaries/g,'documentary').replace(/mysteries/g,'mystery').replace(/dramas/g,'drama')
    .replace(/thrillers/g,'thriller').replace(/westerns/g,'western').replace(/cartoons/g,'animation')
    .replace(/mockumentaries/g,'mockumentary').replace(/screams/g,'horror').replace(/features/g,'').replace(/based on a book/g,'based on books').trim();
  for(const [key,test] of Object.entries(terms)){
    if(!rest.includes(key))continue;
    if(!test.test(text))return false;
    rest=rest.replace(key,'').trim();
  }
  return rest.split(/\s+/).filter(Boolean).every(word=>text.includes(word.length>3?word.replace(/s$/,''):word));
}
