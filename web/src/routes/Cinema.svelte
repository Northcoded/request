<script module lang="ts">
import { rememberShelf, rotate } from './discoveryVisits';
import { cachedArt } from './shelfWindow';

  type Kept = {tab:string;age?:number;focused?:unknown;trail:unknown[];query:string;showSearch:boolean;y:number;rails:Record<string,number>};
  // Each place the person has been, by its number in the browser's history. Survives a visit to the audiobook side.
  const views:Kept[]=[];
</script>
<script lang="ts">
  import ReleaseChoice, {type Choice} from './ReleaseChoice.svelte';
  import Picture, {called, type Option} from './Picture.svelte';
  import TitleScores from './TitleScores.svelte';
  import TitleGenres from './TitleGenres.svelte';
  import TitleMoney from './TitleMoney.svelte';
  import TitleHonours from './TitleHonours.svelte';
  import TitleReview from './TitleReview.svelte';
  import TitleBill from './TitleBill.svelte';
  import Television from './Television.svelte';
  import type {Tracked} from './guide';
  import {guide,localDay,type Guide} from './guide';
  import Explore from './Explore.svelte';
  import Surprise from './Surprise.svelte';
  import {identity, connections, dailyRows} from './daily';
  import {hidden} from './hidden.svelte';
  import HideTitle from './HideTitle.svelte';
  import {once} from './titles';
  import {matches,emptyFilters,active,describe,queryFor} from './filters';
  import Connections from './Connections.svelte';
  import PlayLink from './PlayLink.svelte';
  import {mixes} from './explore';
  import DeepCuts from './DeepCuts.svelte';
  import {recommend} from './foryou';
  import {forYou,keyOf} from './foryou.svelte';
  import Viewer from './Viewer.svelte';
  import StoryLinks from './StoryLinks.svelte';
  import ProfileHub from './ProfileHub.svelte';
  import LogFilm from './LogFilm.svelte';
  import {genres as genreNumbers} from './filters';
  import {model,context,discovery} from './taste';
  import MovieStars from './MovieStars.svelte';
  import QuickRate from './QuickRate.svelte';
  import {quick,rateable} from './quick.svelte';
  import Verdict from './Verdict.svelte';
  import Chips from './Chips.svelte';
  import {credits,inCategory,type Category} from './categories';
  import TitlePage from './TitlePage.svelte';
  import Trailer from './Trailer.svelte';
  import Seasons from './Seasons.svelte';
  import Finished from './Finished.svelte';
  import Blurb from './Blurb.svelte';
  import TopBar from './TopBar.svelte';
  import CinemaSettings from './CinemaSettings.svelte';
  import { push, turnOn, deviceHeader } from './push';
  import { Popcorn, BellRing } from 'lucide-svelte';
  import TitleRun from './TitleRun.svelte';
  import TitleAir from './TitleAir.svelte';
  import TitleName from './TitleName.svelte';
  import Couch from './Couch.svelte';
  import Deck from './Deck.svelte';
  import Slide from './Slide.svelte';
  import Aisle from './Aisle.svelte';
  import Neon from './Neon.svelte';
  import WalkIn from './WalkIn.svelte';
  import Manage from './Manage.svelte';
  import { shop } from './shop.svelte';
  import Archive from './Archive.svelte';
  import Cinemania from './Cinemania.svelte';
  import Coming from './Coming.svelte';
  import DriveIn from './DriveIn.svelte';
  import {soonAt,type Kind as SoonKind,type Soon} from './soon.svelte';
  import ArchiveItem from './ArchiveItem.svelte';
  import Taped from './Taped.svelte';
  import {nameOf,shelvesAt,type Find,type Shelf as Tapes} from './archive.svelte';
  import Moods from './Moods.svelte';
  import Shelf, { type Row } from './Shelf.svelte';
  import Disc from './Disc.svelte';
  import { Cast } from './billing.svelte';
  import {bySeries,contents} from './series';
  import { Reels } from './downloads.svelte';
  import { ages } from './ages.svelte';
  import { gallery, pieceOf, ready } from './gallery.svelte';
  import { fade, fly } from 'svelte/transition';
  import { prefersReducedMotion } from 'svelte/motion';
  import { awardsAt, canDetail, discoverAt, fittingAt, follow, infoAt, libraryAt, loadInfo, loadLogo, reviewAt, scoresAt, shelfAt, type Filled, type Review, type Honour, type Info, type Scores } from './titles';
  import { onMount, tick, untrack } from 'svelte';
  import { ArrowLeft, Clapperboard, DoorOpen, Store as StoreIcon, Landmark, Search, Shuffle, X, Plus, Check, Play, Trash2, Hourglass, Pin, Star } from 'lucide-svelte';
  import { appFetch } from './session';
  import { along, arrive, picture, scene, sharpen } from './motion';
  import { colourOf, plain, type Colour } from './colour';
  import { archiveAddress,driveAddress, readAddress, tabAddress, titleAddress, type Place } from './address';
  import './cinema.css';
  import './title.css';
  import './motion.css';

  type Book = {id:string;title:string;author:string;reader:string;description:string;url:string;progress:number|null;finished:boolean;last_played:number;seconds:number};
  type Item = {guess?:boolean;home?:string;votes?:number;critics?:number;seasons?:number;ended?:boolean;pick?:boolean;progress?:number;watched?:boolean;language?:string;countries?:string[];id:string;title:string;year?:number;kind:string;genres?:string[];genreIds?:number[];overview?:string;poster?:string;backdrop?:string;link?:string;tmdb?:string;imdb?:string;author?:string;minutes?:number;rating?:number;book?:Book;tag?:string;age?:number;/** What it does in the banner of Home. */why?:string;/** Words from the book itself. */line?:string;going?:boolean;share?:number;season?:number};
  /** A book someone put on My list, and what the audiobook pages can be asked for. */
  type Saved = {id:string;title:string;author:string;year?:number;poster?:string};
  type Hear = {/** What is in Audiobookshelf is known, or it can't be. */known:boolean;akin?:{title:string;ids:string[]};saved:Saved[];lines:Record<string,string>;genre:(name:string)=>void};
  type JellyMatch = Pick<Item,'id'|'kind'|'tmdb'|'imdb'> & {link:string};
  let {start='Home',searching:lookingFor=false,openBook,books,hear,picks,modern,leave:leaveFor,streaming,movieRequests,showRequests=false,couch=false,problem,returning=false,heading=$bindable('')}:{
    heading?:string;
    returning?:boolean;
    start?:string;searching?:boolean;openBook:(id:string,title:string,author:string,year?:number,cover?:number)=>void;books:Book[];hear:Hear;modern:readonly (readonly unknown[])[];picks:readonly (readonly unknown[])[];leave:(to:string,title?:string,year?:number,from?:string)=>void;streaming:boolean;movieRequests:boolean;showRequests?:boolean;/** Ages are known, so shelves can be picked by them. */couch?:boolean;problem:string
  }=$props();
  const kept=untrack(()=>returning?views[window.history.state?.at]:undefined);
  let tab=$state(kept?.tab??untrack(()=>start)), query=$state(kept?.query??''), age=$state(kept?.age??0), showSearch=$state(kept?.showSearch??untrack(()=>lookingFor)), focused=$state.raw<Item|undefined>(kept?.focused as Item|undefined), input=$state<HTMLInputElement>();
  let loading=$state(true), searching=$state(false), warning=$state(''), listTrouble=$state('');
  let results=$state.raw<Item[]>([]), local=$state.raw<Item[]>([]), libraryPages=$state.raw<Item[][]>([]), gone=$state.raw<string[]>([]);
  let online=$state.raw<Record<string,Item[]>>({}), saved=$state.raw<Record<string,Item>>({});
  let hasTmdb=$state(false), hasJelly=$state(false), more=$state(false), page=0, paging=$state(false);
  let jellyLinks=$state.raw(new Map<string,string>()), availabilityWarning=$state(false);
  let availabilityRequest:AbortController|undefined;
  const storageKey='request.shelf.v1';
  const url='/api/v1/cinema/';
  const words=(s:string)=>s.normalize('NFD').replace(/[\u0300-\u036f]/g,'').toLowerCase();
  const hits=(i:Item,q:string)=>words([i.title,i.year,i.book?.author||i.author,i.book?.reader,...(i.genres||[])].join(' ')).includes(words(q));
  function keys(i:Pick<Item,'id'|'kind'|'tmdb'|'imdb'>) {
    return [i.id,...(i.tmdb?[i.kind+':tmdb:'+i.tmdb]:[]),...(i.imdb?[i.kind+':imdb:'+i.imdb]:[])];
  }
  function unique(xs:Item[],limit=100) {
    const found=new Set<string>(),out:Item[]=[];
    for(const i of xs){
      if(!i?.title || keys(i).some(k=>found.has(k)))continue;
      keys(i).forEach(k=>found.add(k));out.push(i);
      if(out.length>=limit)break;
    }
    return out;
  }
  const library=$derived(unique(libraryPages.flat(),1000000).filter(i=>!i.link||!gone.includes(i.link)));
  const known=$derived(new Map(library.flatMap(i=>keys(i).map(k=>[k,i] as const))));
  function enrich(i:Item):Item {
    const match=keys(i).map(k=>known.get(k)).find(Boolean);
    if(match)return {...i,...match,poster:match.poster||i.poster,backdrop:match.backdrop||i.backdrop};
    const link=keys(i).map(k=>jellyLinks.get(k)).find(Boolean);
    return link?{...i,link}:i;
  }
  const audio=$derived(books.map((b):Item=>({id:'book:'+b.id,title:b.title,kind:'book',overview:b.description,book:b,
    poster:'/api/v1/library/books/'+encodeURIComponent(b.id)+'/cover',minutes:Math.round(b.seconds/60),link:b.url})));
  const selection=(p:readonly unknown[]):Item=>({
    id:'pick:'+p[0],title:String(p[0]),author:String(p[1]),year:Number(p[3]),
    kind:'book',genres:[String(p[4])],poster:String(p[5]),overview:String(p[2]),line:hear.lines[String(p[0])]
  });
  const classics=$derived(picks.map(selection));
  const modernBooks=$derived(modern.map(selection));
  type Work = {key:string; title:string; author_name:string[]; first_publish_year?:number; cover_i?:number};
  let popular=$state.raw<Item[]>([]), releases=$state.raw<Item[]>([]);
  function workKey(i:Item){
    return words(i.title+' '+(i.author||i.book?.author||'')).replace(/[^\p{L}\p{N}]/gu,'');
  }
  function distinctBooks(items:Item[],exclude:Item[]=[]){
    const seen=new Set(exclude.map(workKey));
    return items.filter(i=>{
      const key=workKey(i);
      if(seen.has(key))return false;
      seen.add(key);return true;
    });
  }
  async function fetchBooks(shelf:string){
    const response=await appFetch('/api/v1/books/browse?shelf='+shelf,{signal:AbortSignal.timeout(15000)});
    if(!response.ok)return [];
    const works:Work[]=await response.json();
    return works.filter(w=>w.title&&w.author_name?.length&&w.cover_i&&w.cover_i>0&&
      w.first_publish_year&&w.first_publish_year>=2015&&w.first_publish_year<=new Date().getFullYear())
      .map((w):Item=>({id:w.key,title:w.title,author:w.author_name.join(', '),year:w.first_publish_year,
        kind:'book',poster:'/api/v1/books/cover/id/'+w.cover_i}));
  }
  const fresh=$derived(distinctBooks(popular,audio));
  const newBooks=$derived(distinctBooks(releases,[...audio,...fresh]));
  const staff=$derived(distinctBooks(modernBooks,[...audio,...fresh,...newBooks]));
  const bookRows=$derived([
    {name:'Trending on Open Library',items:fresh},
    {name:'New this year',items:newBooks},
    {name:'Modern favourites',items:staff},
  ]);
  const listening=$derived(audio.filter(i=>i.book?.progress&&!i.book.finished).sort((a,b)=>(b.book?.last_played||0)-(a.book?.last_played||0)));
  const bookPool=$derived(distinctBooks([...listening,...fresh,...newBooks,...staff,...audio,...classics]));
  const movies=$derived(unique([...(online.movies||[]).map(enrich),...library.filter(i=>i.kind==='movie'),...local.filter(i=>i.kind==='movie').slice(0,70).map(enrich)]));
  const shows=$derived(unique([...(online.series||[]).map(enrich),...library.filter(i=>i.kind==='tv'),...local.filter(i=>i.kind==='tv').slice(0,70).map(enrich)]));
  const comedies=$derived(unique([...(online.comedy||[]).map(enrich),...movies.filter(i=>i.genreIds?.includes(35)||i.genres?.includes('Comedy'))]));
  const vintage=$derived(unique([...(online.classics||[]).map(enrich),...movies.filter(i=>i.year&&i.year<=1960)]));
  const tapes=$derived(unique([...movies,...comedies,...vintage]).filter(hidden.visible));
  const later=$derived(hear.saved.map((b):Item=>({id:b.id,kind:'book',title:b.title,author:b.author,year:b.year,poster:b.poster})));
  // One list for everything: what to watch, then what to hear.
  const watchlist=$derived([...Object.values(saved).map(enrich).reverse(),...later]);
  const inventory=$derived([...library,...bookPool,...movies,...shows,...tapes,...local]);
  let nearby=$state.raw<Item[]>([]);
  const searchItems=$derived(query.trim()?unique([
    ...results.map(enrich),...nearby.map(enrich),...inventory.filter(i=>hits(i,query.trim())).map(enrich)
  ],120):[]);
  // The page shows at once with what is already known. The rest lands in space kept for it.
  let review=$state.raw<Review|null>(null), honours=$state.raw<Honour[]>([]), info=$state.raw<Info>(), scores=$state.raw<Scores>(), detailing=$state(false), trail=$state.raw<Item[]>((kept?.trail??[]) as Item[]);
  const subject=$derived(focused&&canDetail(focused)?focused.kind+'/'+focused.tmdb:'');
  $effect(()=>{
    const key=subject;
    info=undefined;scores=undefined;honours=[];review=null;detailing=!!key;
    if(!key)return;
    const [kind,tmdb]=key.split('/'), stops:(()=>void)[]=[], done=()=>{detailing=false};
    let begun=false;
    // Each part may come twice: what is known already, and what changed since.
    stops.push(follow(infoAt({kind,tmdb}),found=>{
      info=found;
      if(begun)return;
      begun=true;
      stops.push(follow(reviewAt({kind,tmdb}),r=>review=r));
      if(!found.imdb)return done();
      // Wikidata can take a few seconds. The plain count stands in until the names arrive.
      stops.push(follow(awardsAt(found.imdb),h=>honours=h),follow(scoresAt(found.imdb),s=>{scores=s;done()},done));
    },done));
    return ()=>{for(const stop of stops)stop()};
  });
  let ahead:ReturnType<typeof setTimeout>|undefined;
  // A pointer crossing a shelf or a finger scrolling past shouldn't start a download.
  function prepare(i:Item){
    clearTimeout(ahead);
    const network=(navigator as Navigator&{connection?:{saveData?:boolean;effectiveType?:string}}).connection;
    if(i.kind==='book'||network?.saveData||network?.effectiveType?.includes('2g'))return;
    ahead=setTimeout(()=>{
      if(document.hidden)return;
      const full=enrich(i);
      void picture(full.backdrop||full.poster,true,0);
      if(canDetail(full))void loadInfo(full).then(v=>loadLogo(full,v)).catch(()=>{});
    },110);
  }
  onMount(()=>()=>clearTimeout(ahead));
  // The wall behind Settings is made of whatever is on the shelves.
  const posters=$derived([...library,...movies,...shows,...tapes].filter(hidden.visible).map(i=>i.poster).filter((p):p is string=>!!p).slice(0,28));
  let formats=$state<string[]>([]),topic=$state('');
  const exploring=$derived(tab==='Explore');
  let inspiration=$state.raw<Item|undefined>();
  let adviceKind=$state(''), adviceGroup=$state(''), moreLists=$state(false);
  const advising=$derived(tab==='For you');
  const linking=$derived(advising&&adviceKind==='connections');
  let starts=$state<Record<number,string>>({});
  const profilePage=$derived(advising&&adviceKind==='profile');

  const rated=$derived(advising&&adviceKind==='rated');
  const deep=$derived(advising&&adviceKind==='deep');
  const moods=$derived(exploring||advising||tab==='Video Store'||tab==='Walk in'?mixes(unique(inventory,2000),enrich).map(r=>({...r,items:r.items.filter(hidden.visible)})).filter(r=>r.items.length):[]);
  let categories=$state.raw<Category[]>([]),lists=$state.raw<Category[]>([]),selectionRows=$state.raw<Item[]>([]);
  let listStatus=$state(''),fetchStatus=$state(''),attempt=$state(0);
  const directory=$derived([...lists,...categories]);
  const category=$derived(directory.find(c=>c.code===topic));
  $effect(()=>{
    if(!exploring)return;
    void import('./categories.json').then(m=>categories=m.default);
    return follow<{configured:boolean;lists:Category[]}>('cinema/curated',data=>{
      lists=data.lists.map(l=>({...l,code:'mdb:'+l.path}));
      listStatus=data.configured?'':'Connect MDBList in Settings to load these lists.';
    },()=>listStatus='MDBList directory unavailable.');
  });
  $effect(()=>{
    const pick=category,revision=attempt;
    const path=pick?.path?'curated/'+pick.path:pick&&credits(pick.name)?.path;
    if(!path){selectionRows=[];fetchStatus='';return}
    if(!exploring||focused)return;
    if(path!==lastSelection){selectionRows=[];lastSelection=path}
    fetchStatus=untrack(()=>selectionRows.length)?'':'Loading titles…';
    return follow<Item[]>('cinema/'+path,data=>{
      selectionRows=data;fetchStatus='';
    },e=>fetchStatus=String(e)==='Error: 503'?'This source needs a provider key.':'This list is unavailable.');
  });
  let lastSelection='';
  const candidates=$derived(unique([...inventory,...moods.flatMap(m=>m.items)],2000));
  $effect(()=>{if(exploring&&couch&&category?.name.includes('for Ages'))ages.want(candidates)});
  let applied=$state.raw(emptyFilters()),remote=$state.raw<Item[]>([]),mixStatus=$state('');
  $effect(()=>{
    const f=applied;
    if(!exploring||focused)return;
    remote=[];mixStatus='';
    if(!active(f))return;
    const paths=['movie','tv'].filter(k=>!formats.length||formats.includes(k)).map(k=>queryFor(k,f)).filter(Boolean);
    if(!paths.length)return;
    let live=true;
    mixStatus='Finding matches…';
    void Promise.allSettled(paths.map(p=>once<Item[]>(p))).then(results=>{
      if(!live)return;
      remote=results.flatMap(r=>r.status==='fulfilled'?r.value:[]);
      mixStatus=results.some(r=>r.status==='rejected')?'Some online results are unavailable.':'';
    });
    return ()=>{live=false};
  });
  const exploreRows=$derived.by(()=>{
    if(!exploring)return [];
    if(active(applied)){
      const items=unique([...remote.map(enrich),...inventory.filter(i=>matches(i,applied))]
        .filter(i=>hidden.visible(i)&&(!formats.length||formats.includes(i.kind))));
      return items.length?[{name:'Your mix',note:describe(applied),items}]:[];
    }
    const person=category&&credits(category.name);
    const items=category?.path?unique(selectionRows.map(enrich)):person?
      unique(selectionRows.filter(i=>inCategory(i,person.genre)).map(enrich)):
      category?candidates.filter(i=>inCategory(i,category.name)):[];
    const rows=category?[{name:category.name,note:category.path?'MDBList · '+category.path.split('/')[0]:person?'TMDB credits':'Matches in your catalogue',items}]:moods;
    return rows.filter(r=>!!category||!topic||r.name===topic).map(r=>({...r,items:r.items.filter(i=>hidden.visible(i)&&(!formats.length||formats.includes(i.kind)))})).filter(r=>r.items.length);
  });
  /** What someone is looking for at the Internet Archive. */
  let archiveQuery=$state(''), archiveKind=$state(''), archiveView=$state('');
  /** A whole copy of the film on screen. */
  let heldCopy=$state.raw<Find>();
  // The household's own store: which part of the office, and which list is being bought from.
  let officePart=$state(''), officeList=$state('');
  const managing=$derived(tab==='My store');
  $effect(()=>{if(tab==='Video Store'&&!shop.view)void shop.load()});
  const rental=(f:{id:number;title:string;year?:number;poster?:string|null})=>void detail({id:'tmdb:movie:'+f.id,kind:'movie',tmdb:String(f.id),title:f.title,year:f.year,poster:f.poster??undefined});
  const archiving=$derived(tab==='Archive');
  // What comes out later. The page shows all of it, and four tabs have a shelf of what is next.
  const looking=$derived(tab==='Coming soon'), parked=$derived(tab==='Drive-in'), guiding=$derived(tab==='Cinemania');
  let driveFilm=$state('');
  let soon=$state.raw<Record<SoonKind,Soon[]>>({movie:[],tv:[],book:[]}), soonLeft=$state(3), soonTrouble=$state(false);
  const soonKinds=$derived<string>(looking||tab==='Home'?'movie,tv,book':tab==='Movies'?'movie':tab==='TV Shows'?'tv':tab==='Audiobooks'?'book':'');
  $effect(()=>{
    const kinds=soonKinds.split(',').filter(Boolean) as SoonKind[];
    if(!kinds.length)return;
    soonLeft=kinds.length;soonTrouble=false;
    const stops:(()=>void)[]=[];
    // What is on the page already comes first.
    const later=setTimeout(()=>{for(const k of kinds)stops.push(follow(soonAt(k),v=>{soon={...soon,[k]:v};soonLeft--},()=>{soonTrouble=true;soonLeft--}))},looking?0:900);
    return ()=>{clearTimeout(later);stops.forEach(s=>s())};
  });
  function soonRow(...kinds:SoonKind[]):Line[]{
    const day=localDay(), all=kinds.flatMap(k=>soon[k]).filter(i=>i.day>=day);
    // Books by people on these shelves already are worth a place, wherever their day falls.
    const items=all.toSorted((a,b)=>Number(!!b.yours)-Number(!!a.yours)||a.day.localeCompare(b.day)).slice(0,18).sort((a,b)=>a.day.localeCompare(b.day));
    return items.length>3?[{name:'Coming soon',items:items.map((i):Item=>({...i,tag:[new Date(i.day+'T12:00').toLocaleDateString([],{month:'short',day:'numeric'}),i.tag].join(' · ')})),
      look:kinds.length===1&&kinds[0]==='book'?'square':undefined,more:{label:'See all',go:()=>{adviceKind=kinds.length===1?kinds[0]:'';switchTo('Coming soon')}}}]:[];
  }
  const soonHas=(i:Soon)=>i.kind==='tv'?!!subscription(i):!!premiere(i);
  async function soonWant(i:Soon){
    // Only what is new. The page of the show offers the older seasons.
    if(i.kind==='tv')skipOlder[i.id]=true;
    await waitFor(i,i.kind==='tv');
  }
  async function soonStop(i:Soon){const w=i.kind==='tv'?subscription(i):premiere(i);if(w)await done(i,w)}
  const inside=$derived(tab==='Walk in');
  /** What someone could bring to the store from home. */
  const shelfFilms=$derived(inside||managing?library.filter(i=>i.kind==='movie'&&i.tmdb&&i.year).map(i=>({id:Number(i.tmdb),title:i.title,year:i.year,poster:i.poster,genres:i.genreIds})).slice(0,2000):[]);
  const store=$derived(tab==='Video Store'||inside||managing), reading=$derived(tab==='Audiobooks');
  // The youngest on the couch decides what these two tabs show. Until the shelves for that age are in, the old ones stay.
  const aisle=$derived(tab==='TV Shows'?'tv':'movie'), aged=$derived(couch&&(tab==='Movies'||tab==='TV Shows')?age:0);
  let fitted=$state.raw<{kind:string;age:number;rows:Filled[]}>(), unfit=$state(false), retry=$state(0);
  const fit=$derived(aged&&fitted?.kind===aisle?fitted:undefined), turning=$derived(!!aged&&!unfit&&fit?.age!==aged);
  $effect(()=>{
    const kind=aisle, n=aged;
    void retry;
    unfit=false;
    if(!n)return;
    return follow(fittingAt(kind,n),rows=>{ages.learn(rows.flatMap(r=>r.items));fitted={kind,age:n,rows}},()=>unfit=true);
  });
  // Older arrivals in Jellyfin count too, so all of it is read once an age is chosen.
  $effect(()=>{if(aged&&more&&!paging&&page<30)untrack(()=>void nextPage())});
  const suits=(i:Item,n:number)=>(ages.of(i)??99)<=n;
  const fitting=$derived(fit?library.filter(i=>i.kind===aisle&&suits(i,fit.age)):[]);
  const pool=$derived(fit?[...fit.rows.flatMap(r=>r.items).map(enrich),...fitting]:reading?bookPool:tab==='TV Shows'?shows:tab==='My list'?watchlist:movies);
  // A tab opens with five titles. They are picked once the main list is in, and stay for the visit.
  // Whatever arrives later joins the shelves.
  let arriving=$state(false), scrolled=$state(false);
  onMount(()=>{
    const look=()=>{scrolled=window.scrollY>24};
    look();
    window.addEventListener('scroll',look,{passive:true});
    return ()=>window.removeEventListener('scroll',look);
  });
  let filled=$state.raw<Record<string,Filled>>({});
  let listed=$state.raw<Record<string,boolean>>({}), pinned=$state.raw<Record<string,Item[]>>({}), turned=$state<Record<string,number>>({});
  const list=$derived(tab==='Home'?'home':advising?'advice':reading?'books':tab==='TV Shows'?'series':tab==='My list'||archiving||looking||parked||guiding?'':'movies');
  // What someone is listening to belongs up front, so Home and Audiobooks wait a moment for that too.
  const choosing=$derived(arriving||(!focused&&!store&&!!list&&(!listed[list]||(tab==='Home'||reading)&&!hear.known&&!listed.late)));
  // The same film has one ID from TMDB and another once it is found in Jellyfin.
  const who=(i:Item)=>canDetail(i)?i.kind+'/'+i.tmdb:i.id;
  const slot=$derived(tab+(fit?.age??''));
  const pictured=(i:Item)=>i.kind==='book'?!!i.poster:!!i.backdrop;
  const five=(from:Item[])=>{from=from.filter(hidden.visible);const good=from.filter(pictured);return (good.length?good:from).slice(0,5)};
  /** One from each list, never the same title twice. */
  function oneOfEach(from:[string,Item[]][],rest:Item[]):Item[]{
    const same=(i:Item)=>i.kind==='book'?workKey(i):who(i), took=new Set<string>(), out:Item[]=[];
    const take=(i:Item|undefined,why?:string)=>{if(i&&!took.has(same(i))&&out.length<5){took.add(same(i));out.push({...i,why})}};
    for(const [why,items] of from)take(items.find(i=>pictured(i)&&!took.has(same(i))),why);
    for(const i of rest)take(i);
    return out;
  }
  const dayNo=()=>Math.floor(Date.now()/864e5), turnBy=<T,>(items:T[],n:number)=>items.length?[...items.slice(n%items.length),...items.slice(0,n%items.length)]:[];
  /** Home shows one of everything: what is ready, what is new, a show and something to listen to. */
  function varied():Item[]{
    const news=filled['at-home']?.items.map(enrich)??[], heard=listening[0]??fresh[0];
    const seen=oneOfEach([['Ready to watch',playable.filter(hidden.visible)],['New at home',news.filter(hidden.visible)],['New in Jellyfin',library.filter(hidden.visible)],['Everyone’s watching',rotate('banner/Home',shows.filter(i=>!i.link),who).concat(shows).filter(hidden.visible)]],
      [...[...news,...movies,...library].filter(pictured),...movies].filter(hidden.visible));
    return [...seen.slice(0,heard?4:5),...(heard?[{...heard,why:listening[0]?'Keep listening':'Trending audiobook'}]:[])];
  }
  const spoken=()=>oneOfEach([['Keep listening',listening],['Waiting on your shelf',turnBy(audio.filter(i=>!i.book?.progress&&!i.book?.finished),dayNo())],
    ['Trending',fresh],['New this year',newBooks],['A classic',turnBy(classics,dayNo())]],bookPool);
  const deck=$derived.by(()=>{
    if(linking||profilePage||rated||deep||focused||store||exploring||archiving||looking||parked||guiding||choosing||tab==='Settings')return [];
    const picks=pinned[slot]??(tab==='Home'?varied():advising?advice.filter(pictured).slice(0,5):reading?spoken():five(fit||tab==='My list'?pool:rotate('banner/'+slot,pool,who)));
    // It stays when a newer list no longer has it.
    return picks.filter(i=>hidden.visible(i)&&!(advising&&(forYou.taste[identity(i)]==='seen'||forYou.scores.has(identity(i))||forYou.rejected.has(identity(i))||likes.has(identity(i))))).map(pick=>({...enrich(pick),why:pick.why,key:who(pick)}));
  });
  $effect(()=>{
    const now=deck, place=slot;
    if(now.length&&!fit&&tab!=='My list'&&!advising)rememberShelf('banner/'+place,now.map(who));
    if(now.length&&untrack(()=>turned[place])>=now.length)turned[place]=0;
    if(now.length&&!untrack(()=>pinned[place]))pinned={...untrack(()=>pinned),[place]:now};
  });
  const spotlight=$derived(focused?enrich(focused):deck[turned[slot]??0]);
  const inList=(name:string)=>{if(!listed[name])listed={...listed,[name]:true}};
  const short=(i:Item)=>!!i.minutes&&i.minutes<90;
  type Line=Row<Item>&{/** Someone's own, rather than something to discover. */own?:boolean};
  const extra=(name:string,look?:Line['look']):Line[]=>filled[name]?[{name:filled[name].name,items:filled[name].items.map(enrich),look}]:[];
  // Ten are a top ten. With fewer, they simply join the rest.
  const best=(shelf:string,kind:string)=>{const all=(online[shelf]||[]).filter(i=>i.kind===kind);return all.length<10?[]:all.slice(0,10).map(enrich)};
  const tenMovies=$derived(best('movies','movie')), tenShows=$derived(best('series','tv'));
  const besides=(items:Item[],ten:Item[])=>{const has=new Set(ten.map(who));return items.filter(i=>!has.has(who(i)))};
  const discoveryRows=new Set(['Movies to explore','Series to explore','Shows everyone’s watching',
    'A little mystery','Late Night Comedies','Classic cinema','Under 90 minutes','New this year',
    'Trending audiobooks','Modern favourites','Comedy aisle','From the vault','The back wall','New at home']);
  const rotates=(row:Line)=>!focused&&!query.trim()&&!aged&&!row.own&&row.look!=='ten'&&
    (discoveryRows.has(row.name)||(exploring&&!category&&!active(applied)));
  let watchedKeys=$state.raw<string[]>([]),suggestions=$state.raw<Item[]>([]),previously=$state.raw(new Set<string>()),uhd=$state.raw<string[]>([]);
  const visitDate=new Date();
  onMount(()=>{
    const ctrl=new AbortController();
    void get<{watched?:string[];cards:Item[];seen:string[];uhd:string[]}>('insights',ctrl.signal).then(r=>{
      if(Array.isArray(r.cards)&&Array.isArray(r.seen)&&Array.isArray(r.uhd)){
        watchedKeys=r.watched??[];suggestions=r.cards;previously=new Set(r.seen);uhd=r.uhd;
      }
    }).catch(()=>{});
    return ()=>ctrl.abort();
  });
  const combined=$derived.by(()=>{
    const records=new Map(suggestions.map(i=>[identity(i),i]));
    return unique([...movies,...shows,...bookPool,...(filled['at-home']?.items??[]),...playable,...suggestions,...library,...subscriptions],3000)
      .map(i=>{
        const extra=records.get(identity(i));
        if(!extra)return enrich(i);
        return {...enrich(i),...extra,poster:i.poster||extra.poster,backdrop:i.backdrop||extra.backdrop,
          genres:extra.genres?.length?extra.genres:i.genres,minutes:extra.minutes||i.minutes,overview:i.overview||extra.overview};
      });
  });
  const pairs=$derived(connections(combined,(card)=>enrich(card as Item)));
  const readyNow=$derived.by(()=>{
    const broken=new Set(watching.filter(w=>w.lost||w.state==='repairing').map(w=>(w.kind==='movie'?'movie':'tv')+':tmdb:'+w.tmdb));
    return combined.filter(i=>i.link&&!i.watched&&!i.book?.finished&&hidden.visible(i)&&!broken.has(identity(i)));
  });
  const likes=$derived.by(()=>{
    if(forYou.viewer!==1)return forYou.logged;
    const likes=new Set([...library.filter(i=>i.watched||i.progress),...audio.filter(i=>i.book?.finished||i.book?.progress),...subscriptions].map(identity));
    for(const key of forYou.logged)likes.add(key);
    for(const key of watchedKeys)likes.add(key);
    for(const w of watching)if(w.watched&&w.tmdb)likes.add((w.kind==='movie'?'movie':'tv')+':tmdb:'+w.tmdb);
    return likes;
  });
  // What is popular, and the books, count as lists of their own next to the ones Request reads.
  const advice=$derived.by(()=>{
    // The page is built ahead of time. Picks from before the lists are in would be the wrong ones, with buttons that don't work yet.
    if(!forYou.known||!advising&&tab!=='Home')return [];
    const cards=new Map<string,Item>([...forYou.cards].map(([k,v])=>[k,v as Item]));
    const own=([['Trending this week',[...movies.filter(i=>i.votes).slice(0,20),...shows.filter(i=>i.votes).slice(0,20)]],['Trending audiobook',fresh],
      ['New audiobook this year',newBooks],['Modern favourite',staff],['A classic',classics]] as [string,Item[]][]).map(([short,items])=>({id:short,name:short,short,group:'Now',note:'',total:items.length,
        picks:items.map((i,n)=>{const k=identity(i);if(!cards.has(k))cards.set(k,i);return [k,n] as [string,number]})}));
    const known=new Set([...forYou.rejected,...forYou.with('seen'),...audio.map(identity),...watchlist.map(identity)]);
    const preferences=model([...cards.values()].filter((i):i is Item & {tmdb:string}=>i.kind==='movie'&&!!i.tmdb),forYou.films,Object.values(forYou.profile.reasons));
    const slot=context(),depth=forYou.depth;
    const boost=(i:import('./deepCuts').Movie)=>{
      if(i.kind!=='movie'||!i.tmdb)return 0;
      const film={...i,tmdb:i.tmdb};
      return discovery(film,depth,(preferences.predict(film)?.stars??preferences.mean)-preferences.mean,slot);
    };
    return recommend<Item>(cards,[...forYou.lists,...own],[...forYou.ratings,...combined],{boost,penalty:preferences.penalty,scores:forYou.scores,likes,more:forYou.with('more'),hidden:hidden.keys,known,seen:previously},dayNo()).map(i=>({...enrich(i),tag:i.tag,why:i.why,worth:i.worth,on:i.on}));
  });

  const advised=$derived(advice.filter(i=>!adviceKind||i.kind===adviceKind));
  const adviceGroups=$derived([...new Set(forYou.lists.filter(l=>l.picks.length).map(l=>l.group))]);
  /** The lists themselves, the ones that suit this household best first. */
  const listRows=$derived.by(()=>{
    if(!advising)return [];
    const rows=forYou.lists.filter(l=>l.picks.length&&(!adviceGroup||l.group===adviceGroup)).map(l=>{
      const items=advised.filter(i=>i.on.includes(l.id));
      const best=items.slice(0,5);
      return {group:l.group,worth:best.reduce((n,i)=>n+i.worth,0)/(best.length||1),row:{name:l.name,items:items.map(i=>({...i,tag:undefined}))}};
    }).filter(r=>r.row.items.length>2);
    if(['Decades','Best of the year'].includes(adviceGroup))return rows.map(r=>r.row);
    rows.sort((a,b)=>b.worth-a.worth);
    if(adviceGroup)return rows.map(r=>r.row);
    // One from each corner is enough to start with.
    const had=new Set<string>();
    return rows.filter(r=>!had.has(r.group)&&had.add(r.group)).map(r=>r.row);
  });
  const personalized=$derived.by(()=>{
    if(!advising||adviceGroup)return [];
    const rows=dailyRows(combined,likes,hidden.keys,previously,uhd,visitDate,forYou.scores);
    const daily=moods[Math.floor(visitDate.getTime()/86400000)%moods.length];
    if(daily)rows.splice(1,0,{...daily,name:'Today · '+daily.name});
    rows.push({name:'Books better than the movie',items:pairs.filter(p=>p.screen.kind==='movie').map(p=>p.book)});
    rows.push({name:'From page to screen',items:pairs.flatMap(p=>[p.book,p.screen])});
    return rows.map(r=>({...r,items:r.items.filter(i=>(!adviceKind||i.kind===adviceKind)&&!forYou.rejected.has(identity(i))&&!forYou.scores.has(identity(i)))}));
  });
  const shelves=$derived.by(()=>{
    let rows:Line[]=[];
    if(query.trim()){
      // The one they meant comes first and large, then each kind on a shelf of its own.
      const kinds:Line[]=[{name:'Movies',items:searchItems.filter(i=>i.kind==='movie')},{name:'TV Shows',items:searchItems.filter(i=>i.kind==='tv')},
        {name:'Audiobooks',items:heardOf,more:{label:'Every source',go:()=>leave('Browse',query.trim())}}];
      if(reading)kinds.unshift(kinds.pop()!);
      const q=words(query.trim()), all=kinds.flatMap(k=>k.items);
      const top=all.find(i=>words(i.title)===q)??(q.length>3?all.find(i=>words(i.title).startsWith(q)):undefined);
      rows=[...(top?[{name:'Top match',items:[top]}]:[]),...kinds.map(k=>({...k,items:k.items.filter(i=>i!==top)}))];
    }
    else if(focused?.kind==='archive'||(archiving||looking||parked||guiding)&&!focused)rows=[];
    else if(focused){
      const related=focused.kind==='tv'?shows:focused.kind==='book'?bookPool:tapes;
      const ids=keys(focused);
      const similar=related.filter(i=>!keys(i).some(k=>ids.includes(k)));
      const common=similar.filter(i=>i.genreIds?.some(g=>focused?.genreIds?.includes(g))||i.genres?.some(g=>focused?.genres?.includes(g)));
      const matched=pairs.filter(p=>p.screen.tmdb===focused?.tmdb&&p.screen.kind===focused?.kind).map(p=>p.book);
      rows=[{name:'From page to screen',items:matched.length?matched:inventory.filter(i=>i.kind!==focused?.kind && words(i.title)===words(focused?.title||''))},
        ...(info?.related.length?[{name:'More like '+focused.title,items:info.related.map(enrich),look:'wide' as const}]
          :detailing?[]:[{name:common.length?'In the same vein':'More to explore',items:common.length?common:similar,look:focused.kind==='book'?undefined:'wide' as const}])];
    } else if(exploring)rows=exploreRows;
    else if(rated)rows=[{name:forYou.name+' ratings',look:'grid',items:forYou.ratings.map(i=>({...enrich(i),tag:(i.halves/2)+' ★'+(i.year?' · '+i.year:'')}))}];
    else if(deep||linking||profilePage)rows=[];
    else if(advising){
      const front=new Set(adviceKind||adviceGroup?[]:deck.map(identity));
      rows=[...(adviceGroup?[]:[{name:adviceKind==='book'?'Audiobooks for you':adviceKind==='tv'?'Shows for you':adviceKind?'Movies for you':'More for you',items:advised.filter(i=>!front.has(identity(i))).slice(0,24)}]),
        ...(moreLists||!adviceGroup?listRows:listRows.slice(0,6)),...personalized];
    }
    else if(store)rows=[];
    else if(reading)rows=[{name:'Continue listening',items:listening,look:'square',own:true},
      {name:'On your shelves',items:audio.slice(0,30),look:'square',own:true,more:{label:'All '+audio.length,go:()=>leave('Library')}},
      ...(hear.akin?[{name:'Because you listened to '+hear.akin.title,items:audio.filter(i=>hear.akin?.ids.includes(i.book!.id)),look:'square' as const,own:true}]:[]),
      ...bookRows.map((r,n)=>n||r.items.length<10?r:{...r,items:r.items.slice(0,10),look:'ten' as const}),
      ...soonRow('book'),
      {name:'Perfect for a long drive',items:audio.filter(i=>(i.minutes||0)>300&&!i.book?.finished),look:'square'},
      {name:'Classics worth revisiting',items:classics}];
    else if(aged&&(fit||unfit))rows=[{name:aisle==='tv'?'Series in Jellyfin':'In Jellyfin',items:fitting,look:'wide'},
      ...(fit?.rows??[]).map((r,n)=>({name:r.name,items:r.items.map(enrich),look:n===1?'grand' as const:undefined}))];
    else if(tab==='TV Shows')rows=[{name:'Subscriptions',items:subscriptions,look:'wide'},
      {name:'Waiting for the finale',items:finales,look:'wide'},
      {name:'Top 10 shows this week',items:tenShows,look:'ten'},
      {name:'Series in Jellyfin',items:library.filter(i=>i.kind==='tv'),look:'wide'},
      ...soonRow('tv'),
      {name:'A little mystery',items:shows.filter(i=>i.genreIds?.includes(9648)||i.genres?.includes('Mystery')),look:'grand'},
      {name:'Series to explore',items:besides(shows,tenShows)}];
    else if(tab==='Settings')rows=[];
    else if(tab==='My list') rows=[{name:'On the list',items:watchlist,look:'grid'}];
    // Home starts with what is going on in this house. The other tabs are there to look around.
    else if(tab==='Home')rows=[
      {name:'On the way',items:coming,look:'grand',own:true},
      {name:'Ready to watch',items:playable,look:'wide',own:true},
      {name:'Continue listening',items:listening,look:'square'},
      {name:'My list',items:watchlist.slice(0,30)},
      {name:'New in Jellyfin',items:library.slice(0,30),look:'wide'},
      {name:'For you',items:advice.slice(0,18),more:{label:'See all',go:()=>switchTo('For you')}},
      ...extra('at-home','grand'),
      {name:'Shows everyone’s watching',items:shows.slice(0,30),look:'wide'},
      {name:'Trending audiobooks',items:fresh},
      ...soonRow('movie','tv','book'),
      // Without Jellyfin or a list there would be little to see.
      ...(library.length||watchlist.length?[]:[{name:'Movies to explore',items:movies}])];
    else rows=[
      {name:'Waiting until they’re out',items:premieres,look:'wide'},
      {name:'Top 10 this week',items:tenMovies,look:'ten'},
      {name:'In Jellyfin',items:library.filter(i=>i.kind==='movie'),look:'wide'},
      ...extra('at-home'),
      ...extra('letterboxd','grand'),
      ...soonRow('movie'),
      {name:'Late Night Comedies',items:comedies},
      {name:'Classic cinema',items:vintage,look:'wide'},
      {name:'Under 90 minutes',items:movies.filter(short)},
      {name:'Movies to explore',items:besides(movies,tenMovies)}];
    const names=new Set<string>();
    if(!query.trim()&&(focused||tab!=='My list'))rows=rows.map(r=>({...r,items:r.items.filter(hidden.visible)}));
    rows=rows.map(row=>{
      if(!rotates(row))return row;
      const keep=row.name==='New at home'?1:0;
      const cards=rotate(row.name,row.items,who,keep);
      const rank=(i:Item)=>Number(previously.has(identity(i)));
      return {...row,items:[...cards.slice(0,keep),...cards.slice(keep).sort((a,b)=>rank(a)-rank(b))]};
    });
    return arriving?[]:rows.filter(r=>r.items.length&&!names.has(r.name)&&names.add(r.name));
  });
  // The Video Store sorts its tapes by aisle. Each stands in one, and what is left fills the back wall.
  const signs:[string,number[],string[]][]=[['Laughs',[35],['Comedy']],['Things that go bump',[27],['Horror']],['Little hands',[10751,16],['Family','Animation']],['Space, mostly',[878],['Science Fiction']],
    ['Explosions',[28],['Action']],['Whodunit',[9648,80],['Mystery','Crime']],['Bring tissues',[10749,18],['Romance','Drama']]];
  // What people taped off TV stands in the store too.
  let taped=$state.raw<Tapes[]>([]), covers=$state.raw<Record<string,string>>({});
  $effect(()=>{if(store&&!Object.keys(covers).length)void appFetch('/api/v1/archive/finds/covers').then(r=>r.ok?r.json():{}).then(v=>covers=v).catch(()=>{/* The posters are there too. */})});
  $effect(()=>{if(store)return follow(shelvesAt('movies'),rows=>taped=rows.filter(r=>r.taped),()=>{})});
  const aisles=$derived.by(():{name:string;items:Item[]}[]=>{
    if(!store||focused||query.trim())return [];
    const films=moods.map(m=>({...m,items:m.items.filter(i=>i.kind==='movie')}));
    const left=new Map([...films.flatMap(m=>m.items),...tapes].filter(i=>i.kind==='movie').map(i=>[who(i),i] as const)), take=(name:string,from:Item[],least=4)=>{
      // One film can suit two moods, and stands here once.
      const items=[...new Map(from.filter(i=>left.has(who(i))).map(i=>[who(i),i])).values()].slice(0,24);
      if(items.length<least)return [];
      for(const i of items)left.delete(who(i));
      return [{name,items}];
    };
    const [first,...rest]=taped.map(t=>({name:t.name,items:t.items as Item[]}));
    return [...take('Staff picks',films.flatMap(m=>m.items.filter(i=>i.pick).slice(0,3)),1),...(first?[first]:[]),
      ...films.filter((_,n)=>[0,1,2,4,8].includes(n)).flatMap(m=>take(m.name,m.items,6)),...rest,...take('From the vault',vintage),
      ...signs.flatMap(([name,ids,names])=>take(name,[...left.values()].filter(i=>i.genreIds?.some(g=>ids.includes(g))||i.genres?.some(g=>names.includes(g))))),
      ...(left.size?[{name:'The back wall',items:[...left.values()].slice(0,60)}]:[])];
  });
  $effect(()=>{
    for(const row of shelves)if(rotates(row)){
      const picks=row.items.slice(row.name==='New at home'?1:0);
      rememberShelf(row.name,picks.slice(0,Math.min(8,Math.ceil(picks.length/2))).map(who));
    }
  });
  // Every poster on the page says how old one should be, where Common Sense Media does.
  $effect(()=>{
    if(!couch)return;
    const items=[...shelves.flatMap(r=>r.items.slice(0,60)),...aisles.flatMap(a=>a.items),...(aged?library:[])];
    untrack(()=>ages.want(items));
  });
  async function get<T>(path:string,signal?:AbortSignal):Promise<T>{
    const response=await appFetch(url+path,{signal:signal||AbortSignal.timeout(16000)});
    if(!response.ok)throw new Error(String(response.status));
    return response.json();
  }
  // Whatever is listened to stops with the page.
  let stops:(()=>void)[]=[];
  onMount(()=>()=>{for(const stop of stops)stop()});
  /** Settles with the first answer. A newer one simply takes its place. */
  const listen=<T,>(at:string&{readonly of?:T},say:(v:T)=>void)=>new Promise<void>((done,fail)=>{stops.push(follow(at,v=>{say(v);done()},fail))});
  async function nextPage(){
    paging=true;
    const n=page;
    try{
      await listen(libraryAt<Item>(n),data=>{
        const pages=[...libraryPages];pages[n]=data.items;libraryPages=pages;gone=[];
        hasJelly=true;page=Math.max(page,n+1);more=data.total>page*100;
      });
    }catch(e){if(String(e)!=='Error: 503')warning='Jellyfin is unavailable. Check its address and key.'}
    finally{paging=false}
  }
  async function indexJellyfin(signal:AbortSignal){
    const links=new Map<string,string>();
    let next:number|null=0;
    try{
      // Index just the provider IDs and links; keep browsing results paginated.
      while(next!==null&&!signal.aborted){
        const data:{items:JellyMatch[];next_page:number|null}=await get(
          'library?match_only=true&page='+next,AbortSignal.any([signal,AbortSignal.timeout(16000)]));
        if(signal.aborted)return;
        for(const item of data.items){
          for(const key of keys(item))if(!links.has(key))links.set(key,item.link);
        }
        jellyLinks=new Map(links);
        next=data.next_page;
      }
    }catch{if(!signal.aborted)availabilityWarning=true}
  }
  async function load(){
    availabilityRequest?.abort();
    const ctrl=availabilityRequest=new AbortController();
    jellyLinks=new Map();availabilityWarning=false;
    for(const stop of stops)stop();
    stops=[];
    loading=true;warning='';page=0;libraryPages=[];gone=[];hasJelly=false;more=false;online={};hasTmdb=false;
    async function shelf(name:string){
      try{await listen(discoverAt<Item>(name),list=>{online={...online,[name]:list}})}
      finally{
        // Without TMDB the banner shows something from Jellyfin, so give that a chance to answer.
        if(online[name]?.length)inList(name);else void firstPage.then(()=>inList(name));
      }
    }
    async function discover(){
      const extras=['at-home','letterboxd'].map(name=>listen(shelfAt(name),row=>{filled={...filled,[name]:row}}).catch(()=>{/* The other shelves are enough. */}));
      try{
        const main=shelf('movies').then(()=>{hasTmdb=true}), rest=['series','classics','comedy'].map(shelf);
        // Home takes one of everything, so it gives the slower ones a moment too.
        const soon=()=>{setTimeout(()=>{inList('home');inList('late')},900)};
        void Promise.allSettled([main,firstPage,rest[0],extras[0],heard,loadWatching(true)]).then(()=>inList('home'));
        void main.then(soon,()=>{});void firstPage.then(()=>{if(library.length)soon()});
        const checks=await Promise.allSettled(rest);
        await main;
        if(checks.some(c=>c.status==='rejected'))warning='Some TMDB shelves could not load.';
      }catch(e){
        if(String(e)!=='Error: 503')warning='TMDB is unavailable. Check your read token or connection.';
        void firstPage.then(()=>inList('series'));
      }
    }
    const firstPage=nextPage().then(()=>{if(more&&!ctrl.signal.aborted)void indexJellyfin(ctrl.signal)});
    await Promise.all([firstPage,discover(),get<Item[]>('local').then(v=>{if(Array.isArray(v))local=v}).catch(e=>{if(String(e)!=='Error: 404')warning='Could not read the local catalogue.'})]);
    loading=false;
  }
  const leave=(to:string,title?:string,year?:number)=>{keep();leaveFor(to,title,year,tab)};
  // Where the person is, was, and how far they had scrolled, so Back returns to exactly there.
  let at=0, screen=$state<HTMLElement>(), pressed:HTMLElement|undefined;
  const rails=()=>[...(screen?.querySelectorAll<HTMLElement>('.fnrail[data-row]')??[])];
  const here=():Kept=>({tab,age,focused,trail,query,showSearch,y:window.scrollY,
    rails:Object.fromEntries(rails().filter(r=>r.scrollLeft>0).map(r=>[r.dataset.row!,r.scrollLeft]))});
  const positions=new Map<string,Kept>();
  function keep(){
    const v=views[at]=here();
    if(!focused&&!query&&!showSearch)positions.set(tab,v);
  }
  function step(){
    keep();
    // Whatever was ahead in the history is gone once something new opens.
    views.length=++at;views[at]={tab,trail:[],query:'',showSearch:false,y:0,rails:{}};
    window.history.pushState({at},'');
  }
  function settle(v:Kept){
    for(const r of rails()){
      const left=v.rails[r.dataset.row!]??0;
      if(r.scrollLeft!==left)r.scrollTo({left,behavior:'instant'});
    }
    window.scrollTo({top:v.y,behavior:'instant'});
  }
  let settled=$state(false), stepping=false;
  /** Shows what an address names, without adding to the history. */
  async function show(place:Place){
    const ticket=++opening;
    settled=false;arriving=!!place.kind;
    focused=undefined;trail=[];
    tab=place.kind?(place.kind==='tv'?'TV Shows':'Movies'):place.tab??'Home';
    age=place.age??0;adviceKind=place.type??'';adviceGroup=place.lists??'';
    // The Archive has a search of its own.
    const there=place.tab==='Archive';
    archiveQuery=there?place.query??'':'';archiveKind=there?place.type??'':'';archiveView=there?place.lists??'':'';
    const mine=place.tab==='My store';
    officePart=mine?place.type??'':'';officeList=mine?place.lists??'':'';
    driveFilm=place.tab==='Drive-in'?place.type??'':'';
    if(there||mine||place.tab==='Drive-in')adviceKind=adviceGroup='';
    query=there?'':place.query??'';showSearch=!!query;top();
    if(place.item)focused={id:'archive:'+place.item,kind:'archive',title:place.file?place.file.replace(/\.[^.]{2,4}$/,'').replace(/\[[^\]]*\]|_/g,' ').trim():place.item.replace(/[-_]+/g,' '),guess:!place.file,file:place.file,poster:'https://archive.org/services/img/'+place.item} as Find;
    if(place.kind&&place.tmdb){
      const {kind,tmdb}=place;
      wantSeason=place.season??0;
      let found:Item|undefined;
      try{
        const {card}=await loadInfo({kind,tmdb});
        if(card?.title)found={id:'tmdb:'+kind+':'+tmdb,kind,tmdb,title:card.title,year:card.year??undefined,overview:card.overview??undefined,
          poster:card.poster??undefined,backdrop:card.backdrop??undefined};
      }catch{/* Said below. */}
      const img=found&&await picture(found.backdrop||found.poster,true);
      if(ticket!==opening||!mounted)return;
      if(found){if(img)tint(img,found);else untinted(found);focused=found}
      else warning='That title couldn’t be opened. ';
      arriving=false;
    }
    views[at]=here();settled=true;
  }
  const banner=()=>screen?.querySelector<HTMLElement>('.fnhero.full .fnstage');
  /** The banner of a tab, when it shows this very film. */
  const sameBanner=(i:Item)=>!focused&&spotlight&&who(spotlight)===who(i)?screen?.querySelector<HTMLElement>('.slide.live .fnstage'):undefined;
  const top=()=>window.scrollTo({top:0,behavior:'instant'});
  function switchTo(name:string){
    if(name===tab&&!focused&&!query&&!showSearch){window.scrollTo({top:0,behavior:'smooth'});return}
    const move=name===tab?'out':along(tab,name);
    step();
    ++opening;
    clearTimeout(ahead);
    const previous=positions.get(name);
    void scene(move,()=>{
      tab=name;focused=undefined;trail=[];showSearch=false;query='';
      if(previous)void tick().then(()=>{if(tab===name&&!focused)settle(previous)});
      else top();
    });
  }
  function back(){
    if(at>0&&views[at-1])window.history.back();
    else switchTo(tab);
  }
  function returnTo(e:PopStateEvent){
    if(e.state?.away){location.reload();return}
    const next=e.state?.at, v=views[next];
    if(next===at||(!v&&next===undefined))return;
    // Pages from before a refresh are only known by their address.
    if(!v){at=next;void show(readAddress(location.href));return}
    keep();
    const left=focused, move=next<at?(left?'out':along(tab,v.tab)):v.focused?'in':along(tab,v.tab);
    at=next;stepping=true;
    const tile=()=>left?[...(screen?.querySelectorAll<HTMLElement>('.fntile[data-id="'+CSS.escape(left.id)+'"]')??[])].find(t=>{
      if(t.dataset.id!==left.id)return false;
      const box=t.getBoundingClientRect();
      return box.bottom>0&&box.top<innerHeight&&box.right>0&&box.left<innerWidth;
    }):undefined;
    void scene(move,()=>{
      tab=v.tab;age=v.age??0;focused=v.focused as Item|undefined;trail=v.trail as Item[];query=v.query;showSearch=v.showSearch;stepping=false;
    },left?banner:undefined,()=>{
      settle(v);
      const t=tile();t?.focus({preventScroll:true});
      return v.focused?banner():t?.querySelector<HTMLElement>('.fnart')??(left&&!v.y?sameBanner(left):undefined);
    },(e as PopStateEvent&{hasUAVisualTransition?:boolean}).hasUAVisualTransition).then(()=>settle(v));
  }
  onMount(()=>{
    window.history.scrollRestoration='manual';
    const place=readAddress(location.href), was=window.history.state?.at;
    if(kept){at=was;settled=true}
    else if(views.length&&!returning){at=views.length;views.push(here());window.history.replaceState({at},'');settled=true}
    else if(!place.away){
      // Opened at an address: a refresh, a bookmark or a link someone sent.
      at=Number.isInteger(was)&&was>=0&&was<5000?was:0;
      window.history.replaceState({at},'');
      void show(place);
    }
    const press=(e:Event)=>{pressed=(e.target as HTMLElement).closest<HTMLElement>('.fntile')??undefined};
    const el=screen;
    el?.addEventListener('click',press,true);
    window.addEventListener('popstate',returnTo);
    return ()=>{el?.removeEventListener('click',press,true);window.removeEventListener('popstate',returnTo)};
  });
  // Coming back from the audiobook side, the shelves have to load before there is anywhere to scroll to.
  $effect(()=>{if(!loading&&kept)void tick().then(()=>{if(window.scrollY<9)settle(kept)})});
  async function detail(i:Item){
    if(i.kind==='book'){
      const cover=/\/cover\/id\/(\d+)$/.exec(i.poster??'')?.[1];
      openBook(i.id,i.title,i.book?.author||i.author||'',i.year,cover?Number(cover):undefined);
      return;
    }
    if(i.kind==='tv'&&i.season)wantSeason=i.season;
    clearTimeout(ahead);
    const tile=pressed?.querySelector<HTMLElement>('.fnart');
    pressed=undefined;
    const full=enrich(i), mine=++opening;
    // The details usually arrive with the picture, so the page can open complete.
    if(canDetail(full))void loadInfo(full).catch(()=>{});
    const img=await picture(full.backdrop||full.poster,true,45);
    if(mine!==opening||!mounted)return;
    const path=focused&&focused.id!==i.id?[...trail,focused].slice(-20):trail;
    step();
    await scene('in',()=>{
      if(img)tint(img,full);else untinted(full);
      trail=path;focused=i;showSearch=false;query='';top();
    },()=>tile?.isConnected?tile:sameBanner(i),banner);
    document.getElementById('friday-title')?.focus({preventScroll:true});
  }
  let opening=0;
  // My list lives on the server, so it is the same on every phone in the house.
  const listKey=(i:Item)=>i.tmdb?i.kind+':tmdb:'+i.tmdb:i.id;
  async function putList(i:Item,save:boolean):Promise<number>{
    const {id,kind,title,year,tmdb,imdb,overview,poster,backdrop,genreIds,genres,minutes,rating}=i;
    try{
      // It arrives even when the app is closed right after the tap.
      const r=await appFetch('/api/v1/my-list',{method:'POST',keepalive:true,headers:{'Content-Type':'application/json'},signal:AbortSignal.timeout(12000),
        body:JSON.stringify({save,title:{id,kind,title,year,tmdb,imdb,overview:overview?.slice(0,1500),poster,backdrop,genreIds,genres,minutes,rating}})});
      return r.status;
    }catch{return 0}
  }
  async function toggle(i:Item){
    const before=saved, own=keys(i), found=own.find(k=>saved[k]);
    const {book,link,...card}=i;
    saved=found?Object.fromEntries(Object.entries(saved).filter(([k])=>!own.includes(k))):{...saved,[listKey(i)]:card};
    listTrouble='';listTurn++;
    if(await putList(found?before[found]:card,!found)===204)return;
    saved=before;
    listTrouble='My list couldn’t be changed. Check the connection and try again.';
  }
  let listTurn=0;
  async function loadList(){
    const turn=listTurn;
    try{
      const r=await appFetch('/api/v1/my-list',{signal:AbortSignal.timeout(12000)});
      if(!r.ok)throw new Error();
      const rows:Item[]=await r.json();
      // Someone saved or removed one in the meantime. What they see is newer than this answer.
      if(turn!==listTurn)return;
      saved=Object.fromEntries(rows.map(i=>[listKey(i),i] as const).reverse());
    }catch{listTrouble='My list couldn’t be loaded. It’s still safe on the server.';return}
    // What this browser saved by itself, before the list was shared, moves in once.
    let old:Item[]=[];
    try{old=Object.values(JSON.parse(localStorage.getItem(storageKey)||'{}')||{})}catch{/* Nothing readable was left behind. */}
    for(const i of old){
      if(keys(i).some(k=>saved[k]))continue;
      const answer=await putList(i,true);
      if(answer===204)saved={...saved,[listKey(i)]:i};
      else if(answer!==400)return;
    }
    if(old.length)try{localStorage.removeItem(storageKey)}catch{/* It stays, and changes nothing. */}
  }
  onMount(()=>{
    void loadList();
    const seen=()=>{if(document.visibilityState==='visible')void loadList()};
    document.addEventListener('visibilitychange',seen);
    return ()=>document.removeEventListener('visibilitychange',seen);
  });
  // Books come from their own catalogue. It is asked once someone has stopped typing.
  let heardOf=$state.raw<Item[]>([]), hearing=$state(false);
  $effect(()=>{
    const q=query.trim();
    if(q.length<3){heardOf=[];hearing=false;return}
    const own=untrack(()=>distinctBooks([...audio,...bookPool].filter(i=>hits(i,q)))), ctrl=new AbortController();
    heardOf=own;hearing=true;
    const timer=setTimeout(async()=>{
      try{
        const r=await appFetch('/api/v1/books/search?q='+encodeURIComponent(q),{signal:AbortSignal.any([ctrl.signal,AbortSignal.timeout(20000)])});
        const found:Work[]=r.ok?await r.json():[];
        if(ctrl.signal.aborted)return;
        heardOf=distinctBooks([...own,...found.filter(w=>w.title&&w.author_name?.length).map((w):Item=>({id:w.key,kind:'book',title:w.title,author:w.author_name.join(', '),
          year:w.first_publish_year,poster:w.cover_i&&w.cover_i>0?'/api/v1/books/cover/id/'+w.cover_i:undefined}))]).slice(0,30);
      }catch{/* What is already known stays, and every source can still be searched. */}
      if(!ctrl.signal.aborted)hearing=false;
    },600);
    return ()=>{clearTimeout(timer);ctrl.abort()};
  });
  let trouble=$state(false);
  $effect(()=>{
    const q=query.trim();
    results=[];nearby=[];searching=false;trouble=false;
    if(q.length<2)return;
    const paths=[...(hasTmdb?['discover/search']:[]),...(hasJelly?['library']:[])];
    const ctrl=new AbortController();searching=true;
    const localTimer=setTimeout(async()=>{
      try{
        const local=await get<Item[]>('search?q='+encodeURIComponent(q),ctrl.signal);
        if(!ctrl.signal.aborted&&Array.isArray(local))nearby=local;
      }catch{/* Remote search and loaded shelves remain available. */}
    },65);
    const timer=setTimeout(async()=>{
      const values=await Promise.allSettled(paths.map(p=>get<Item[]|{items:Item[]}>(p+'?q='+encodeURIComponent(q),ctrl.signal)));
      if(ctrl.signal.aborted)return;
      trouble=values.some(v=>v.status==='rejected');
      results=values.flatMap(v=>v.status==='fulfilled'?(Array.isArray(v.value)?v.value:v.value.items):[]);
      results=unique(results.sort((a,b)=>Number(!!b.link)-Number(!!a.link)));
      searching=false;
    },350);
    const timeout=setTimeout(()=>{if(searching){ctrl.abort();searching=false;trouble=true}},18000);
    return ()=>{clearTimeout(localTimer);clearTimeout(timer);clearTimeout(timeout);ctrl.abort()};
  });
  let heard:Promise<unknown>|undefined;
  onMount(()=>{void forYou.init();void forYou.load()});
  // The banner opens with the best of all lists, so it waits a moment for them.
  $effect(()=>{if(forYou.known&&(forYou.cards.size||!loading))inList('advice')});
  onMount(()=>{
    heard=fetchBooks('trending').then(rows=>popular=rows).catch(()=>{}).finally(()=>inList('books'));
    void load();
    // A slow source doesn't hold the banner up for long.
    const enough=setTimeout(()=>{for(const name of ['home','movies','series','books','late'])inList(name)},3500);
    void fetchBooks('new').then(rows=>releases=rows).catch(()=>{});
    return ()=>{clearTimeout(enough);availabilityRequest?.abort()};
  });
  // Every picture has its own colour, and the app takes the one in front. The last one stays until the next is known.
  type Tone={shade:string;colour:Colour};
  const quiet:Tone={shade:'22, 19, 24',colour:plain};
  let tones=$state.raw<Record<string,Tone>>({}), tone=$state.raw<Tone>(quiet);
  $effect.pre(()=>{
    const found=spotlight&&tones[who(spotlight)];
    if(found)tone=found;
  });
  // Only a slide fades from one colour to the next. A new screen has its own from the start.
  let sliding=$state(false), slid:ReturnType<typeof setTimeout>|undefined;
  function turn(n:number){
    turned[slot]=n;sliding=true;
    clearTimeout(slid);slid=setTimeout(()=>sliding=false,600);
  }
  // Screens without a picture of their own use Request's orange.
  const house:Colour={l:.76,s:.15,h:42};
  const mood=$derived(store&&!focused?{l:.83,s:.14,h:68}:spotlight&&!query.trim()&&(tab!=='Settings'||focused)?tone.colour:house);
  function tint(img:HTMLImageElement,i:Item){
    const key=who(i);
    if(tones[key]&&tones[key]!==quiet)return;
    let found=quiet;
    try{
      const canvas=document.createElement('canvas');canvas.width=48;canvas.height=27;
      const ctx=canvas.getContext('2d');
      if(ctx){
        ctx.drawImage(img,0,0,48,27);
        const px=ctx.getImageData(0,0,48,27).data, sum=[0,0,0];
        for(let n=0;n<px.length;n+=4)for(const c of [0,1,2])sum[c]+=px[n+c];
        found={shade:sum.map(x=>Math.round(x/(px.length/4)*.39)).join(','),colour:colourOf(px)};
      }
    }catch{/* A picture that can't be read gets the plain colours. */}
    tones={...tones,[key]:found};
  }
  /** Until its picture is in, a title that just opened has no colour rather than the last one's. */
  const untinted=(i:Item)=>{if(!tones[who(i)])tones={...tones,[who(i)]:quiet}};
  type Progress = {cleared?:boolean; busy:boolean; message:string; link?:string; choice?:Choice; next?:Choice; notes?:string[]; replaceable?:boolean; options?:Option[]; share?:number; later?:boolean};
  let requests=$state<Record<string,Progress>>({});
  const messages:Record<number,string>={
    400:'Check the title and release year.',
    403:'Requests are disabled.',
    404:'No matching cached copy found. Try again later.',
    409:'This request needs attention. Check the existing transfer in Settings.',
    422:'No single full-length match could be confirmed. Review the files in Settings.',
    423:'Another title is being checked. Try again shortly.',
    429:'The provider is busy. Try again later.',
    503:'Check your movie sources, Jellyfin and streaming paths.'
  };
  // What Request itself put in Jellyfin, so it can also clear it out again.
  type Watching = Tracked & {watched?:boolean;art?:string|null;poster?:string|null;backdrop?:string|null;kind:'movie'|'season'|'finale'|'premiere'|'subscription';episode?:number;first_season?:number;pending?:number;id:number;title:string;last?:string|null;key?:string;year?:number;tmdb?:string;season?:number;state:string;link:string|null;next?:{season:number;finished:boolean};quality?:string|null;kept?:boolean;lost?:{why:string|null}|null;at?:number};
  let watching=$state.raw<Watching[]>([]), season=$state(1);
  // A show's own pictures: one for each season, and a character who steps in front of them.
  const series=$derived(subject.startsWith('tv/')?subject.slice(3):''), stills=new Cast(()=>series);
  let artwork=$state('');
  const seasonPicture=$derived(series&&stills.pictures?.seasons.includes(season)?pieceOf('tv',series,'season-'+season):'');
  $effect(()=>{
    const src=seasonPicture;
    if(!src){artwork='';return}
    let live=true;
    // The one before stays until this one can take its place.
    void ready(src).then(()=>{if(live)artwork=src},()=>{if(live)artwork=''});
    return ()=>{live=false};
  });
  const slow=$derived(prefersReducedMotion.current?0:700);
  // Whoever lent something to this screen is named at its foot.
  const lent=$derived((gallery.on?' Lettering and pictures from fanart.tv.':'')+(couch||scores?.letterboxd!=null?' Scores and ages from MDBList.':''));
  const movieKey=(t:string)=>t.replace(/[^a-z0-9]/gi,'').toLowerCase();
  let watchingRevision=0, snapshotAt=-Infinity;
  // Home and its download status need the same snapshot. Explicit refreshes after a
  // mutation always supersede a pending background read.
  let pendingWatch:Promise<Watching[]|undefined>|undefined;
  function loadWatching(background=false){
    if(background&&pendingWatch)return pendingWatch;
    // Capabilities sometimes arrive just after the initial Home request.
    if(background&&performance.now()-snapshotAt<1000)return Promise.resolve(untrack(()=>watching));
    const revision=++watchingRevision;
    pendingWatch=appFetch('/api/v1/watching',{signal:AbortSignal.timeout(12000)})
      .then(async r=>{
        if(!r.ok)return;
        const rows:Watching[]=await r.json();
        if(revision!==watchingRevision||!Array.isArray(rows))return;
        snapshotAt=performance.now();
        watching=rows;
        return rows;
      }).catch(()=>undefined).finally(()=>{if(revision===watchingRevision)pendingWatch=undefined});
    return pendingWatch;
  }
  $effect(()=>{if(movieRequests)void loadUsual()});
  // The picture quality to ask for: chosen here for one title, or else what the household usually wants.
  let wish=$state<Record<string,string>>({}), usual=$state('1080p');
  async function loadUsual(){
    try{const r=await appFetch('/api/v1/quality',{signal:AbortSignal.timeout(12000)});if(r.ok)usual=(await r.json()).usual}catch{/* 1080p, as always. */}
  }
  const guideId=$derived(showRequests&&subject&&!query.trim()&&focused?.kind==='tv'?focused.tmdb:undefined);
  let snapshot=$state.raw<Guide>(), revision=$state(0), unavailable=$state(false);
  $effect.pre(()=>{
    // Discard the previous season before displaying any new episode links.
    if(guideId&&season){snapshot=undefined;unavailable=false}
  });
  $effect(()=>{
    const id=guideId,n=season,stamp=revision;
    if(!id)return;
    const controller=new AbortController();
    let active=false;
    const update=async()=>{
      if(active||document.hidden)return;
      active=true;
      try{
        const result=await guide(id,n,controller.signal,true);
        if(!controller.signal.aborted){snapshot=result;unavailable=false}
      }catch{if(!controller.signal.aborted)unavailable=true}
      finally{active=false}
    };
    void update();
    const interval=setInterval(update,60000);
    document.addEventListener('visibilitychange',update);
    return ()=>{controller.abort();clearInterval(interval);document.removeEventListener('visibilitychange',update)};
  });
  function nextEpisode(rows:Watching[]){
    const entries=Object.entries(snapshot?.episodes??{});
    for(const state of ['resume','ready','unknown']){
      const match=entries.find(([,row])=>row.state===state&&web(row.link));
      if(match)return {number:Number(match[0]),link:web(match[1].link),resume:state==='resume'};
    }
    const copy=rows.find(e=>plays(e)&&web(e.link)&&!snapshot?.episodes[e.episode!]);
    if(copy)return {number:copy.episode!,link:web(copy.link),resume:false};
  }
  const seasonal=(i:Item)=>showRequests&&i.kind==='tv'&&!!subject&&!!info?.season_list?.length;
  const requestKey=(i:Item)=>seasonal(i)?i.id+':'+season:i.id;
  const subscription=(i:Item)=>i.kind==='tv'?watching.find(w=>w.kind==='subscription'&&w.tmdb===i.tmdb):undefined;
  const singles=(i:Item)=>watching.filter(w=>w.kind==='season'&&w.episode&&w.tmdb===i.tmdb&&w.season===season).sort((a,b)=>a.episode!-b.episode!);
  const finale=(i:Item)=>watching.find(w=>w.kind==='finale'&&w.tmdb===i.tmdb&&w.season===season);
  const premiere=(i:Item)=>i.kind==='movie'?watching.find(w=>w.kind==='premiere'&&w.tmdb===i.tmdb):undefined;
  const today=()=>new Date().toISOString().slice(0,10);
  type Facts={info?:Info;scores?:Scores};
  const arrival=(i:Item,b:Facts={info,scores})=>i.kind==='movie'?b.scores?.home:undefined;
  /** The first day at home anyone knows of, and whether it has come. */
  function homeOf(i:Item,b:Facts={info,scores}):Info['home']{
    if(i.kind!=='movie')return;
    const h=b.info?.home, more=arrival(i,b);
    const on=[h?.on,more?.on,more?.disc?.on].filter((d):d is string=>!!d&&(!h?.cinema||d>=h.cinema)).sort()[0];
    return on?{on,out:on<=today()}:h;
  }
  function onDisc(i:Item){
    const d=arrival(i)?.disc;
    return !d?.uhd?'':d.on>today()?'The 4K disc comes out on '+onDay(d.on)+'. The best copies follow then.'
      :'It’s out on 4K disc'+(d.vision?' with Dolby Vision':'')+', so there are great copies around.';
  }
  const onDay=(d:string)=>new Date(d+'T12:00').toLocaleDateString([],{day:'numeric',month:'long',...(d.slice(0,4)===String(new Date().getFullYear())?{}:{year:'numeric'})});
  /** What to expect of a movie that isn't out at home yet, or that Request is waiting for. */
  function outlook(i:Item,waits:boolean){
    const h=homeOf(i), seen=info?.facts?.released;
    const disc=arrival(i)?.disc, later=disc?.uhd&&h?.on&&disc.on>h.on?' The 4K disc follows on '+onDay(disc.on)+'.':'';
    if(h?.on&&!h.out)return 'It’s out at home on '+onDay(h.on)+'.'+(waits?' Request looks for it from then on.':'')+later;
    if(waits)return h?.out?'Request looks every day until there’s a good copy.':'Request looks for it as soon as it’s out at home.';
    return seen&&seen<=today()?'It’s only in theatres so far. Early copies are often fakes.':'It isn’t out yet.';
  }
  const mine=(i:Item)=>i.kind==='tv'?watching.find(w=>w.kind==='season'&&!w.episode&&w.tmdb===i.tmdb&&w.season===season)
    :i.kind==='movie'?watching.find(w=>w.kind==='movie'&&(w.tmdb&&i.tmdb?w.tmdb===i.tmdb:w.year===i.year&&w.key===movieKey(i.title))):undefined;
  // What someone in this house asked for: on its way, and there but not watched yet.
  const reels=new Reels(()=>movieRequests&&tab==='Home'&&!focused&&!query.trim(),()=>loadWatching(true));
  const coming=$derived(bySeries(reels.going).map((group):Item=>{const t=group[0];return enrichArt({id:t.tmdb?'tmdb:'+t.kind+':'+t.tmdb:t.key,kind:t.kind,title:t.title,year:t.year,tmdb:t.tmdb,poster:t.poster,going:true,share:group.length>1?undefined:t.progress,season:group.length>1?undefined:t.season,
    tag:group.length>1?group.length+' in progress':[t.season!=null?'Season '+t.season:'',t.episode?'Episode '+t.episode:'',t.progress?Math.floor(t.progress*100)+'%':t.message].filter(Boolean).join(' · ')})}));
  const playable=$derived(bySeries(watching.filter(w=>(w.kind==='movie'||w.kind==='season')&&!w.watched&&plays(w)).sort((a,b)=>(b.at??0)-(a.at??0))).slice(0,30).map((group):Item=>{
    const w=group[0];
    if(group.length>1)return enrichArt({id:"tmdb:tv:"+w.tmdb,kind:"tv",title:w.title,tmdb:w.tmdb,poster:watching.find(t=>t.kind==="subscription"&&t.tmdb===w.tmdb)?.poster??undefined,tag:contents(group)});
    const kind=w.kind==='movie'?'movie':'tv';
    return enrichArt({id:w.tmdb?'tmdb:'+kind+':'+w.tmdb:w.kind+w.id,kind,title:w.title,year:w.year,tmdb:w.tmdb??undefined,poster:w.art??undefined,link:w.link??undefined,season:w.season,
      tag:[w.season!=null?'Season '+w.season:w.year,w.episode?'Episode '+w.episode:'',w.quality?called(w.quality):''].filter(Boolean).join(' · ')});
  }));
  /** Request's own notes have a poster at most. The shelves often know the wide picture. */
  function enrichArt(i:Item):Item{
    const known=i.tmdb?inventory.find(x=>x.kind===i.kind&&x.tmdb===i.tmdb&&(x.backdrop||x.progress||x.watched)):undefined;
    return {...i,watched:known?.watched,progress:known?.progress,backdrop:known?.backdrop,poster:i.poster??known?.poster,overview:known?.overview};
  }
  const plays=(w?:Watching)=>!!w&&w.state==='available'&&!w.lost;
  const visibleWatching=$derived(watching.filter(w=>hidden.visible({kind:['movie','premiere'].includes(w.kind)?'movie':'tv',title:w.title,tmdb:w.tmdb??undefined})));
  const finished=$derived(visibleWatching.filter(w=>w.watched));
  const subscriptions=$derived(watching.filter(w=>w.kind==='subscription').map((w):Item=>({id:'tmdb:tv:'+w.tmdb,kind:'tv',tmdb:w.tmdb,title:w.title,season:w.season,poster:w.poster??undefined,backdrop:w.backdrop??undefined,
    tag:w.state==='ended'?'Series ended':w.last?'Next episode · '+onDay(w.last):'Subscribed'})));
  const finales=$derived(watching.filter(w=>w.kind==='finale'&&!w.batch).map((w):Item=>({id:'tmdb:tv:'+w.tmdb,kind:'tv',tmdb:w.tmdb,title:w.title,poster:w.poster??undefined,backdrop:w.backdrop??undefined})));
  const premieres=$derived(watching.filter(w=>w.kind==='premiere').map((w):Item=>({id:'tmdb:movie:'+w.tmdb,kind:'movie',tmdb:w.tmdb,title:w.title,year:w.year,poster:w.poster??undefined,backdrop:w.backdrop??undefined})));
  const readySeasons=$derived(watching.filter(w=>w.kind==='season'&&!w.episode&&w.tmdb===focused?.tmdb&&plays(w)).map(w=>w.season??0));
  // Open on the season being watched, or else the first one. What is being watched can take a moment longer.
  // A season someone picked, or asked for in the address, stays.
  let seasonOf='', guess=0, opened=0;
  $effect(()=>{
    const list=info?.season_list, key=subject, watched=(focused&&subscription(focused)?.season)??readySeasons[0]??watching.find(w=>w.episode&&w.tmdb===focused?.tmdb)?.season;
    if(list?.length)untrack(()=>{
      const has=(n:number|undefined)=>list.find(s=>s.season===n)?.season, asked=has(wantSeason), better=has(watched);
      if(asked||seasonOf!==key||!has(season)||better&&season===guess&&Date.now()-opened<5000){
        season=asked??better??list[0].season;
        // The first season is only a guess for as long as nothing better is known.
        guess=asked||better?0:season;
        seasonOf=key;opened=Date.now();
      }
      wantSeason=0;
    });
  });
  // The address says what is on screen, so a refresh, a bookmark or a shared link comes back to it.
  const address=$derived(focused?.kind==='archive'?archiveAddress(nameOf(focused.id),(focused as Find).file):parked&&!focused&&!query.trim()?driveAddress(driveFilm):archiving&&!focused&&!query.trim()?tabAddress(tab,archiveQuery.trim(),0,{type:archiveKind,lists:archiveView}):managing&&!focused&&!query.trim()?tabAddress(tab,'',0,{type:officePart,lists:officeList}):focused&&canDetail(focused)
    ?titleAddress(focused.kind,focused.tmdb!,focused.title,focused.kind==='tv'&&(info?.season_list?.length??0)>1?season:undefined)
    :tabAddress(tab,query.trim(),aged,advising||looking?{type:adviceKind,lists:adviceGroup}:undefined));
  $effect(()=>{heading=focused?.title??(query.trim()?'Search':tab)});
  $effect(()=>{
    const next=address;
    if(!settled||arriving)return;
    // Not on every letter of a search.
    const later=setTimeout(()=>{
      if(!stepping&&location.pathname+location.search!==next)window.history.replaceState(window.history.state,'',next);
    },query.trim()&&!focused?350:0);
    return ()=>clearTimeout(later);
  });
  // A tapped notification names a title: /?open=tv/77&season=2
  let wantSeason=0;
  async function openFrom(address:string){
    const asked=new URL(address,location.origin).searchParams;
    if(asked.get('open')==='finished'){await loadWatching();if(tab!=='Home'||focused||query)switchTo('Home');
      setTimeout(()=>screen?.querySelector('.finished')?.scrollIntoView({block:'center',behavior:'smooth'}),600);return}
    const [,kind,tmdb]=/^(movie|tv)\/(\d{1,9})$/.exec(asked.get('open')??'')??[];
    if(!kind)return;
    wantSeason=Number(asked.get('season'))||0;
    const id='tmdb:'+kind+':'+tmdb;
    if(focused?.id===id&&wantSeason)season=wantSeason;
    void loadWatching();
    try{
      const {card}=await loadInfo({kind,tmdb});
      if(card?.title)detail({id,kind,tmdb,title:card.title,year:card.year??undefined,overview:card.overview??undefined,
        poster:card.poster??undefined,backdrop:card.backdrop??undefined});
    }catch{/* The home page still opens. */}
  }
  onMount(()=>{
    if(location.search.includes('open='))void openFrom(location.href);
    const heard=(e:MessageEvent)=>{if(typeof e.data?.open==='string')void openFrom(e.data.open)};
    navigator.serviceWorker?.addEventListener('message',heard);
    return ()=>navigator.serviceWorker?.removeEventListener('message',heard);
  });
  let clearing=$state(false);
  // Keep the open show current while the server looks for episodes in the background.
  $effect(()=>{
    if(!movieRequests||(focused&&!subscription(focused)&&!finale(focused))||(!focused&&tab!=='TV Shows'))return;
    const timer=setInterval(()=>{if(document.visibilityState==='visible'&&!clearing)void loadWatching(true)},20000);
    return ()=>clearInterval(timer);
  });
  let skipOlder=$state<Record<string,boolean>>({});
  async function waitFor(i:Item,subscribe=false,all=false,one=false){
    if(clearing)return;
    clearing=true;
    const key=requestKey(i);
    let message='The connection was interrupted. Try again.';
    try{
      const r=await appFetch(all?'/api/v1/shows/all':subscribe?'/api/v1/shows/subscribe':seasonal(i)?'/api/v1/shows/finale':'/api/v1/movies/wait',{method:'POST',headers:{'Content-Type':'application/json',...deviceHeader()},
        body:JSON.stringify({tmdb:Number(i.tmdb),...(one?{season}:{}),...(subscribe||all?{quality:wish[key]??usual,include_previous:!skipOlder[i.id]}:seasonal(i)?{season}:{title:i.title,year:i.year}),...(!subscribe&&wish[key]?{quality:wish[key]}:{})}),signal:AbortSignal.timeout(20000)});
      message=(await r.json().catch(()=>null))?.message||'That didn’t work. Try again shortly.';
      if(r.ok)await loadWatching();
    }catch{/* The message already says so. */}
    requests[key]={busy:false,message,cleared:true};
    clearing=false;
  }
  /** Takes a title Request removed off the page too. */
  function dropped(w:{kind:string;id:number;link:string|null},also?:string){
    watching=watching.filter(x=>x.kind!==w.kind||x.id!==w.id);
    if(w.kind!=='movie')return;
    gone=[...gone,...[w.link,also].filter((l):l is string=>!!l)];
    jellyLinks=new Map([...jellyLinks].filter(([,link])=>link!==w.link&&link!==also));
    if(focused)focused={...focused,link:undefined};
  }
  async function done(i:Item,w:Watching){
    if(clearing)return;
    clearing=true;
    const key=requestKey(i);
    let message='The connection was interrupted. Check again.';
    try{
      const r=await appFetch('/api/v1/watching/'+w.kind+'/'+w.id+'/done',{method:'POST',signal:AbortSignal.timeout(60000)});
      const answer=await r.json().catch(()=>null);
      message=answer?.message||(r.status===423?messages[423]:'Nothing was removed. Try again shortly.');
      if(r.ok){
        dropped(w,i.link);
      }
    }catch{/* The message already says so. */}
    requests[key]={busy:false,message,cleared:!watching.includes(w)};
    clearing=false;
  }
  /** Keep: TorBox holds on to it for good. Once more lets it go again. */
  async function hold(i:Item,w:Watching){
    if(clearing)return;
    clearing=true;
    const key=requestKey(i);
    let message='The connection was interrupted. Try again.';
    try{
      const r=await appFetch('/api/v1/watching/'+w.kind+'/'+w.id+(w.kept?'/let-go':'/keep'),{method:'POST',signal:AbortSignal.timeout(60000)});
      const answer=await r.json().catch(()=>null);
      message=answer?.message||'That didn’t work. Try again shortly.';
      if(r.ok)watching=watching.map(x=>x.kind===w.kind&&x.id===w.id?{...x,kept:!!answer?.kept,watched:x.watched&&!answer?.kept}:x);
    }catch{/* The message already says so. */}
    requests[key]={busy:false,message,cleared:true};
    clearing=false;
  }
  /** What a busy button says: how far along it is, once there is something to tell. */
  const far=(r:Progress,word='Checking…')=>r.share?Math.floor(r.share*100)+'%':word;
  const details=(r:{choice?:Choice;notes?:string[];replaceable?:boolean;options?:Option[]},before?:Progress)=>
    ({choice:r.choice,notes:r.notes??before?.notes,options:r.options??before?.options,replaceable:!!r.replaceable});
  let mounted=true;
  onMount(()=>()=>{mounted=false});
  // Something may already be on its way, asked for on another phone or before this page was closed.
  $effect(()=>{
    const i=focused, open=subject, key=i&&requestKey(i);
    if(!i||!open||!key||!movieRequests||(i.kind==='tv'&&!seasonal(i)))return;
    untrack(()=>{if(!requests[key])void resume(i,key)});
  });
  async function resume(i:Item,key:string){
    try{
      const r=await appFetch('/api/v1/asks',{signal:AbortSignal.timeout(12000)});
      const rows:{state:string;kind:string;tmdb:string|null;season:number|null;episode?:number|null}[]=r.ok?await r.json():[];
      const on=rows.some(a=>!a.episode&&a.state==='working'&&a.kind===i.kind&&a.tmdb===i.tmdb&&(i.kind!=='tv'||a.season===season));
      if(on&&!requests[key]&&focused&&requestKey(focused)===key)void requestMovie(i,false,false,true);
    }catch{/* The Downloads page shows it too. */}
  }
  /** `next`: another copy than this one. `swap`: only one in the chosen quality, or else nothing changes. */
  async function requestMovie(i:Item,next=false,swap=false,resumed=false){
    const show=seasonal(i), key=requestKey(i), what=show?'season':'movie';
    if(requests[key]?.busy)return;
    const quality=wish[key], known=requests[key]?.options;
    const data={...(show?{tmdb:Number(i.tmdb),season}:{title:i.title,year:i.year,tmdb:i.tmdb?Number(i.tmdb):null}),...(quality?{quality}:{})};
    requests[key]={busy:true,options:known,message:resumed?'Seeing how it’s going…':swap?'Looking for a '+called(quality)+' copy. The one you have stays until it’s ready.'
      :next||mine(i)?.lost?'Finding another copy…':'Checking Jellyfin and cached copies…'};
    try{
      let turns=9;
      for(let attempt=0;attempt<turns&&mounted;attempt++){
        const response=await appFetch(show?'/api/v1/shows/request':'/api/v1/movies/request',{
          method:'POST',headers:{'Content-Type':'application/json',...deviceHeader()},
          body:JSON.stringify({...data,poll:resumed||attempt>0,...(next&&attempt===0?{next:true,...(swap?{switch:true}:{})}:{})}),signal:AbortSignal.timeout(120000)
        });
        if(!response.ok){
          const why=await response.json().catch(()=>null);
          // It was finished or stopped elsewhere in the meantime.
          if(resumed&&!attempt&&!why?.message){delete requests[key];return}
          requests[key]={busy:false,message:why?.message||messages[response.status]||'A provider could not be reached. Check again later.',
            next:why?.next??undefined,replaceable:!!why?.replaceable,later:!!why?.later,options:known};
          // The copy they had is still the one they have.
          if(swap)delete wish[key];
          void loadWatching();
          return;
        }
        const result=await response.json();
        if(result.state==='available'&&/^https?:\/\//i.test(result.link)){
          requests[key]={busy:false,link:result.link,...details(result,requests[key]),message:result.verified
            ?(result.total?'All '+result.total+' files are ready. The first one returned video data.':'Jellyfin returned video data.'):'In Jellyfin. Playback could not be verified.'};
          await loadWatching();
          delete wish[key];
          return;
        }
        if(!['scanning','waiting'].includes(result.state))throw new Error();
        // How far a real download is. The rest takes seconds, and a number would only flicker by.
        const slow=result.choice?.wait||result.choice?.via==='usenet';
        Object.assign(requests[key],details(result,requests[key]),{replaceable:false,share:slow&&result.state==='waiting'&&result.progress>0?result.progress:undefined});
        // A download can take a while. Keep watching for up to about 15 minutes.
        if(slow||result.phase)turns=90;
        // A big Jellyfin library can take a few minutes to scan.
        else if(result.state==='scanning')turns=36;
        requests[key].message=result.message||(result.state==='scanning'?'Waiting for Jellyfin to index the '+what+'…':'Waiting for TorBox to prepare the '+what+'…');
        await new Promise(resolve=>setTimeout(resolve,Math.min(10000,2500*(attempt+1))));
      }
      requests[key]={...requests[key],busy:false,share:undefined,replaceable:true,message:$push==='on'?'Still working on it. You’ll get a notification when it’s ready.':'Still working on it. Request keeps going, so check back later.'};
    }catch{
      requests[key]={busy:false,message:'The connection was interrupted. Check the request again.'};
    }
  }
  function goSearch(){showSearch=true;void tick().then(()=>input?.focus())}
  /** Asked for from a banner: its own page opens first, because that is where one sees how it goes. */
  async function ask(i:Item,how:(i:Item)=>Promise<void>){
    await detail(i);
    if(focused&&who(focused)===who(i))void how(focused);
  }
  const web=(link?:string|null)=>/^https?:\/\//i.test(link??'')?link!:'';
</script>
{#snippet goBack()}<button class="fnback" onclick={back}><ArrowLeft size={16}/> {trail.at(-1)?.title??tab}</button>{/snippet}
{#snippet chooser(i:Item,w:Watching|undefined,note='')}
  {@const key=requestKey(i)}
  <Picture value={wish[key]??(w?w.quality:usual)} options={requests[key]?.options} note={[note,onDisc(i)].filter(Boolean).join(' ')} disabled={requests[key]?.busy||clearing} pick={q=>{if(w&&q===w.quality)delete wish[key];else wish[key]=q}}/>
{/snippet}
{#snippet onward(i:Item)}
  <div class="fnpair"><button class="fnaction" disabled={clearing} onclick={()=>waitFor(i)}><Hourglass size={16}/> Keep looking</button>{@render chooser(i,undefined)}</div>
  <button class="fnoutline" onclick={()=>requestMovie(i)}>Check again</button>
{/snippet}
{#snippet acting(i:Item)}
  {@const w=mine(i)}
  {@const key=requestKey(i)}
  {@const asked=requests[key]}
  {@const show=seasonal(i)}
  {@const sub=subscription(i)}
  {@const from=showRequests&&i.kind==='tv'?info?.subscribe_from:null}
  {@const subscribedHere=sub&&season>=(sub.first_season??1)}
  {@const episodes=show?singles(i):[]}
  {@const next=show?nextEpisode(episodes):undefined}
  {@const manage=!!sub||episodes.length>0}
  {@const canSubscribe=from&&!sub&&!watching.some(x=>x.kind==='finale'&&x.tmdb===i.tmdb&&(x.season??0)>=from)}
  {@const ours=!!w&&plays(w)&&!!web(w.link)}
  {@const other=ours&&!!wish[key]&&wish[key]!==w?.quality}
  {@const stays='The copy you have stays until the new one is ready.'}
  <div class="fnactions">
    {#if next}
      <PlayLink href={next.link} label={(next.resume?'Resume':'Watch')+' Episode '+next.number}/>
    {/if}
    {#if canSubscribe&&from&&from>1}
      <label class="fnprevious"><input type="checkbox" checked={!skipOlder[i.id]} onchange={e=>skipOlder[i.id]=!e.currentTarget.checked}/> Include earlier seasons when subscribing</label>
    {/if}
    {#if ours&&w&&(show||movieRequests&&i.kind==='movie')}
      <div class="fnpair">
        {#if other}<button class="fnaction" class:filling={!!asked?.share} style:--done={asked?.share} disabled={asked?.busy} onclick={()=>requestMovie(i,true,true)}>{asked?.busy?far(asked,'Looking…'):'Get it in '+called(wish[key])}</button>
        {:else if !show&&w.link}<PlayLink href={w.link} label="Open in Jellyfin"/>
        {:else}<a class={next?"fnoutline":"fnaction"} href={w.link} target="_blank" rel="noreferrer"><Play size={16} fill="currentColor"/> {show?'Open season '+season:'Open in Jellyfin'}</a>{/if}
        {@render chooser(i,w,stays)}
      </div>
      {#if other}<a class="fnoutline" href={w.link} target="_blank" rel="noreferrer"><Play size={16}/> Open</a>{/if}
    {:else if show}
      {@const link=w?'':web(asked?.link)}
      {@const open=info?.season_list?.find(s=>s.season===season)?.finished===false}
      {#if link}
        <a class="fnaction" href={link} target="_blank" rel="noreferrer"><Play size={16} fill="currentColor"/> Open season {season}</a>
      {:else}
        {#if finale(i)?.batch&&!w}
          <button class="fnoutline" disabled={clearing} onclick={()=>done(i,finale(i)!)}>Season {season} queued · Stop</button>
        {:else if subscribedHere||episodes.length}
          {#if !subscribedHere&&!open&&!w}
            <button class="fnoutline" disabled={clearing} onclick={()=>waitFor(i,false,true,true)}>Get rest of season {season}</button>
          {/if}
        {:else if open&&!w}
          {@const f=finale(i)}
          {#if f}<button class="fnoutline" disabled={clearing} onclick={()=>done(i,f)}><Hourglass size={16}/> Waiting for the finale · Stop</button>
          {:else if canSubscribe}
            <div class="fnpair"><button class="fnaction" disabled={clearing} onclick={()=>waitFor(i,true)}><BellRing size={16}/> Subscribe</button>{@render chooser(i,undefined)}</div>
            <button class="fnoutline" disabled={clearing} onclick={()=>waitFor(i)}><Hourglass size={16}/> Get it when it’s finished</button>
          {:else}<div class="fnpair"><button class="fnaction" disabled={clearing} onclick={()=>waitFor(i)}><Hourglass size={16}/> Get it when it’s finished</button>{@render chooser(i,undefined)}</div>{/if}
        {:else if asked?.later&&!asked.busy&&!w}{@render onward(i)}
        {:else}<div class="fnpair"><button class="fnaction" class:filling={!!asked?.share} style:--done={asked?.share} disabled={asked?.busy} onclick={()=>requestMovie(i)}>
          {asked?.busy?far(asked):w?.lost?'Get it again':(asked&&!asked.cleared)||w?'Check again':'Request season '+season}
        </button>{@render chooser(i,w)}</div>{/if}
        {#if !manage&&web(i.link)}<a class="fnoutline" href={i.link} target="_blank" rel="noreferrer">Show in Jellyfin</a>{/if}
      {/if}
    {:else if web(i.link)&&!w?.lost}
      {#if i.kind==='movie'}<PlayLink href={web(i.link)} label="Open in Jellyfin"/>
      {:else}<a class="fnaction" href={i.link} target="_blank" rel="noreferrer"><Play size={16} fill="currentColor"/> {i.book?'Listen':'Open in Jellyfin'}</a>{/if}
    {:else if i.kind==='book'}
      <button class="fnaction" onclick={()=>detail(i)}>Open the book</button>
    {:else if movieRequests&&i.kind==='movie'&&i.year}
      {@const p=premiere(i)}
      {@const h=homeOf(i)}
      {#if asked?.link&&!w?.lost}
        <PlayLink href={asked.link} label="Open in Jellyfin"/>
      {:else if p&&!asked?.busy}
        <button class="fnoutline" disabled={clearing} onclick={()=>done(i,p)}><Hourglass size={16}/> Waiting for it · Stop</button>
      {:else if h&&!h.out&&!w&&!asked?.busy}
        <div class="fnpair"><button class="fnaction" disabled={clearing} onclick={()=>waitFor(i)}><Hourglass size={16}/> Get it when it’s out</button>{@render chooser(i,undefined)}</div>
        {#if !h.on&&info?.facts?.released}<button class="fnoutline" onclick={()=>requestMovie(i)}>Look now</button>{/if}
      {:else if asked?.later&&!asked.busy&&!w}{@render onward(i)}
      {:else}
        <div class="fnpair"><button class="fnaction" class:filling={!!asked?.share} style:--done={asked?.share} disabled={asked?.busy} onclick={()=>requestMovie(i)}>
          {asked?.busy?far(asked):w?.lost?'Get it again':asked&&!asked.cleared?'Check again':'Request movie'}
        </button>{@render chooser(i,w)}</div>
      {/if}
    {:else if streaming&&i.kind==='movie'}
      <button class="fnaction" onclick={()=>leave('Settings',i.title,i.year)}>Set up cached movie</button>
    {/if}
    {#if subject&&i.kind==='movie'&&heldCopy?.of?.tmdb===i.tmdb}<button class="fnoutline" onclick={()=>heldCopy&&detail(heldCopy)}><Play size={16} fill="currentColor"/> Watch at the Archive</button>{/if}
    {#if subject&&i.kind==='movie'&&i.tmdb&&i.year}<button class="fnoutline" onclick={()=>{const id=i.tmdb!;switchTo('Drive-in');driveFilm=id}}><Popcorn size={17}/> Drive-in night</button>{/if}
    {#if !sub&&show&&(info?.season_list?.length??0)>1}
      <button class="fnoutline" disabled={clearing} onclick={()=>waitFor(i,false,true)}>Get all seasons</button>
    {/if}
    {#if manage}
      {#key i.tmdb+'-'+season}
        <details class="fnepisodes">
          <summary class="fnoutline">Manage {sub?'subscription':'episodes'}</summary>
          {#if web(i.link)}<div><a href={i.link} target="_blank" rel="noreferrer">Show in Jellyfin ↗</a></div>{/if}
          {#if sub&&show&&(info?.season_list?.length??0)>1}
            <div><button disabled={clearing} onclick={()=>waitFor(i,false,true)}>Get all seasons</button></div>
          {/if}
          {#each episodes as e (e.id)}
            <div>
              {#if plays(e)&&web(e.link)}<a href={e.link} target="_blank" rel="noreferrer"><Play size={15}/> Episode {e.episode}</a>
              {:else}<span>Episode {e.episode} · {e.lost?'Unavailable':'Checking'}</span>{/if}
              <button disabled={clearing} aria-label={'Clear episode '+e.episode} onclick={()=>done(i,e)}>Done watching</button>
            </div>
          {/each}
          {#if sub}<div><button disabled={clearing} onclick={()=>done(i,sub)}>Unsubscribe</button></div>{/if}
        </details>
      {/key}
    {/if}
    {#if canSubscribe&&(from!==season||episodes.length||!show||!!w)}
      <button class="fnoutline" disabled={clearing} onclick={()=>waitFor(i,true)}><BellRing size={16}/> Subscribe{skipOlder[i.id]?' from season '+from:''}</button>
    {/if}
    <div class="fnsmall">
      {#if subject&&info?.trailer}{#key info.trailer.key}<Trailer trailer={info.trailer} title={i.title}/>{/key}{:else if subject&&detailing&&!info}<button class="fnoutline" disabled><Clapperboard/> Trailer</button>{/if}
      {#if i.kind!=='book'}
        {@const kept=keys(i).some(k=>saved[k])}
        <button class="fnoutline" aria-pressed={kept} onclick={()=>toggle(i)}>{#if kept}<Check/> Saved{:else}<Plus/> My list{/if}</button>
      {/if}
      {#if w&&!asked?.busy&&!other&&plays(w)}<button class="fnoutline" aria-pressed={!!w.kept} disabled={clearing} onclick={()=>hold(i,w)}><Pin fill={w.kept?'currentColor':'none'}/> {w.kept?'Kept':'Keep'}</button>{/if}
      <HideTitle item={i}/>
      {#if w&&!asked?.busy&&!other}<button class="fnoutline" disabled={clearing} aria-label={clearing||w.lost?undefined:'Done watching'} onclick={()=>done(i,w)}><Trash2/> <span>{#if clearing}Working…{:else if w.lost}Clear it out{:else}Done<span class="fnlong">{' watching'}</span>{/if}</span></button>{/if}
    </div>
  </div>
  {#if sub}
    <p class="fnsubnote">Subscribed · {sub.state==='ended'?'Series ended':sub.last?'Next episode on '+onDay(sub.last):'New episodes as they air'}{sub.pending?' · Looking for '+sub.pending+(sub.pending===1?' episode':' episodes'):''}</p>
  {:else if canSubscribe&&from}
    <p class="fnsubnote">Subscribe for new episodes and future seasons.{#if (info?.season_list?.length??0)>1} Get all seasons waits for the finale and skips future seasons.{/if}</p>
  {/if}
  {#if w?.lost&&!asked}
    <p role="status">TorBox let this copy go. {w.lost.why??'Request is finding another one.'}</p>
  {:else if movieRequests&&!asked&&!w&&(premiere(i)||homeOf(i)?.out===false)}
    <p role="status">{outlook(i,!!premiere(i))}</p>
  {/if}
  {#if asked}
    <p role="status">{asked.message}</p>
    {#if asked.busy}<span class="fnwork" aria-hidden="true"></span>{/if}
    {#if asked.busy&&asked.choice&&$push==='on'}<p class="fnbell"><BellRing size={16}/> You can close Request. You’ll get a notification.</p>
    {:else if ((asked.busy&&asked.choice)||(asked.cleared&&seasonal(i)&&(finale(i)||sub)))&&$push==='off'}<button class="fnoutline" onclick={()=>turnOn()}><BellRing size={16}/> Notify me when it’s ready</button>{/if}
    <ReleaseChoice choice={asked.choice} next={asked.next} notes={asked.notes}
      replaceable={asked.replaceable} busy={asked.busy} ontry={()=>requestMovie(i,true)}/>
  {/if}
{/snippet}
<!-- A banner has one button that matters, one for the whole story, and one for later. -->
{#snippet dealing(i:Item,b:Facts)}
  {@const w=mine(i)}
  {@const asked=requests[i.id]}
  {@const link=w?.lost?'':web(w&&plays(w)?w.link:i.link||asked?.link)}
  {@const asks=movieRequests&&i.kind==='movie'&&!!i.year}
  {@const more=!!link||asks}
  <div class="fnactions">
    {#if link}<a class="fnaction" href={link} target="_blank" rel="noreferrer"><Play size={16} fill="currentColor"/> {i.kind==='book'?'Listen':'Open in Jellyfin'}</a>
    {:else if i.kind==='book'}<button class="fnaction" onclick={()=>detail(i)}>Open the book</button>
    {:else if !asks}<button class="fnaction" onclick={()=>detail(i)}>View details</button>
    {:else if asked?.busy}<button class="fnaction" onclick={()=>detail(i)}>{far(asked,'On its way')}</button>
    {:else if premiere(i)}<button class="fnaction" onclick={()=>detail(i)}><Hourglass size={16}/> Waiting for it</button>
    {:else if homeOf(i,b)?.out===false&&!w}<button class="fnaction" onclick={()=>ask(i,waitFor)}><Hourglass size={16}/> Get it when it’s out</button>
    {:else}<button class="fnaction" onclick={()=>ask(i,requestMovie)}>{w?.lost?'Get it again':'Request movie'}</button>{/if}
    {#if more}<button class="fnoutline" aria-label="View details" onclick={()=>detail(i)}>Details</button>{/if}
    {#if i.kind!=='book'}
      {@const kept=keys(i).some(k=>saved[k])}
      <button class="fnoutline fnplus" aria-pressed={kept} aria-label={kept?'Saved':'My list'} title={kept?'On your list':'Add to My list'} onclick={()=>toggle(i)}>{#if kept}<Check/>{:else}<Plus/>{/if}</button>
      {#if rateable(i)}<button class="fnoutline fnplus" class:rated={!!forYou.scores.get(keyOf(i))} aria-label={'Rate '+i.title} title="Rate it" onclick={e=>quick.show(i,e.currentTarget)}><Star fill={forYou.scores.get(keyOf(i))?'currentColor':'none'}/></button>{/if}
    {/if}
  </div>
  {#if advising}<Verdict item={i}/>{/if}
{/snippet}
<div class="fn" bind:this={screen} class:reading={focused?focused.kind==="book":reading} class:store={store&&!focused} class:lit={!query.trim()} class:scrolled class:sliding style="--tone:{tone.shade};--l:{mood.l};--s:{mood.s};--hue:{mood.h}">
  <TopBar current={archiving||parked||guiding||inside||managing?'Video Store':tab} go={switchTo} search={goSearch} {leave}/>
  {#if showSearch}
    <div class="fnsearch"><Search/><input bind:this={input} bind:value={query} maxlength="120" aria-label="Find a title" placeholder="Movies, series and books" onkeydown={e=>{if(e.key==='Escape'){showSearch=false;query=''}}}/>
      <button aria-label="Close search" onclick={()=>{showSearch=false;query=''}}><X/></button>
    </div>
  {/if}
  {#if query.trim()}
    <h1 class="fnunseen">Search results</h1>
    {#if searching||hearing||trouble||!shelves.length}<div class="fninfo" role="status">
      {searching||hearing?'Searching…':trouble?'Some sources are unavailable.':'Nothing by that name here.'}
      <button onclick={()=>{const q=query.trim();switchTo('Archive');archiveQuery=q;archiveKind=''}}>Look in the Internet Archive →</button>
      {#if !hearing&&!heardOf.length&&query.trim().length>1}<button onclick={()=>leave('Browse',query.trim())}>Look for the audiobook in every source →</button>{/if}
    </div>{/if}
  {:else if tab==='Settings'&&!focused}
    <CinemaSettings more={()=>leave('Settings')} art={posters} requests={movieRequests}/>
  {:else if focused?.kind==='archive'}
    {#key focused.id}<ArchiveItem item={focused as Find} {back} open={detail}/>{/key}
  {:else if archiving&&!focused}
    <Archive bind:q={archiveQuery} bind:kind={archiveKind} bind:view={archiveView} park={()=>{driveFilm='';switchTo('Drive-in')}} guide={()=>switchTo('Cinemania')} open={detail} back={()=>switchTo('Video Store')}/>
  {:else if parked&&!focused}
    <DriveIn bind:film={driveFilm} open={detail} back={()=>switchTo('Archive')}/>
  {:else if guiding&&!focused}
    <Cinemania art={posters} back={()=>switchTo('Archive')}/>
  {:else if looking&&!focused}
    <Coming items={soon} bind:kind={adviceKind} problem={soonTrouble} loading={soonLeft>0} films={movieRequests} open={detail} has={soonHas} want={soonWant} stop={soonStop} said={i=>requests[requestKey(i)]?.message} back={()=>switchTo('Home')}/>
  {:else if focused&&spotlight}
    {@const i=spotlight}
    {@const busy=requests[requestKey(i)]?.busy}
    <div class="fnhero" class:movie={i.kind==='movie'} class:paper={i.kind==='book'} class:full={!!subject} class:titled={!!subject}>
      <div class="fnstage">
        {#if i.backdrop||i.poster}
          {#key who(i)}
            {#if !i.backdrop}<img class="fnscene haze" src={i.poster} alt="" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute("hidden","")}/>{/if}
            <img use:arrive use:sharpen={i.backdrop} class="fnscene" class:portrait={!i.backdrop} src={cachedArt(i.backdrop||i.poster)} crossorigin={i.kind==="book"?undefined:"anonymous"} alt="" referrerpolicy="no-referrer" onload={e=>tint(e.currentTarget as HTMLImageElement,i)} onerror={e=>e.currentTarget.setAttribute("hidden","")}/>
          {/key}
          {#key artwork}{#if artwork}<img class="fnscene ofseason" src={artwork} alt="" transition:fade={{duration:slow}}/>{/if}{/key}
        {/if}
      </div>
      {#if stills.figure&&!busy}<img class="fnfigure" src={stills.figure} alt="" in:fly={{x:slow?70:0,duration:slow}} out:fade={{duration:slow/2}}/>{/if}
      {#if subject&&busy}<div class="fntray"><Disc kind={i.kind} tmdb={i.tmdb} poster={i.poster} share={requests[requestKey(i)]?.share}/></div>{/if}
      <div class="fncopy">
        {#if !subject}{@render goBack()}{/if}
        <TitleName id="friday-title" title={i.title} kind={i.kind} tmdb={i.tmdb}/>
        <TitleBill kind={i.kind} year={i.year} minutes={i.minutes} {info}/>
        <div class="fnunder">
          <div class="fnact">
            {#if info?.tagline||!info&&detailing}<p class="fnline">{info?.tagline??''}</p>{/if}
            {#if i.overview}<Blurb text={i.overview} full/>{/if}
            <TitleGenres {info} age={scores?.age} title={i.title} waiting={couch&&detailing&&!!info}/>
            {#if review}<TitleReview {review}/>{/if}
            {#if seasonal(i)}<Seasons seasons={info?.season_list??[]} bind:chosen={season} ready={readySeasons}/>{/if}
            {@render acting(i)}
            {#if i.tmdb}{#key forYou.viewer+':'+identity(i)}
              <MovieStars item={i} genres={info?.genres}/>
              {#if (forYou.scores.get(identity(i))??0)>=8}
                <button class="fnoutline" onclick={()=>{starts[forYou.viewer]=identity(i);adviceKind='connections';adviceGroup='';switchTo('For you')}}>Explore connections</button>
              {/if}
              {#if i.kind==='movie'}<LogFilm item={i} genres={(info?.genres??[]).map(g=>genreNumbers[g]).filter(Boolean)}/>{/if}
            {/key}{/if}
          </div>
          <div class="fnside"><TitleScores {info} {scores} loading={detailing}/>{#if i.kind==='tv'&&i.tmdb&&info?.season_list?.length}<TitleRun tmdb={i.tmdb} {season}/>{/if}<TitleHonours {scores} {honours}/>{#if i.kind==='tv'}<TitleAir {info}/>{:else}<TitleMoney {info} {scores}/>{/if}</div>
        </div>
      </div>
      {#if subject}{@render goBack()}{/if}
    </div>
  {:else if deep||rated||linking||profilePage}
    <h1 class="fnunseen">For you</h1>
  {:else if exploring}
    <Explore bind:applied {mixStatus} {lists} {listStatus} {fetchStatus} retry={()=>attempt++} {categories} rows={moods} bind:formats bind:topic visible={exploreRows.length}/>
  {:else if inside||managing&&shop.now}
    <WalkIn {aisles} {loading} open={detail} {rental} office={managing} desk={yes=>{step();tab=yes?'My store':'Walk in'}} bind:part={officePart} bind:list={officeList} home={shelfFilms} back={()=>switchTo('Video Store')}/>
  {:else if managing}
    <Manage bind:part={officePart} bind:list={officeList} open={rental} drop={()=>switchTo('Walk in')} back={()=>switchTo('Video Store')}/>
  {:else if store}
    <div class="fnhero shop">
      <div class="fnstage"><img class="fnscene" src="/friday-night.webp" alt=""/></div>
      <div class="fncopy">
        <Neon/>
        {#if tapes.length}<button class="fnaction" onclick={()=>detail(tapes[Math.floor(Math.random()*tapes.length)])}><Shuffle size={18}/> Random rental</button>
        {:else}<p>{loading?'Loading…':'Connect TMDB or Jellyfin to fill the aisles.'}</p>{/if}
        <button class="fnoutline" onclick={()=>switchTo(shop.now?'Walk in':'My store')}><StoreIcon size={18}/> {shop.now?'Go to '+shop.now.name:'Open your own store'}</button>
        {#if aisles.length&&!shop.now}<button class="fnoutline" onclick={()=>switchTo('Walk in')}><DoorOpen size={18}/> Walk in</button>{/if}
        <button class="fnoutline" onclick={()=>switchTo('Archive')}><Landmark size={18}/> Internet Archive</button>
      </div>
    </div>
  {:else if deck.length}
    {#key slot}
      <Deck items={deck} bind:at={()=>turned[slot]??0,turn}>
        {#snippet slide(i,n)}
          {@const now=turned[slot]??0}
          <Slide item={i} live={n===now} near={Math.abs(n-now)<2} {couch} colour={(tones[i.key]??quiet).colour} read={img=>tint(img,i)} open={c=>void detail(c)}>
            {#snippet buttons(b)}{@render dealing(i,b)}{/snippet}
          </Slide>
        {/snippet}
      </Deck>
    {/key}
  {:else}
    <div class="fnhero slide live">
      <div class="fnstage">{#if !choosing}<img class="fnscene" src="/friday-night.webp" alt=""/>{/if}</div>
      <div class="fncopy">
        {#if choosing}
          <h1 class="fnunseen">{tab}</h1>
          <div class="fnsoon" role="status" aria-label="Loading"><i></i><i></i><i></i></div>
        {:else}
          <h1><span>{tab==='My list'?'My list':tab}</span></h1>
          <p>{tab==='My list'?'Save movies and shows for later. Everyone at home sees the same list.':loading?'Loading…':'Connect TMDB or Jellyfin for movie and series discovery.'}</p>
          <button class="fnaction" onclick={goSearch}><Search size={18}/> Search titles</button>
        {/if}
      </div>
    </div>
  {/if}
  {#if advising&&!focused&&!query.trim()&&!arriving}<div class="sift" class:belowBar={deep||rated||linking||profilePage}>
    <Viewer/>
    <Chips label="Kind" bind:value={()=>adviceKind,v=>{adviceKind=v;if(v==='connections'||v==='deep'||v==='rated'||v==='profile'){adviceGroup='';top()}moreLists=false}} options={[{value:'',name:'Everything'},{value:'movie',name:'Movies'},{value:'deep',name:'Deep Cuts'},{value:'connections',name:'Connections'},{value:'profile',name:'My profile'},{value:'rated',name:'Ratings'},{value:'tv',name:'TV shows'},{value:'book',name:'Audiobooks'}]}/>
    {#if !deep&&!rated&&!linking&&!profilePage&&adviceGroups.length&&adviceKind!=='book'}<Chips label="Lists" bind:value={()=>adviceGroup,v=>{adviceGroup=v;moreLists=false}} options={[{value:'',name:'All lists'},...adviceGroups.map(value=>({value,name:value}))]}/>{/if}
    {#if !deep&&!rated&&!linking&&!profilePage&&forYou.known&&!forYou.cards.size}<div class="fninfo" role="status">{forYou.error||(hasTmdb?'Request is reading the lists for the first time. That takes a few minutes.':'Connect TMDB in Settings to read the lists.')} <button onclick={()=>forYou.load()}>Look again</button></div>{/if}
  </div>{/if}
  {#if linking&&!focused&&!query.trim()&&!arriving}
    {#key forYou.viewer}<StoryLinks inventory={combined} open={detail} bind:selected={()=>starts[forYou.viewer]??'',v=>starts[forYou.viewer]=v}/>{/key}
  {/if}
  {#if profilePage&&!focused&&!query.trim()&&!arriving}
    {#key forYou.viewer}<ProfileHub inventory={combined} open={detail} ready={new Set(readyNow.filter(i=>i.kind==='movie'&&i.tmdb).map(i=>i.tmdb!))}/>{/key}
  {/if}
  {#if rated&&!focused&&!query.trim()&&!arriving&&!forYou.ratings.some(hidden.visible)}
    <div class="fninfo" role="status">{forYou.error||(!forYou.known?'Loading ratings…':'Tap the star on any cover to rate it. It shows up here.')}</div>
  {/if}
  {#if deep&&!focused&&!query.trim()&&!arriving}
    {#key forYou.viewer}<DeepCuts takeSeed={()=>{const current=inspiration;inspiration=undefined;return current}} inventory={combined} {advice} saved={watchlist} {couch} open={detail} {enrich}
      broken={new Set(watching.filter(w=>w.kind==='movie'&&(w.lost||w.state==='repairing')).map(w=>String(w.tmdb)))}
      learned={ids=>watchedKeys=[...new Set([...watchedKeys,...ids.map(id=>'movie:tmdb:'+id)])]}/>{/key}
  {/if}
  {#if couch&&!focused&&!query.trim()&&(tab==='Movies'||tab==='TV Shows')}
    <Couch bind:age/>
    {#if unfit}<div class="fninfo" role="status">Ages come from Common Sense Media through MDBList, and MDBList isn’t answering. <button onclick={()=>retry++}>Try again</button></div>
    {:else if fit&&!turning&&!fit.rows.length&&!fitting.length}<div class="fninfo" role="status">Common Sense Media has nothing here for someone that young.</div>{/if}
  {/if}
  {#if listTrouble||warning||availabilityWarning||problem}
    <div class="fninfo" role="status">
      {#if listTrouble}{listTrouble}{/if}
      {#if problem}Downloads are off. {problem}{/if}
      {#if warning}{warning} {/if}
      {#if availabilityWarning}Could not check all Jellyfin matches. {/if}
      {#if warning||availabilityWarning}<button disabled={loading} onclick={load}>Retry</button>{/if}
    </div>
  {/if}
  {#if subject&&focused&&!query.trim()}<TitlePage item={enrich(focused)} {info} loading={detailing&&!info} {season} {snapshot} {unavailable} refresh={()=>revision++} waiting={!!finale(focused)||!!mine(focused)} {review} {couch} open={detail}/>{/if}
  {#if subject&&focused&&!query.trim()&&(advising||focused.kind==='movie'&&focused.tmdb)}
    <div class="fninfo" style="display:flex;align-items:center;gap:1rem;flex-wrap:wrap">
      {#if advising&&focused.why}<span>Why this film? <strong>{focused.why}</strong></span>{/if}
      {#if advising}<Verdict item={focused}/>{/if}
      {#if focused.kind==='movie'&&focused.tmdb}
        <button class="fnoutline" onclick={()=>{inspiration=focused;adviceKind='deep';adviceGroup='';switchTo('For you')}}>Go deeper</button>
      {/if}
    </div>
  {/if}
  {#if subject&&focused&&info&&!query.trim()}{#key subject}<Taped show={focused.kind==='tv'} film={{title:info.card?.title??focused.title,year:info.card?.year??focused.year,tmdb:focused.tmdb}} open={detail} held={f=>heldCopy=f}/>{/key}{/if}
  {#if subject&&focused&&info&&!query.trim()}{#key subject}<Connections {info} item={focused} open={detail} {couch}/>{/key}{/if}
  {#snippet stacked(rows:Line[])}{#each rows as row (tab+row.name)}<Shelf {row} track={rotates(row)||(!focused&&!query.trim()&&(advising||tab==='Home'&&row.name==='For you'))} {couch} turning={turning&&!focused&&!query.trim()} open={detail} near={prepare} away={()=>clearTimeout(ahead)}/>{/each}{/snippet}
  {#if movieRequests&&!focused&&!query.trim()&&!aged&&(tab==='Home'||tab==='TV Shows')}
    <Television rows={visibleWatching} home={tab==='Home'}/>
  {/if}
  {#each inside||managing?[]:aisles as aisle,n (aisle.name)}<Aisle {...aisle} {covers} {couch} shown={n?'':aisle.items[Math.min(2,aisle.items.length-1)].id} open={detail} near={prepare} away={()=>clearTimeout(ahead)}/>{/each}
  {@render stacked(shelves.filter(r=>r.own))}
  {#if tab==='Home'&&!focused&&!query.trim()}<Finished titles={finished} cleared={(t,removed,held)=>{if(removed)dropped(t);else watching=watching.map(w=>w.kind===t.kind&&w.id===t.id?{...w,watched:false,kept:held}:w)}}/>{/if}
  {#if reading&&!focused&&!query.trim()&&!arriving}<Moods go={g=>{keep();hear.genre(g)}}/>{/if}
  {#if tab==='Home'&&!focused&&!query.trim()}<Surprise items={readyNow} open={detail}/>{/if}
  {@render stacked(shelves.filter(r=>!r.own))}
  {#if !deep&&!rated&&!linking&&!profilePage&&loading&&!shelves.length&&!aisles.length&&!focused&&!query.trim()&&!['Settings','My list','Archive','Walk in','My store'].includes(tab)}
    {#each [0,1] as n (n)}<div class="fnrow fnblank" aria-hidden="true">
      <div class="fnheading"><i></i></div>
      <div class="fnrail">{#each {length:9} as _,k (k)}<span class="fntile"><span class="fnart" style="animation-delay:{k*90}ms"></span></span>{/each}</div>
    </div>{/each}
  {/if}
  {#if advising&&adviceGroup&&!moreLists&&listRows.length>6&&!focused&&!query.trim()}<div class="fninfo"><button class="fnoutline" onclick={()=>moreLists=true}>Show {listRows.length-6} more</button></div>{/if}
  {#if more&&(tab==='Movies'||tab==='TV Shows')&&!focused&&!query.trim()}<div class="fninfo"><button disabled={paging} onclick={nextPage}>Load more from Jellyfin</button></div>{/if}
  {#if hasTmdb}<div class="fncredit"><img width="86" alt="TMDB" src="https://www.themoviedb.org/assets/2/v4/logos/v2/blue_short-8e7b30f73a4020692ccca9c88bafe5dcb6f8a62a4c6bc55cd9ba82bb2cd95f6c.svg" referrerpolicy="no-referrer"/> <span>This product uses the TMDB API but is not endorsed or certified by TMDB.{lent}</span></div>{/if}
  <QuickRate/>
</div>
