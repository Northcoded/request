<script lang="ts">
  import { appFetch } from "./session";
  import {
    ArrowLeft,
    AudioLines, Library, Download, Bookmark,
    Compass,
    Headphones,
    Activity,
    Settings,
    Search,
    X,
    ArrowRight,
    ChevronRight,
    ChevronLeft,
    AlertCircle,
    RefreshCw,
    SlidersHorizontal,
    Pin,
  } from "lucide-svelte";
  import Cinema from "./Cinema.svelte";
  import SeriesCard from "./SeriesCard.svelte";
  import {bySeries} from "./series";
  import Reel from "./Reel.svelte";
  import { Reels, type Title } from "./downloads.svelte";
  import { along, scene } from "./motion";
  let cinema=$state(true), streaming=$state(false), movieRequests=$state(false), showRequests=$state(false), couch=$state(false);
  let seedTitle=$state(""), seedYear=$state<number>();
  function leave(to:string,title?:string,year?:number,from="Home") {
    cameFrom=from;
    seedTitle=to==="Settings" ? title||"" : "";
    seedYear=year;
    void scene(along(from,"Audiobooks"),()=>{
      navigate(to);
      if(to==="Browse"&&title) find(title,"all");
    });
  }
  let heading=$state("");
  let cameFrom="Home", bookOnTop=false;
  let startTab=$state("Home"), startSearch=$state(false), returning=$state(false);
  /** From the audiobook side to any tab of the main one. */
  function visit(tab:string,search=false,back=false,plain=false){
    void scene(along("Audiobooks",tab),()=>{startTab=tab;startSearch=search;returning=back;discover()},undefined,undefined,plain);
  }
  /** Between the audiobook side's own pages. */
  const turnTo=(name:string)=>void scene("rise",()=>navigate(name));
  /** A book opens over whatever is on screen. */
  function openBook(id:string,title:string,author:string,year?:number,cover?:number){
    const item=id.startsWith("book:")?library.find(b=>"book:"+b.id===id):undefined;
    const known=selections.find(p=>"pick:"+p[0]===id);
    openPreview(item?libraryBook(item):known?pick(known):{key:id,title,author_name:author?[author]:[],first_publish_year:year,cover_i:cover} as Book);
  }
  function discover(){
    cinema=true;selected="Home";seedTitle="";window.scrollTo(0,0);
  }
  onMount(()=>{
    const back=(e:PopStateEvent)=>{
      const wasBook=bookOnTop;bookOnTop=false;
      if(dialog.open)dialog.close();
      if(wasBook)return;
      if(!cinema&&!e.state?.away)visit(cameFrom,false,true,(e as PopStateEvent&{hasUAVisualTransition?:boolean}).hasUAVisualTransition);
    };
    window.addEventListener("popstate",back);
    return ()=>window.removeEventListener("popstate",back);
  });
  import MovieStream from "./MovieStream.svelte";
  import Prowlarr from "./Prowlarr.svelte";
  import { refreshPush } from "./push";
  import SoulSearch from "./SoulSearch.svelte";
  import Soulseek, { type Folder } from "./Soulseek.svelte";
  import {
    friendlyTitle,
    bookQuery as parseBook,
    rankBooks, workKey, uniqueWorks,
  } from "./recordings";
  import { awayAddress, readAddress, titleAddress } from "./address";
  import { colourOf, plain, type Colour } from "./colour";
  import { Known } from "./book.svelte";
  import Banner from "./Banner.svelte";
  import Stamp from "./Stamp.svelte";
  import BookSide from "./BookSide.svelte";
  import Blurb from "./Blurb.svelte";
  import TitleBill from "./TitleBill.svelte";
  import TitleReview from "./TitleReview.svelte";
  import Discovery from "./Discovery.svelte";
  import { onMount, untrack } from "svelte";
  import "../app.css";
  import "./room.css";
  import TopBar from "./TopBar.svelte";
  import Device from "./Device.svelte";
  import { gallery } from './gallery.svelte';
  import {genres, collections, intent, inDuration, matchesGenre, seriesInfo} from "./discover";
  const nav = [
    ["For you", Compass],
    ["Library", Library],
    ["Downloads", Download],
  ] as const;
  const modern = [
    ["Project Hail Mary", "Andy Weir", "A teacher wakes up alone in deep space. To save Earth, he first has to work out why he’s there.", 2021, "Science fiction", "/api/v1/books/cover/isbn/9780593135204"],
    ["The Thursday Murder Club", "Richard Osman", "Four retirees meet to puzzle over cold cases. Then a murder lands on their doorstep.", 2020, "Mystery", "/api/v1/books/cover/isbn/9781984880963"],
    ["James", "Percival Everett", "Jim sets out to protect his family in a retelling of the river journey he shared with Huck Finn.", 2024, "Historical fiction", "/api/v1/books/cover/isbn/9780385550369"],
    ["Tomorrow, and Tomorrow, and Tomorrow", "Gabrielle Zevin", "Two childhood friends reunite at a train station and begin a long, complicated life making games together.", 2022, "Fiction", "/api/v1/books/cover/isbn/9780593321201"],
    ["The Women", "Kristin Hannah", "A young nurse leaves California to serve in Vietnam and comes home to a country that barely acknowledges her service.", 2024, "Historical fiction", "/api/v1/books/cover/isbn/9781250178633"],
    ["Demon Copperhead", "Barbara Kingsolver", "A boy with a gift for drawing tells the story of growing up in foster care in Appalachia.", 2022, "Fiction", "/api/v1/books/cover/isbn/9780063251922"],
  ] as const;
  const picks = [
    [
      "Moby-Dick",
      "Herman Melville",
      "A sailor joins a whaling voyage and slowly discovers the price of Captain Ahab’s obsession.",
      1851,
      "Adventure",
      "/covers/moby-dick.webp",
    ],
    [
      "Pride and Prejudice",
      "Jane Austen",
      "Elizabeth Bennet has made up her mind about Mr Darcy. A letter forces her to reconsider.",
      1813,
      "Romance",
      "/covers/pride-and-prejudice.webp",
    ],
    [
      "Frankenstein",
      "Mary Shelley",
      "A scientist gives life to a creature, abandons it and faces the consequences of its loneliness.",
      1818,
      "Gothic fiction",
      "/covers/frankenstein.webp",
    ],
    [
      "Alice’s Adventures in Wonderland",
      "Lewis Carroll",
      "Alice follows a hurried rabbit into a world where even the rules of language keep changing.",
      1865,
      "Fantasy",
      "/covers/alice.webp",
    ],
    [
      "Treasure Island",
      "Robert Louis Stevenson",
      "A map in a dead sailor’s chest draws Jim Hawkins into a deadly race for buried gold.",
      1883,
      "Adventure",
      "/covers/treasure-island.webp",
    ],
    [
      "Dracula",
      "Bram Stoker",
      "A young solicitor travels to a remote castle in Transylvania. His host has plans that reach far beyond its walls.",
      1897,
      "Gothic horror",
      "/covers/dracula.webp",
    ],
    [
      "The Time Machine",
      "H. G. Wells",
      "A Victorian inventor travels to the distant future and finds humanity divided into two strange societies.",
      1895,
      "Science fiction",
      "/covers/time-machine.webp",
    ],
  ] as const;
  const selections = [...modern,...picks];
  type PickItem = (typeof selections)[number];
  let feature = $state(0),
    spotlight = $derived(picks[(feature + 5) % picks.length]);
  const excerpts: Record<(typeof picks)[number][0], string> = {
    "Dracula": "Left Munich at 8:35 p.m., on 1st May, arriving at Vienna early next morning…",
    "Moby-Dick": "Call me Ishmael.",
    "Pride and Prejudice": "It is a truth universally acknowledged, that a single man in possession of a good fortune, must be in want of a wife.",
    "Frankenstein": "You will rejoice to hear that no disaster has accompanied the commencement of an enterprise which you have regarded with such evil forebodings.",
    "Alice’s Adventures in Wonderland": "Alice was beginning to get very tired of sitting by her sister on the bank…",
    "Treasure Island": "Squire Trelawney, Dr. Livesey, and the rest of these gentlemen having asked me to write down the whole particulars about Treasure Island…",
    "The Time Machine": "The Time Traveller (for so it will be convenient to speak of him) was expounding a recondite matter to us.",
  };
  const savedKey = "request.savedClassics";
  type LibraryItem = {
    id: string; title: string; author: string; reader: string; series: string;
    genres?: string; description: string; seconds: number; added: number; url: string;
    progress: number | null; finished: boolean; last_played: number;
  };
  type LibrarySnapshot = {
    items: LibraryItem[]; synced: number; stale: boolean; progress_available: boolean; refreshing?: boolean;
  };
  let collection = $state<LibrarySnapshot>();
  let syncing = $state(false), syncIssue = $state(""), libraryQuery = $state("");
  let displayLimit = $state(48);
  const allEditions = $derived(collection?.items ?? []);
  const editionsByWork = $derived.by(()=>{
    const groups = new Map<string,LibraryItem[]>();
    for (const item of allEditions) {
      const key=workKey(item.title,item.author,item.id);
      if(!groups.has(key)) groups.set(key,[]);
      groups.get(key)!.push(item);
    }
    for(const rows of groups.values()) {
      rows.sort((a,b)=> b.last_played-a.last_played || Number(b.finished)-Number(a.finished) || b.added-a.added);
    }
    return groups;
  });
  const library=$derived([...editionsByWork.values()].map(rows=>rows[0]));
  function versions(item: LibraryItem) {
    return editionsByWork.get(workKey(item.title,item.author,item.id)) ?? [item];
  }
  const libraryByKey = $derived(new Map(allEditions.map(i => ["abs:" + i.id, i])));
  const matching = $derived(!libraryQuery.trim() ? library : [...editionsByWork.values()]
    .map(rows=>rows.find(i=>normalize([i.title,i.author,i.reader,i.series].join(" ")).includes(normalize(libraryQuery))))
    .filter((i):i is LibraryItem=>!!i));
  const listening = $derived(library.filter(i => !i.finished && i.progress && i.progress < 1)
    .sort((a,b) => b.last_played - a.last_played));
  const inspiration = $derived(listening[0] ?? library.filter(i => i.finished && i.last_played)
    .sort((a,b) => b.last_played - a.last_played)[0]);
  const recommendations = $derived(library.filter(i => inspiration && i.id !== inspiration.id &&
    !i.finished && !i.progress && ((i.author && i.author === inspiration.author) ||
    (i.reader && i.reader === inspiration.reader) ||
    genres.some(g => matchesGenre(i.genres ?? "",g) && matchesGenre(inspiration.genres ?? "",g)))));
  function libraryBook(i: LibraryItem): Book {
    return {key:"abs:" + i.id, title:i.title, author_name:i.author ? [i.author] : [], brief:i.description};
  }
  function matchesBook(i: LibraryItem, b: Book) {
    return workKey(i.title,i.author,"abs:"+i.id)===workKey(b.title,b.author_name.join(", "),b.key);
  }
  function localEdition(book: Book) {
    if (book.key.startsWith("abs:")) return libraryByKey.get(book.key);
    return editionsByWork.get(workKey(book.title,book.author_name.join(", "),book.key))?.[0];
  }
  function relatedBooks(book: Book, edition?: LibraryItem) {
    return library.filter(i => i.id !== edition?.id && !matchesBook(i,book) &&
      ((i.author && book.author_name.includes(i.author)) || (i.reader && i.reader === edition?.reader)
      || (i.series && i.series.split(" · Book ")[0] === edition?.series.split(" · Book ")[0]))).slice(0,5);
  }
  let renewals = 0;
  async function refreshCollection(force = false) {
    if (syncing) return;
    syncing = true;
    try {
      const res = await appFetch("/api/v1/library/books" + (force ? "?refresh=true" : ""),
        {signal: AbortSignal.timeout(95000)});
      if (res.status === 503) {
        syncIssue = "Connect Audiobookshelf in Settings to see your full library.";
        return;
      }
      if (!res.ok) throw Error();
      const next: LibrarySnapshot = await res.json();
      collection = next;
      // The last copy came first. The new one follows.
      if (next.refreshing && ++renewals < 8) setTimeout(() => void refreshCollection(), 2500);
      else if (!next.refreshing) renewals = 0;
      if(force) missingCovers={};
      syncIssue = next.stale ? "Sync failed. Showing the last available library." : "";
      return next;
    } catch {
      syncIssue = collection ? "Sync failed. Showing the last available library." : "Audiobookshelf is unavailable.";
    } finally { syncing = false; }
  }

  let bookmarks = $state<Book[]>([]);
  let saveError = $state(""), saving = $state(false);
  let listVersion = 0;
  function savedBook(book: Book) {
    const classic = selections.find(p => "pick:" + p[0] === book.key);
    const item = libraryByKey.get(book.key);
    return classic ? pick(classic) : item ? libraryBook(item) : book;
  }
  function isSaved(book: Book) { return bookmarks.some(b => b.key === book.key); }
  async function readBookmarks() {
    if (saving || !queue?.enabled) return;
    const version = ++listVersion;
    try {
      const rows: Book[] = await api("bookmarks");
      if (version === listVersion) { bookmarks = rows; saveError = ""; }
    } catch {
      if (version === listVersion) saveError = "Couldn’t refresh household bookmarks.";
    }
  }
  async function toggleBookmark(book: Book) {
    if (saving || !queue) return;
    saving = true;
    ++listVersion;
    const save = !isSaved(book);
    const next = save ? [book, ...bookmarks] : bookmarks.filter(b => b.key !== book.key);
    try {
      if (queue?.enabled) await api("bookmarks", {book, save});
      else localStorage.setItem("request.localBooks",JSON.stringify(next));
      bookmarks = next;
      saveError = "";
    } catch { saveError = "Couldn’t update this bookmark. Try again."; }
    finally { saving = false; }
  }
  async function startShelves() {
    if (!queue) return;
    if (queue.enabled) void refreshCollection();
    try {
      const old = JSON.parse(localStorage.getItem(savedKey) ?? "[]");
      const local = JSON.parse(localStorage.getItem("request.localBooks") ?? "[]");
      const previous: Book[] = Array.isArray(local) ? local.filter(b => b && typeof b.key === "string" &&
        typeof b.title === "string" && Array.isArray(b.author_name)) : [];
      if (Array.isArray(old)) previous.push(...picks.filter(p => old.includes(p[0])).map(pick));
      if (queue.enabled) {
        for (const book of previous) await api("bookmarks",{book,save:true});
        localStorage.removeItem("request.localBooks");
      } else {
        bookmarks = previous;
        localStorage.setItem("request.localBooks", JSON.stringify(previous));
      }
      localStorage.removeItem(savedKey);
    } catch { saveError = "Couldn’t migrate this browser’s saved books."; }
    await readBookmarks();
  }
  function bookCover(book: Book) {
    const item = localEdition(book);
    const key=workKey(book.title,book.author_name.join(", "),book.key);
    const classic=selections.find(p=>workKey(p[0],p[1],"pick:"+p[0])===key);
    const id=book.cover_i || requestedCovers[key];
    const sources = [
      item && "/api/v1/library/books/"+encodeURIComponent(item.id)+"/cover",
      id && id>0 && "/api/v1/books/cover/id/"+id,
      classic?.[5],
    ];
    return sources.find((src):src is string=>!!src && !missingCovers[src]);
  }
  const coverKey = "request.coverIds.v1";
  let requestedCovers = $state<Record<string, number>>({});
  let missingCovers = $state<Record<string, boolean>>({});

  function rememberCover(key: string, book: Book) {
    const id = book.cover_i;
    if (!id || !Number.isSafeInteger(id) || id < 1) return;
    requestedCovers[key] = id;
    requestedCovers[workKey(book.title,book.author_name.join(", "),book.key)] = id;
    try {
      const entries = Object.entries(requestedCovers).slice(-300);
      localStorage.setItem(coverKey, JSON.stringify(Object.fromEntries(entries)));
    } catch {
      // A browser that blocks storage can still show covers for this session.
    }
  }
  function jobCover(job: Job) {
    const key = job.provider === "librivox" ? "librivox:" + job.external_id : job.external_id;
    const id = requestedCovers[key] ?? requestedCovers[workKey(job.title,job.book_author??"",job.external_id)];
    const title = normalize(friendlyTitle(job.title));
    const classic = selections.find(([name, author]) =>
      (!job.book_author || normalize(job.book_author) === normalize(author)) &&
      [name, author + " " + name, name + " " + author].some(label => normalize(label) === title)
    );
    const sources = [
      job.state === "completed" && job.item_id && "/api/v1/activity/" + job.job_id + "/cover",
      Number.isSafeInteger(id) && id > 0 && "/api/v1/books/cover/id/" + id,
      classic?.[5],
    ];
    return sources.find((src): src is string => !!src && !missingCovers[src]);
  }
  function requestBook(book: Book) {
    rememberCover(book.key, book);
    return mutate("requests", { key: book.key, title: book.title });
  }
  function slide(step: number) {
    feature = (feature + step + picks.length) % picks.length;
  }
  function providerLabel(book: Book) {
    if (book.recording) return "LibriVox";
    if (book.key.startsWith("asin:")) return "Audible";
    if (book.key.startsWith("google:")) return "Google Books";
    if (book.key.startsWith("hardcover:")) return "Hardcover";
    return "Open Library";
  }
  type Book = {
    key: string;
    title: string;
    author_name: string[];
    first_publish_year?: number | null;
    cover_i?: number | null;
    ratings_average?: number | null;
    ratings_count?: number | null;
    recording?: string;
    audio?: AudioBook;
    brief?: string;
    engines?: string[];
  };
  type AudioBook = {
    id: string;
    title: string;
    language: string;
    totaltime: string;
    description?: string;
    readers?: string[];
    genres?: string[];
    chapters?: string[];
    sections?: number;
    copyright_year?: string;
    authors: { first_name: string; last_name: string }[];
  };
  type Job = {
    paused?: boolean;
    managed?: boolean;
    command?: string;
    book_author?: string;
    source: string | null;
    bytes_done: number | null;
    bytes_total: number | null;
    speed: number | null;
    peer_position?: number | null;
    progress_at?: number | null;
    client_state?: string | null;
    seed_count?: number | null;
    recovery_lookup?: number | null;
    alternatives?: number;
    one_click?: boolean;
    error: string | null;
    item_id: string | null;
    fallback_from: number | null;
    listing?: string;
    job_id: number;
    external_id: string;
    provider: string;
    state: string;
    attempt: number;
    title: string;
    updated_at: number;
  };
  type Snapshot = {
    enabled: boolean;
    problem?: string | null;
    cursor: number;
    counts: Record<string, number>;
    requests: Job[];
  };
  let selected = $state("Home"),
    mode = $state("all"),
    bookQuery = $state(""),
    loading = $state(false),
    searched = $state(false),
    error = $state(""),
    books = $state<Book[]>([]),
    preview = $state<Book | null>(null);
  let queue = $state<Snapshot>(),
    activity = $state<Job[]>([]),
    queueError = $state(""),
    notice = $state(""),
    busy = $state(false),
    live = $state(false),
    more = $state(false),
    history = $state<Record<number, { state: string; created_at: number }[]>>(
      {},
    );
  let field: HTMLInputElement;
  let source: EventSource | undefined,
    timer: ReturnType<typeof setTimeout>,
    disposed = false,
    version = 0,
    generation = 0,
    limit = 100;
  const terminal = ["completed", "failed", "cancelled"];
  let active = $derived(
    Object.entries(queue?.counts ?? {}).reduce(
      (n, [s, c]) => n + (terminal.includes(s) ? 0 : c),
      0,
    ),
  );
  // Count distinct requests in the latest household snapshot, excluding retry attempts.
  let trending = $derived.by(() => {
    const titles = new Map<string, { title: string; count: number }>();
    const monthAgo = Date.now() / 1000 - 30 * 86400;
    for (const job of queue?.requests ?? []) {
      if (
        job.updated_at < monthAgo ||
        ["cancelled", "failed"].includes(job.state)
      )
        continue;
      const key = normalize(job.title);
      const match = titles.get(key);
      if (match) match.count++;
      else titles.set(key, { title: job.title, count: 1 });
    }
    return [...titles.values()]
      .filter((t) => t.count > 1)
      .sort((a, b) => b.count - a.count)
      .slice(0, 7);
  });
  let expandedJobs=$state<Record<number, boolean>>({});
  function attemptKey(job:Job) {
    return workKey(job.title,job.book_author??"",job.provider+":"+job.external_id);
  }
  const past = $derived(activity.filter(j=>terminal.includes(j.state) && !j.command));
  const unsuccessful = $derived(past.filter(j=>j.state!=="completed"));
  const previousAttempts = $derived.by(()=>{
    const seen=new Set<string>(), previous=new Set<number>();
    // Activity is newest first. Never hide a live transfer.
    for(const j of activity) {
      const key=attemptKey(j);
      if(seen.has(key) && ["cancelled","failed"].includes(j.state)) previous.add(j.job_id);
      seen.add(key);
    }
    return previous;
  });
  async function dismissHistory(rows:Job[]) {
    if(busy || !rows.length) return;
    const ids=rows.slice(0,1000).map(j=>j.job_id);
    if(ids.length>1 && !window.confirm("Clear "+ids.length+" entries from household history? Active downloads and all files will stay in place."))return;
    busy=true;
    try {
      const cleared:number[]=await api("queue/history/clear",{ids});
      const removed=new Set(cleared);
      activity=activity.filter(j=>!removed.has(j.job_id));
      notice=cleared.length===1?"Removed from history.":cleared.length+" entries cleared. Files kept.";
      await refresh();
    } catch {
      notice="Couldn’t clear history. Refresh Downloads and try again.";
    } finally {busy=false;}
  }
  // Movies, shows and audiobooks share one page, sorted by what is happening to them.
  type Entry = {at:number; key:string; job?:Job; title?:Title; group?:Title[]};
  const reels = new Reels(() => !cinema && selected === "Downloads");
  let earlier = $state(false), allReady = $state(false), managing = $state(-1);
  const films = (rows: Title[]) => bySeries([...rows].sort((a,b)=>b.at-a.at)).map((group): Entry => {
    const t=group[0];
    return {at:t.at,key:t.kind==='tv'&&t.tmdb?'tv:'+t.tmdb:t.key,title:t,group:group.length>1?group:undefined};
  });
  const waitingRows=$derived(films(reels.waiting));
  const entries = $derived.by(() => {
    const jobs = (want: (j: Job) => boolean) => activity.filter(want).map((j): Entry => ({at: j.updated_at, key: "book" + j.job_id, job: j}));
    const sort = (rows: Entry[]) => rows.sort((a, b) => b.at - a.at);
    return {
      going: sort([...films(reels.going), ...jobs(j => !terminal.includes(j.state) || !!j.command)]),
      ready: sort([...films(reels.ready), ...jobs(j => j.state === "completed" && !j.command)]),
      stopped: sort([...films(reels.stopped), ...jobs(j => ["failed", "cancelled"].includes(j.state) && !j.command && (earlier || !previousAttempts.has(j.job_id)))]),
    };
  });
  const nameOf = (e: Entry) => e.title ? e.title.title + (e.title.season != null ? ", season " + e.title.season : "") + (e.title.episode ? ", episode " + e.title.episode : "") : friendlyTitle(e.job!.title);
  /** How far along, for the big word in the dark box. */
  function share(e: Entry) {
    const done = e.title?.progress ?? (e.job?.state === "transferring" && e.job.bytes_total && e.job.bytes_done != null ? e.job.bytes_done / e.job.bytes_total : 0);
    return done > 0 ? Math.floor(done * 100) + "%" : "On the way";
  }
  const kinds = $derived.by(() => {
    const all = [...entries.going, ...entries.ready, ...entries.stopped].flatMap(e=>e.group?.map(title=>({...e,title}))??[e]), count = (n: number, one: string) => n ? n + " " + one + (n === 1 ? "" : "s") : "";
    const waiting = (kind: string) => reels.waiting.filter(t => t.kind === kind).length;
    return [count(all.filter(e => e.title?.kind === "movie").length + waiting("movie"), "movie"), count(all.filter(e => e.title?.kind === "tv" && !e.title.episode).length + reels.waiting.filter(t => t.kind === "tv" && !t.subscription).length, "season"), count(all.filter(e => e.title?.episode).length, "episode"), count(reels.waiting.filter(t => t.subscription).length, "subscription"), count(all.filter(e => e.job).length, "audiobook")];
  });
  // A lost title still has its place in Jellyfin, so clearing that one out is a choice of its own.
  const clearable = $derived(Math.min(1000, unsuccessful.length) + reels.stopped.filter(t => !t.home).length);
  async function clearStopped() {
    const books = unsuccessful, films = reels.stopped;
    if (books.length) await dismissHistory(books);
    for (const t of films.filter(t => !t.home)) await reels.dismiss(t);
  }
  function current(book: Book) {
    return queue?.requests.find(
      (j) =>
        book.key ===
        (j.provider === "librivox"
          ? "librivox:" + j.external_id
          : j.external_id),
    );
  }
  async function api(path: string, body?: object) {
    const send = () => appFetch("/api/v1/" + path, {
      keepalive: path === "bookmarks" && !!body,
      signal: AbortSignal.timeout(path === "books/download" ? 118000 : path.startsWith("audiobooks/audiobookbay?") ? 48000 : 16000),
      ...(body
        ? {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(body),
          }
        : {}),
    });
    const retryable=!body && (path.startsWith("books/search?") || path.startsWith("books/browse?"));
    const first=await send().catch((error)=>{
      if(!retryable || !(error instanceof TypeError)) throw error;
      return null;
    });
    const retry=!first || (retryable && [502,503,504].includes(first.status) && !first.headers.has("Retry-After"));
    if(retry) await new Promise(resolve=>setTimeout(resolve,1100));
    const res=retry || !first ? await send() : first;
    if (!res.ok && path.startsWith("audiobooks/audiobookbay?"))
      throw Error(
        (await res.text()).slice(0, 180) || "AudiobookBay is unavailable.",
      );
    if (!res.ok && path === "books/download")
      throw Error(
        res.status === 404
          ? "We couldn’t find a complete recording by this author. Try another title or check More options."
          : res.status===429 ? "Search is busy. Please wait a moment before trying again."
          : [502,503,504].includes(res.status) ? "A source couldn’t finish the search. Please try again in a few minutes."
          : res.status===422 ? "This recording couldn’t be verified. Choose a different one."
          : "Couldn’t start the download. Check Downloads before trying again.",
      );
    if (!res.ok && path.startsWith("queue/jobs/"))
      throw Error(
        "Couldn’t verify this transfer. Refresh Downloads or check your download client.",
      );
    if (!res.ok && (path === "queue" || path.startsWith("queue/jobs")))
      throw Error("HTTP " + res.status + ".");
    if (!res.ok && path.startsWith("soulseek?"))
      throw Error(
        res.status === 429
          ? "Search busy"
          : res.status === 504
            ? "Search timed out"
            : res.status === 502
              ? (await res.text()).slice(0, 90)
              : "Check slskd settings",
      );
    if (!res.ok && path === "soulseek")
      throw Error(
        res.status === 409
          ? "Selection expired. Search again."
          : "Could not queue this folder. Check Soulseek settings.",
      );
    if (!res.ok && path === "audiobooks/audiobookbay/select") {
      throw Error(
        res.status === 422
          ? "No unique torrent hash on this listing. Choose another recording."
          : res.status === 409
            ? "Listing expired. Search again."
            : res.status === 403
              ? "Downloads are disabled. Check server configuration."
              : "Unable to read this listing. Try again.",
      );
    }
    if (!res.ok)
      throw Error(
        res.status === 409
          ? "This request has changed. Check its latest status."
          : res.status === 429
            ? "Please wait a second and try again."
            : "Service unavailable. Please try again.",
      );
    return res.status === 204 ? null : res.json();
  }
  function message(e: unknown) {
    if(e instanceof DOMException && e.name==="TimeoutError") return "That took longer than expected. Check Downloads before trying again.";
    if(e instanceof TypeError) return "Connection lost. Check your home network or VPN and try again.";
    return e instanceof Error ? e.message : "Unable to reach server";
  }
  let lastSync = $state(""),
    refreshing = $state(false),
    activityReady = $state(false);
  async function refresh() {
    refreshing = true;
    let stage = "Queue";
    const v = ++version;
    try {
      const data: Snapshot = await api("queue");
      if (disposed || v !== version) return;
      const initialize = !queue || data.enabled !== queue.enabled;
      const restored = !!queue?.problem && !data.problem;
      queue = data;
      if (restored) providerLoad = loadProviders();
      if (initialize) void startShelves();
      if (!data.enabled) {
        source?.close();
        source = undefined;
        live = false;
        queueError = "";
        activity = [];
        return;
      }
      if (!source && typeof EventSource !== "undefined") {
        source = new EventSource("/api/v1/events?after=" + data.cursor);
        source.onopen = () => (live = true);
        source.onerror = () => (live = false);
        source.addEventListener("queue", () => {
          clearTimeout(timer);
          timer = setTimeout(refresh, 200);
        });
      }
      if (selected === "Downloads") {
        stage = "Downloads";
        const rows: Job[] = [];
        let page: Job[];
        do {
          page = await api(
            "queue/jobs" +
              (rows.length ? "?before=" + rows[rows.length - 1].job_id : ""),
          );
          rows.push(...page);
        } while (page.length === 100 && rows.length < limit);
        if (v === version) {
          activity = rows;
          activityReady = true;
          lastSync = new Date().toLocaleTimeString();
          for (const job of rows) {
            const events = history[job.job_id];
            if (events?.length && events[0].state !== job.state)
              delete history[job.job_id];
          }
          more = page.length === 100;
        }
      }
      if (v === version) queueError = "";
    } catch (e) {
      if (v === version) {
        const reason =
          e instanceof DOMException && e.name === "TimeoutError"
            ? "Timed out."
            : e instanceof Error && e.message.startsWith("HTTP")
              ? e.message
              : "Check the server connection.";
        queueError = stage + " refresh failed. " + reason;
        if (!activityReady && queue?.enabled) activity = queue.requests;
      }
    } finally {
      if (v === version) refreshing = false;
    }
  }
  const defaults = {
    extras: false,
    soul: true,
    books: true,
    audio: true,
    approved: true,
    bay: true,
    libby: true,
    library: "",
    language: "",
    reader: "",
    preferLocal: true,
  };
  type Prefs = typeof defaults;
  let prefs = $state({ ...defaults }),
    draft = $state({ ...defaults }),
    saved = $state("");
  const storageKey = "request.discovery.v1";
  function libraryId(value: string) {
    return (
      value
        .trim()
        .match(
          /^(?:https:\/\/libbyapp\.com\/(?:library|search)\/)?([a-z0-9-]+)(?:\/[^?#]*)?$/i,
        )?.[1]
        ?.toLowerCase() ?? ""
    );
  }
  function libby(title: string) {
    const id = libraryId(prefs.library);
    return id
      ? "https://libbyapp.com/search/" +
          id +
          "/search/query-" +
          encodeURIComponent(title) +
          "/page-1"
      : "https://libbyapp.com/";
  }
  function savePrefs() {
    if (draft.library.trim() && !libraryId(draft.library)) {
      saved = "Enter the library short name or its libbyapp.com/library/ link.";
      return;
    }
    if (
      !(draft.soul && soulEnabled) &&
      !(
        (!soulEnabled || draft.extras) &&
        (draft.books || draft.audio || (draft.approved && queue?.enabled))
      ) &&
      !(draft.bay && bayEnabled)
    ) {
      saved = "Select at least one available search provider.";
      return;
    }
    try {
      const next = {
        ...draft,
        library: libraryId(draft.library),
        language: draft.language.trim(),
        reader: draft.reader.trim(),
      };
      localStorage.setItem(storageKey, JSON.stringify(next));
      prefs = next;
      draft = { ...next };
      advanced = false;
      changeMode("all");
      saved = "Saved on this device.";
    } catch {
      saved = "Browser storage unavailable. Preferences were not saved.";
    }
  }
  function normalize(text: string) {
    return text
      .normalize("NFKD")
      .replace(/\p{M}/gu, "")
      .toLowerCase()
      .replace(/[^\p{L}\p{N}]+/gu, " ")
      .trim();
  }
  function score(book: Book, term: string) {
    const title = normalize(book.title);
    let rank =
      title === term
        ? 100
        : title.startsWith(term)
          ? 60
          : title.includes(term)
            ? 35
            : 0;
    if (prefs.preferLocal && book.engines?.length) rank += 25;
    if (book.recording) rank += 5;
    if (
      prefs.language &&
      normalize(book.audio?.language ?? "") === normalize(prefs.language)
    )
      rank += 20;
    if (
      prefs.reader &&
      book.audio?.readers?.some((r) =>
        normalize(r).includes(normalize(prefs.reader)),
      )
    )
      rank += 30;
    return rank;
  }
  type BaySource = {
    key: string;
    title: string;
    url: string;
    tracks: number;
    bytes: number;
  };
  let approvals = $state<BaySource[]>([]);
  let bayNotice = $state("");
  const listingId = (url: string) => url.split("#")[0].replace(/\/+$/, "");
  let directBay = $state(false);
  let viaTorBox = $state(false), directVox = $state(false);
  async function getListing(source: Listing, direct = false) {
    if (
      direct &&
      !window.confirm(
        "Download “" +
          source.title +
          (viaTorBox
            ? "” with TorBox? Confirm you have permission to download this recording. TorBox may share it while it downloads."
            : "” with qBittorrent? Confirm you have permission to download and seed this recording. The client may share it while downloading."),
      )
    )
      return;
    if (busy) return;
    busy = true;
    soulNotice = "";
    bayNotice = "";
    try {
      const row: Job = direct
        ? await api("audiobooks/audiobookbay/select", {
            url: source.url,
            authorized: true,
          })
        : await api("audiobooks/audiobookbay/approved", { url: source.url });
      bayNotice =
        row.state === "completed"
          ? "Already available in Audiobookshelf."
          : "Saved to the household queue. Follow progress in Downloads.";
      if (direct || simple) navigate("Downloads");
      else await refresh();
    } catch (e) {
      bayNotice = message(e);
    } finally {
      busy = false;
    }
  }
  type Listing = { title: string; url: string; details?: string; cover?: string };
  let soulEnabled = $state(false),
    directSoul = $state(false),
    folders = $state<Folder[]>([]),
    soulNotice = $state(""),
    soulLoading = $state(false),
    soulDone = $state(false),
    searchedAll = $state(false);
  const focused = $derived(soulEnabled && !prefs.extras);
  let advanced = $state(false),
    shown = $state(5);
  const simple = $derived(focused && !advanced);
  let submitted = $state("");
  let listings = $state<Listing[]>([]);
  let failedBook=$state<Book>();
  let recent = $state<Job>();
  let elapsed=$state(0);
  const tracked=$derived.by(()=>{
    if (!recent?.job_id || !queue) return recent;
    let row=queue.requests.find(j=>j.job_id===recent?.job_id) ?? recent;
    for (const job of [...queue.requests].reverse()) {
      if (job.fallback_from===row.job_id) row=job;
    }
    return row;
  });
  let resolving = $state(""),
    downloadError = $state("");
  const canSoul = $derived(prefs.soul && directSoul);
  const canBay = $derived(prefs.bay && directBay);
  // LibriVox needs no key, so its recordings show wherever they can be downloaded.
  const canVox = $derived(prefs.audio && directVox);
  const canGet = $derived(canSoul || canBay || canVox);
  async function downloadBook(book: Book) {
    if (busy) return;
    if (!window.confirm("Download “" + book.title + "”? Confirm you have permission to download this recording." +
      (canBay ? " If a torrent is used, it can also share the files from your internet connection." : ""))) return;
    if (dialog.open) dialog.close();
    busy = true;
    failedBook=undefined;
    recent=undefined;
    resolving = book.title;
    const started=Date.now();
    elapsed=0;
    const tick=setInterval(()=>elapsed=Math.floor((Date.now()-started)/1000),1000);
    downloadError = "";
    try {
      const row: Job = await api("books/download", {
        title: book.title,
        author: book.author_name[0],
        soul: canSoul,
        bay: canBay,
        authorized: true,
      });
      rememberCover(row.external_id, book);
      if(selected!=="Downloads") recent={...row,title:row.title||book.title};
      await refresh();
    } catch (e) {
      failedBook=book;
      downloadError = book.title + " · " + message(e);
    } finally {
      busy = false;
      clearInterval(tick);
      resolving = "";
    }
  }
  let shelfName = $state("trending"),
    shelfAuthor = $state(""),
    shelfBusy = $state(false),
    shelfError = $state(""),
    shelfBooks = $state<Book[]>([]);
  let shelfVersion = 0;
  let suggestedAuthor = $derived(
    inspiration?.author || queue?.requests.find(
      (j) => j.book_author && !["failed", "cancelled"].includes(j.state),
    )?.book_author,
  );
  let bio=$state(""), attribution=$state(""), missing=$state(false), page=$state(1), moreWorks=$state(false);
  const visibleWorks=$derived(shelfBooks.filter(b=>!missing || !localEdition(b)));
  const narrators=$derived.by(()=>{
    const counts=new Map<string,number>();
    for(const i of library) if(i.reader) counts.set(i.reader,(counts.get(i.reader)??0)+1);
    return [...counts].sort((a,b)=>b[1]-a[1]).slice(0,6);
  });
  const seriesGroups=$derived.by(()=>{
    const groups=new Map<string,LibraryItem[]>();
    for (const item of library) {
      if(!item.series || (shelfName==="author" && normalize(item.author)!==normalize(shelfAuthor))) continue;
      const {name}=seriesInfo(item.series);
      const key=item.author+" / "+name;
      if(!groups.has(key)) groups.set(key,[]);
      groups.get(key)!.push(item);
    }
    return [...groups.values()].map(items=>{
      items.sort((a,b)=>(seriesInfo(a.series).position??Infinity)-(seriesInfo(b.series).position??Infinity));
      const numbers=new Set(items.map(i=>seriesInfo(i.series).position));
      const gaps:number[]=[];
      for(let n=1;n<Math.min(101,Math.max(0,...items.map(i=>seriesInfo(i.series).position??0)));n++)
        if(!numbers.has(n)) gaps.push(n);
      return {items,gaps,name:seriesInfo(items[0].series).name};
    });
  });
  const localShelf=$derived.by(()=>{
    if(shelfName==="narrator") return library.filter(i=>i.reader===shelfAuthor);
    if(shelfName===collections[3]) return seriesGroups.flatMap(({items})=>items.filter((i,k)=>
      k>0 && items[k-1].finished && !i.finished && !i.progress &&
      (seriesInfo(items[k-1].series).position??-2)+1===seriesInfo(i.series).position));
    return library.filter(i=>i.seconds>0 && (shelfName===collections[0] ? i.seconds<18000 :
      shelfName===collections[1] ? i.seconds>=18000 && i.seconds<=43200 : i.seconds>43200));
  });
  async function browse(name: string, author = "", next=1) {
    const n = ++shelfVersion;
    shelfName = name;
    shelfAuthor = author;
    shelfBusy = true;
    shelfError = "";
    if(next===1) {
      shelfBooks=[]; bio=""; attribution=""; missing=false; moreWorks=false; page=1;
    }
    if(collections.includes(name) || name==="narrator") {shelfBusy=false; return;}
    const params = new URLSearchParams({ shelf: author ? "author" : name });
    if (author) params.set("author", author);
    if(genres.includes(name)){params.set("shelf","genre");params.set("genre",name.toLowerCase());}
    try {
      if(name==="author") {
        try {
          const data:{works:Book[]; biography?:string;source?:string;more:boolean}=await api(
            "books/author?"+new URLSearchParams({name:author,page:String(next)}));
          if(n!==shelfVersion)return;
          if(next===1){bio=data.biography??"";attribution=data.source??"";}
          shelfBooks=uniqueWorks([...new Map([...shelfBooks,...data.works].map(b=>[b.key,b])).values()]);
          moreWorks=data.more;page=next;return;
        } catch(e) {if(next>1)throw e;}
      }
      const results: Book[] = await api("books/browse?" + params);
      if (n !== shelfVersion) return;
      shelfBooks = uniqueWorks(results).filter(
        (b) =>
          name !== "suggested" || (!localEdition(b) && !queue?.requests.some((j) => sameBook(j, b))),
      );
    } catch {
      if (n === shelfVersion)
        shelfError =
          "This shelf couldn’t load. You can still search or browse the classics.";
    } finally {
      if (n === shelfVersion) shelfBusy = false;
    }
  }
  function viewAuthor(author: string) {
    dialog.close();
    navigate("Home");
    void browse("author", author);
    requestAnimationFrame(() =>
      document.getElementById("browse")?.scrollIntoView({ block: "start" }),
    );
  }
  function sameBook(j: Job, b: Book) {
    return (
      !!j.book_author &&
      normalize(j.book_author) === normalize(b.author_name[0] ?? "") &&
      normalize(j.title) === normalize(b.title) &&
      !["failed", "cancelled"].includes(j.state)
    );
  }
  type Edition = {
    provider: string;
    title: string;
    author: string;
    reader: string;
    series: string;
    position: string;
    minutes?: number;
    details: string;
  };
  let editions = $state<Record<string, Edition[]>>({});
  async function loadEditions(book: Book) {
    if (editions[book.key] || !book.author_name[0]) return;
    const q = encodeURIComponent(
      (book.title + " " + book.author_name[0]).slice(0, 120),
    );
    try {
      const data: { hits: Edition[] } = await api(
        "explore?metadata_only=true&q=" + q,
      );
      editions[book.key] = data.hits.filter(
        (h) =>
          normalize(h.title) === normalize(book.title) &&
          normalize(h.author) === normalize(book.author_name[0]),
      );
    } catch {
      /* Work descriptions and library checks are independent. */
    }
  }
  function lookingAgain(job:Job) {
    return job.state==="transferring" && !!job.recovery_lookup && job.recovery_lookup>0 &&
      job.updated_at-job.recovery_lookup<50 && !job.alternatives && !!job.progress_at &&
      job.updated_at-job.progress_at>=900;
  }
  /** Request runs these transfers, so it can pause, restart and remove them. */
  const ours=(j:Job)=>["slskd","audiobookbay"].includes(j.provider) || j.source==="LibriVox";
  function phase(job: Job) {
    if(job.command) return ({pause:"Pausing",resume:"Resuming",restart:"Restarting",remove:"Removing"} as Record<string,string>)[job.command] ?? "Updating";
    if(job.paused) return "Paused";
    if(job.state==="transferring") {
      if (lookingAgain(job)) return "Looking for another recording";
      if (job.error?.startsWith("No progress")) return "Stalled";
      const label=({metadata:"Getting file details",queued:"Queued",stalled:"Stalled",stopped:"Stopped in qBittorrent",
        cloud:"TorBox is downloading",copying:job.source==="LibriVox"?"Downloading":"Copying from TorBox",checking:"Checking files",moving:"Moving files",allocating:"Preparing storage"} as Record<string,string>)[job.client_state??""];
      if(label)return label;
      if(job.peer_position!=null && !job.speed)return "Waiting in line";
      if(!job.bytes_total || job.bytes_done==null)return "Waiting for progress";
      if(!job.speed && !job.bytes_done)return "Waiting for data";
      return "Downloading";
    }
    return ({requested:"Requested",searching:"Searching",awaiting_selection:"Choose a recording",queued:"Queued",
      verifying:"Checking audio",importing:"Adding to library",completed:"Ready",failed:"Failed",cancelled:"Cancelled"} as Record<string,string>)[job.state] ?? job.state;
  }
  function durationLabel(seconds:number) {
    if(seconds<60)return Math.max(1,Math.ceil(seconds))+" sec";
    if(seconds<3600)return Math.ceil(seconds/60)+" min";
    return Math.floor(seconds/3600)+" hr "+Math.floor(seconds%3600/60)+" min";
  }
  function transferSummary(j: Job) {
    const parts:string[]=[];
    if(j.bytes_total && j.bytes_total>0 && j.bytes_done!=null){
      parts.push(Math.min(100,Math.floor(j.bytes_done*100/j.bytes_total))+"%",size(j.bytes_done)+" of "+size(j.bytes_total));
    } else if(j.client_state==="metadata")parts.push("Waiting for "+(j.source==="TorBox"?"TorBox":"qBittorrent")+" to report the file size");
    else parts.push(j.bytes_done ? size(j.bytes_done)+" received" : "The download client hasn’t reported a size yet");
    if(j.peer_position!=null)parts.push("Queue position "+j.peer_position);
    if(j.seed_count!=null)parts.push(j.seed_count+" connected seed"+(j.seed_count===1?"":"s"));
    if(!j.paused && j.speed && j.speed>0) {
      parts.push(size(j.speed)+"/s");
      if(j.bytes_total && j.bytes_done!=null && j.bytes_total>j.bytes_done)
        parts.push("about "+durationLabel((j.bytes_total-j.bytes_done)/j.speed)+" left");
    } else if(!j.paused && j.progress_at && j.updated_at-j.progress_at>=30 && !["checking","moving","allocating","stopped"].includes(j.client_state??"")) {
      parts.push("No new data for "+durationLabel(j.updated_at-j.progress_at));
      if (j.one_click && j.managed && j.alternatives!=null && !lookingAgain(j)) {
        parts.push(j.alternatives ? j.alternatives+" backup recording"+(j.alternatives===1?"":"s")+" saved" : "No backup recording saved");
      }
    }
    return parts.join(" · ");
  }
  function explain(job: Job) {
    if (job.error?.startsWith("No progress") && lookingAgain(job))
      return "Keeping this transfer open while checking for a different match.";
    if (job.error?.startsWith("No progress") && job.recovery_lookup!=null && !job.alternatives)
      return "Couldn’t find another matching recording. You can keep waiting or search again.";
    if(job.error==="qBittorrent login failed")return "qBittorrent couldn’t sign in on this attempt. Check Test login in Settings.";
    if (job.error === "Transfer failed")
      return "The download client reported a failed transfer. Restart it or search for a different recording.";
    if (["Client connection failed","qBittorrent connection failed","Service rejected request","slskd rejected transfer lookup"].includes(job.error ?? ""))
      return job.state === "failed"
        ? "A service was unavailable for too long. Check its address and network connection, then restart."
        : "A service isn’t responding. Request will keep trying for up to a day.";
    if (job.error === "TorBox isn’t responding" || job.error === "TorBox is busy")
      return job.state === "failed"
        ? "TorBox was unavailable for too long. Restart to continue."
        : job.error+". Request will keep trying for up to a day.";
    if (job.error === "archive.org isn’t responding" || job.error === "LibriVox isn’t responding")
      return job.state === "failed"
        ? "LibriVox’s files couldn’t be reached for too long. Restart to continue."
        : job.error+". Request will keep trying for up to a day.";
    if (job.error?.startsWith("LibriVox has no complete"))
      return "LibriVox lists this recording, but not all of its files are there. Try another version.";
    if (job.error === "Awaiting Audiobookshelf indexing")
      return job.state === "failed"
        ? "Audiobookshelf never listed this book. The files are saved. Check its library folder, then restart."
        : "Audiobookshelf hasn’t listed this book yet. Request will keep checking for up to six hours.";
    if (job.error === "Audio verification failed")
      return "A track could not be read. Check the files or try another recording.";
    return job.error;
  }
  function toggleOptions() {
    advanced = !advanced;
    mode = "all";
    if (selected === "Browse" && submitted) void searchBooks();
    else changeMode("all");
  }
  function manage(job: Job, command: string) {
    const active =
      ["queued", "transferring"].includes(job.state) ||
      (job.state === "failed" &&
        job.managed &&
        !job.error?.startsWith("Could not remove."));
    const question =
      command === "restart"
        ? "Restart this transfer?"
        : active
          ? "Cancel this transfer and remove unfinished files where possible? Completed books will be kept."
          : "Remove this entry from Downloads? Library files will be kept.";
    if (window.confirm(question))
      void mutate("queue/jobs/" + job.job_id + "/" + command);
  }
  async function downloadAgain(job: Job) {
    if (busy || !window.confirm("Download “" + job.title + "” again? This only works if the book was deleted from Audiobookshelf. Confirm you have permission to download this recording.")) return;
    busy = true;
    notice = "";
    try {
      await api("activity/" + job.job_id + "/retry", {});
      delete libraryChecks[job.job_id];
      notice = "Requested again.";
    } catch (e) {
      libraryChecks[job.job_id] = e instanceof Error && e.message.startsWith("This request has changed")
        ? "Audiobookshelf still lists this book, or couldn’t be checked. Delete it there first."
        : message(e);
    } finally {
      await refresh();
      busy = false;
    }
  }
  function searchAgain(job: Job) {
    advanced = false;
    find(
      job.book_author
        ? job.title + " by " + job.book_author
        : friendlyTitle(job.title),
      "all",
    );
  }
  let soulTarget=$state<{title:string;author:string;job?:Job}>();
  function trySoul(title:string,author="",job?:Job) {
    endHover();
    soulTarget={title,author,job};
  }
  async function searchSoul(query:string):Promise<Folder[]> {
    try {return await api("soulseek?q="+encodeURIComponent(query));}
    catch(e) {throw Error(message(e));}
  }
  async function chooseSoul(folder:Folder) {
    const target=soulTarget;
    if (!target || busy) return;
    const original=target.job;
    const activeTorrent=original && !terminal.includes(original.state);
    const prompt=activeTorrent ? "Request will pause the current torrent before starting Soulseek. Its files will stay in place. " : "";
    if (!window.confirm(prompt+"Download “"+folder.title+"” from "+folder.peer+"? Confirm you have permission to use this recording.")) return;
    busy=true;
    let paused=false;
    try {
      if (activeTorrent) {
        const read=async()=>((await api("queue/jobs")) as Job[]).find(j=>j.job_id===original.job_id);
        let row=await read();
        if (!row || row.state!=="transferring" || row.command || row.provider!=="audiobookbay")
          throw Error("The transfer changed. Check Downloads before switching.");
        if (!row.paused && row.client_state!=="stopped") {
          if (!row.managed) throw Error("Stop this torrent in qBittorrent before choosing a recording.");
          await api("queue/jobs/"+row.job_id+"/pause",{});
          for(let n=0;n<15;n++) {
            await new Promise(resolve=>setTimeout(resolve,700));
            row=await read();
            if (!row?.command) break;
          }
          if (!row?.paused || row.command || row.state!=="transferring")
            throw Error("Couldn’t confirm the pause. Check Downloads before switching.");
          paused=true;
        }
      }
      const queued:Job=await api("soulseek",{id:folder.id,authorized:true});
      const book=books.find(b=>b.title===target.title && b.author_name[0]===target.author);
      if(book && queued.external_id) rememberCover(queued.external_id,book);
      soulTarget=undefined;
      recent=undefined;
      downloadError="";
      navigate("Downloads");
      notice=paused ? "Soulseek queued. The torrent is paused and its files were kept." : "Soulseek recording selected.";
    } catch(e) {
      throw Error(message(e)+(paused ? " Your torrent is paused. You can resume it in Downloads." : ""));
    } finally {busy=false;}
  }
  async function downloadFolder(f: Folder) {
    if (
      busy ||
      !window.confirm(
        simple
          ? "Request “" +
              friendlyTitle(f.title) +
              "”? Confirm you have permission to download this recording."
          : "Download " +
              f.files.length +
              " matching audio file(s) for “" +
              f.title +
              "” from " +
              f.peer +
              "? Confirm you have permission to download this recording.",
      )
    )
      return;
    busy = true;
    bayNotice = "";
    soulNotice = "";
    try {
      await api("soulseek", { id: f.id, authorized: true });
      navigate("Downloads");
    } catch (e) {
      soulNotice = message(e);
    } finally {
      busy = false;
    }
  }
  let providerLoad: Promise<void> | undefined;
  function loadProviders() {
    return api("providers")
      .then((items: { id: string; discovery: boolean; acquisition?: boolean }[]) => {
        soulEnabled = items.some((i) => i.id === "slskd" && i.discovery);
        directSoul = items.some((i) => i.id === "soul-download" && i.discovery);
        bayEnabled = items.some((i) => i.id === "audiobookbay" && i.discovery);
        directBay = items.some((i) => i.id === "bay-download" && i.discovery);
        viaTorBox = items.some((i) => i.id === "bay-torbox");
        directVox = items.some((i) => i.id === "librivox" && i.acquisition);
        if (selected === "Home" && !shelfVersion) void browse("trending");
      })
      .catch(() => {});
  }
  let bayEnabled = $state(false);
  onMount(() => {
    const {away}=readAddress(location.href);
    cinema=!away;
    if (away) {selected=away; window.history.replaceState({away:true},"");}
    placed=true;
    // Its contents load on opening it, once the saved preferences below have been read.
    if (away==="Settings") queueMicrotask(()=>navigate("Settings"));
    void appFetch("/api/v1/debrid/capabilities").then(r=>r.json()).then(data=>{streaming=!!data.stream_poc;movieRequests=!!data.movie_requests;showRequests=!!data.show_requests;couch=!!data.ages;gallery.on=!!data.pictures}).catch(()=>{});
    const clicked = (e:MessageEvent) => {
      if (e.data?.open==="/?view=downloads") {dialog.close(); navigate("Downloads");}
      else if (e.data?.open && !cinema) discover();
    };
    if (window.isSecureContext && "serviceWorker" in navigator) {
      navigator.serviceWorker.addEventListener("message",clicked);
      void navigator.serviceWorker.register("/request-worker.js")
        .then(()=>refreshPush()).catch(()=>{});
    } else void refreshPush();
    try {
      const ids = JSON.parse(localStorage.getItem(coverKey) ?? "{}");
      if (ids && typeof ids === "object" && !Array.isArray(ids)) requestedCovers = ids;
    } catch {
      // Ignore unreadable cached artwork IDs.
    }
    try {
      const stored = JSON.parse(localStorage.getItem(storageKey) ?? "null");
      if (
        stored &&
        Object.keys(defaults).every(
          (k) =>
            (stored[k] === undefined && ["extras", "soul"].includes(k)) ||
            typeof stored[k] === typeof defaults[k as keyof Prefs],
        )
      ) {
        prefs = { ...defaults, ...stored };
        draft = { ...prefs };
      }
    } catch {
      saved = "Using default providers.";
    }
    providerLoad = loadProviders();
    void refresh();
    const syncTimer = setInterval(() => {
      if (!document.hidden && queue?.enabled) void refreshCollection();
    }, 300000);
    const bookmarkTimer = setInterval(() => {
      if (!document.hidden) void readBookmarks();
    }, 30000);
    let polls = 0;
    const poll = setInterval(() => {
      polls++;
      if (selected === "Settings" && queue?.enabled) void loadOffline();
      if (
        !refreshing &&
        (!live || queueError || (selected === "Downloads" && (active || polls%5===0)) || (tracked && active))
      )
        void refresh();
    }, 4000);
    return () => {
      disposed = true;
      source?.close();
      clearTimeout(timer);
      clearInterval(poll);
      navigator.serviceWorker?.removeEventListener("message",clicked);
      clearInterval(syncTimer);
      clearInterval(bookmarkTimer);

      endHover();
    };
  });
  async function mutate(path: string, body: object = {}) {
    if (busy) return;
    busy = true;
    notice = "";
    try {
      await api(path, body);
      notice =
        path === "requests"
          ? "Saved to the household queue."
          : path.endsWith("retry")
            ? "Requested again."
            : path.endsWith("remove")
              ? "Removal requested."
              : path.endsWith("restart")
                ? "Restart requested."
                : path.endsWith("/pause")
                  ? "Pause requested."
                  : path.endsWith("/resume")
                    ? "Resume requested."
                    : "Request cancelled.";
    } catch (e) {
      notice = message(e);
    } finally {
      await refresh();
      busy = false;
    }
  }
  let checkingJob = $state<number>();
  let libraryChecks = $state<Record<number,string>>({});
  async function verifyImport(job: Job) {
    if (syncing || checkingJob != null || !job.item_id) return;
    checkingJob = job.job_id;
    try {
      const snapshot = await refreshCollection(true);
      if (!snapshot || snapshot.stale || snapshot.synced < job.updated_at) {
        libraryChecks[job.job_id] = "Couldn’t get a current library list. Try again in a moment.";
        return;
      }
      const item = snapshot.items.find(book=>book.id===job.item_id);
      const checked = new Date(snapshot.synced*1000).toLocaleString();
      if (!item) {
        libraryChecks[job.job_id] = "This item wasn’t in Audiobookshelf at " + checked + ". Check the library folder and rescan.";
        return;
      }
      const parts = ["Found in Audiobookshelf at " + checked, item.title];
      if (item.seconds>0) parts.push(durationLabel(item.seconds));
      if (job.source==="Audiobookshelf") parts.push("Already in your library");
      else {
        try {
          const events: {state:string}[] = await api("activity/"+job.job_id+"/history");
          const states = events.map(event=>event.state).reverse();
          const verify = states.lastIndexOf("verifying");
          const imported = states.lastIndexOf("importing");
          if (verify>=0 && imported>verify && states.at(-1)==="completed") {
            parts.push("File checks and import completed");
            if (job.bytes_done) parts.push(size(job.bytes_done));
          } else parts.push("Transfer history incomplete");
        } catch { parts.push("Transfer history unavailable"); }
      }
      if (job.fallback_from) parts.push("Automatic retry succeeded");
      libraryChecks[job.job_id] = parts.join(" · ");
    } finally { checkingJob = undefined; }
  }
  async function showHistory(id: number) {
    if (history[id]) {
      delete history[id];
      return;
    }
    try {
      history[id] = await api("activity/" + id + "/history");
    } catch {
      notice = "History unavailable.";
    }
  }
  type OfflineRecord = {
    id: number;
    title: string;
    state: string;
    token: string;
    bytes: number;
    checked: number | null;
    expires: number | null;
    error: string | null;
  };
  let offline = $state<{ enabled: boolean; records: OfflineRecord[] }>(),
    offlineError = $state(""),
    offlineBusy = $state(false);
  async function loadOffline() {
    if (offlineBusy) return;
    offlineBusy = true;
    try {
      offline = await api("offline");
      offlineError = "";
    } catch {
      offlineError =
        "Backup status is unavailable. Check the LAN queue setting.";
    } finally {
      offlineBusy = false;
    }
  }
  let storedBytes = $derived(
    offline?.records.reduce(
      (sum, r) => sum + (r.state === "verified" ? r.bytes : 0),
      0,
    ) ?? 0,
  );
  let suggesting = $state(false);
  let suggestions = $derived(
    bookQuery.trim().length >= 2
      ? [
          ...new Set([
            ...selections.map((p) => p[0]),
            ...(queue?.requests.map((j) => j.title) ?? []),
            ...books.map((b) => b.title),
          ]),
        ]
          .filter((t) => normalize(t).includes(normalize(bookQuery)))
          .slice(0, 5)
      : [],
  );
  // The address follows the page on this side too.
  let placed=$state(false);
  $effect(()=>{
    const address=awayAddress(selected);
    if(!placed||cinema||location.pathname+location.search===address)return;
    window.history.replaceState(window.history.state,"",address);
  });
  function navigate(name: string) {
    // So the phone's Back button returns to where the person was instead of leaving the site.
    if(cinema) {window.history.pushState({away:true},"");bookOnTop=false;}
    if(name==="For you") name="Home";
    cinema=false;
    if(name==="Home" && shelfName==="author") void browse("trending");
    suggesting = false;
    selected = name;
    notice = "";
    endHover();
    window.scrollTo(0, 0);
    if (name === "Library" && queue?.enabled) {
      libraryQuery = "";
      displayLimit = 48;
      void readBookmarks();
      void refreshCollection();
    }
    if (name === "Downloads") {
      recent=undefined;
      limit = 100;
      void refresh();
    }
    if (name === "Browse" && !bookQuery.trim()) field.focus();
    if (name === "Settings") {
      draft = { ...prefs };
      saved = "";
      void loadOffline();
      void loadSettings();
      void loadEngines();
    }
  }
  function changeMode(next: string) {
    smart="";
    matchedEditions={};
    submitted = "";
    generation++;
    mode = next;
    searched = false;
    loading = false;
    folders = [];
    soulLoading = false;
    soulDone = false;
    soulNotice = "";
    searchedAll = false;
    listings = [];
    approvals = [];
    bayNotice = "";
    books = [];
    error = "";
  }
  let smart=$state("");
  let matchedEditions=$state<Record<string,Edition>>({});
  async function searchIntent(f:NonNullable<ReturnType<typeof intent>>,id:number) {
    const reader=(value:string)=>!f.narrator || normalize(value).includes(normalize(f.narrator));
    const owned=allEditions.filter(i=>reader(i.reader) && inDuration(i.seconds,f)
      && (!f.genre || matchesGenre(i.genres??"",f.genre))
      && (!f.term || normalize(i.author+" "+i.title).includes(normalize(f.term))));
    const verify=!!(f.narrator || f.seconds);
    smart= f.genre || f.term ? (verify ? "Library and up to four catalog titles with matching recording details" : "Library and catalog") : "Your Audiobookshelf library";
    try {
      if(id!==generation)return;
      books=uniqueWorks(owned.map(libraryBook));
      if(!f.genre && !f.term)return;
      const path=f.genre ? "books/browse?"+new URLSearchParams({shelf:"genre",genre:f.genre,author:f.term})
        : "books/search?"+new URLSearchParams({q:f.term});
      const results:Book[]=await api(path);
      if(id!==generation)return;
      const pool=uniqueWorks(results).filter(b=>!localEdition(b) && (!f.term ||
        normalize([...b.author_name,b.title].join(" ")).includes(normalize(f.term))));
      if(verify) {
        await Promise.all(pool.slice(0,4).map(loadEditions));
        if(id!==generation)return;
      }
      const found=verify ? pool.slice(0,4).filter(b=>{
        const matchingEdition=editions[b.key]?.find(e=>reader(e.reader) && inDuration((e.minutes??0)*60,f));
        if(matchingEdition) matchedEditions[b.key]=matchingEdition;
        return !!matchingEdition;
      }) : pool;
      books=[...books,...found];
      for(const b of found.slice(0,5))void checkOwnership(b);
    } catch {
      if(id===generation) smart="Catalog unavailable · Showing library matches only";
    } finally {if(id===generation) loading=false;}
  }
  async function searchBooks() {
    smart="";
    matchedEditions={};
    navigate("Browse");
    submitted = bookQuery.trim();
    const id = ++generation;
    shown = 5;
    searched = true;
    loading = true;
    error = "";
    folders = [];
    soulLoading = false;
    soulDone = false;
    soulNotice = "";
    searchedAll = false;
    listings = [];
    approvals = [];
    bayNotice = "";
    books = [];
    await providerLoad;
    if (id !== generation) return;
    const criteria=!advanced && !prefs.extras && intent(submitted);
    if(criteria) {downloadError="";await searchIntent(criteria,id);return;}
    if (simple || (focused && !["all", "bay", "soul", ...(canVox ? ["audio"] : [])].includes(mode)))
      mode = "all";
    if (simple) {
      downloadError = "";
      const input = submitted;
      const { title, author } = parseBook(input);
      const params = new URLSearchParams({ q: title });
      if (author) params.set("author", author);
      try {
        const found: Book[] = await api("books/search?" + params);
        if (generation === id) {
          books = uniqueWorks(rankBooks(input, found));
          for (const book of books.slice(0, shown)) void checkOwnership(book);
        }
      } catch {
        if (generation === id)
          error = "Book search is unavailable. Try again or open More options.";
      } finally {
        if (generation === id) loading = false;
      }
      return;
    }
    searchedAll = mode === "all";
    const term = normalize(submitted);
    const query = encodeURIComponent(submitted);
    const merged = new Map<string, Book>();
    const failed: string[] = [];
    const searches: Promise<void>[] = [];
    function update() {
      if (id !== generation) return;
      books = [...merged.values()].sort(
        (a, b) =>
          score(b, term) - score(a, term) ||
          a.title.localeCompare(b.title) ||
          a.key.localeCompare(b.key),
      );
      error = failed.length ? failed.join(" · ") : "";
    }
    function search(label: string, path: string, accept: (data: any) => void) {
      searches.push(
        api(path + "?q=" + query)
          .then(accept)
          .catch((e) =>
            failed.push(
              label === "AudiobookBay"
                ? message(e)
                : label + " unavailable. Try again shortly.",
            ),
          )
          .then(update),
      );
    }
    if (prefs.soul && soulEnabled && (mode === "all" || mode === "soul")) {
      soulLoading = true;
      searches.push(
        api("soulseek?q=" + query)
          .then((items: Folder[]) => {
            if (id === generation) {
              folders = items;
              soulDone = true;
            }
          })
          .catch((e) => void failed.push("Soulseek (" + message(e) + ")"))
          .finally(() => {
            if (id === generation) soulLoading = false;
            update();
          }),
      );
    }
    if (prefs.bay && bayEnabled && (mode === "all" || mode === "bay")) {
      searches.push(
        api("audiobooks/audiobookbay/approved")
          .then((values: BaySource[]) => {
            if (id === generation) approvals = values;
          })
          .catch(() => failed.push("Listing approvals"))
          .then(update),
      );
      search("AudiobookBay", "audiobooks/audiobookbay", (data: Listing[]) => {
        if (id === generation)
          listings = Array.from(
            new Map(data.map((item) => [item.url, item])).values(),
          );
      });
    }
    if (!focused && prefs.books && (mode === "all" || mode === "books"))
      search("Open Library", "books/search", (data: Book[]) => {
        for (const book of data)
          merged.set(book.key, {
            ...book,
            engines: merged.get(book.key)?.engines,
          });
      });
    if ((!focused && prefs.audio || canVox) && (mode === "all" || mode === "audio"))
      search("LibriVox", "audiobooks/public-domain", (data: AudioBook[]) => {
        for (const b of data) {
          const key = "librivox:" + b.id;
          merged.set(key, {
            key,
            title: b.title,
            audio: b,
            author_name: b.authors.map((a) =>
              (a.first_name + " " + a.last_name).trim(),
            ),
            recording:
              [b.language, b.totaltime].filter(Boolean).join(" · ") ||
              "LibriVox",
            engines: merged.get(key)?.engines,
          });
        }
      });
    if (
      !focused &&
      prefs.approved &&
      (mode === "all" || mode === "approved") &&
      queue?.enabled !== false
    )
      search(
        "Approved sources",
        "sources",
        (data: {
          results: { key: string; title: string; engine: string }[];
        }) => {
          for (const item of data.results) {
            const book = merged.get(item.key) ?? {
              key: item.key,
              title: item.title,
              author_name: [],
              recording: item.key.startsWith("librivox:")
                ? "LibriVox"
                : undefined,
            };
            merged.set(item.key, {
              ...book,
              engines: [...new Set([...(book.engines ?? []), item.engine])],
            });
          }
        },
      );
    if (!searches.length) error = "Enable an available provider in Settings.";
    await Promise.all(searches);
    if (id === generation) loading = false;
  }
  function find(title: string, next: string) {
    dialog.close();
    bookQuery = title.replace("’", "'");
    changeMode(
      (focused && ["audio", "books", "approved"].includes(next)) ||
        (next === "audio" && !prefs.audio) ||
        (next === "books" && !prefs.books)
        ? "all"
        : next,
    );
    void searchBooks();
  }
  function pick(p: PickItem): Book {
    return {
      key: "pick:" + p[0],
      title: p[0],
      author_name: [p[1]],
      brief: p[2],
    };
  }
  let ownership = $state<
    Record<
      string,
      {
        state: string;
        count?: number;
        links?: { item_id: string; url: string }[];
      }
    >
  >({});
  const featuredBook = $derived(pick(spotlight));
  const featuredJob = $derived(queue?.requests.find(j => sameBook(j, featuredBook)));
  const featuredMatch = $derived(ownership[featuredBook.key]);
  const featuredUrl = $derived(localEdition(featuredBook)?.url ?? featuredMatch?.links?.[0]?.url);
  const imported = $derived.by(() => {
    const items = new Map<string, Job>();
    for (const job of queue?.requests ?? []) {
      if (job.state === "completed" && job.item_id && !items.has(job.item_id))
        items.set(job.item_id, job);
    }
    const seen=new Set<string>();
    return [...items.values()].filter(j=>{
      if(libraryByKey.has("abs:"+j.item_id)) return false;
      const key=workKey(j.title,j.book_author??"",j.item_id!);
      if(seen.has(key)||editionsByWork.has(key)) return false;
      seen.add(key); return true;
    });
  });
  $effect(() => {
    if (selected === "Home" && queue?.enabled && (canSoul || canBay)) {
      const book = featuredBook;
      untrack(() => void checkOwnership(book));
    }
  });
  async function checkOwnership(book: Book) {
    if (
      ownership[book.key]?.state === "checking" ||
      ownership[book.key]?.state === "found"
    )
      return;
    if (!book.author_name.length) {
      ownership[book.key] = { state: "Author unavailable" };
      return;
    }
    ownership[book.key] = { state: "checking" };
    try {
      const params = new URLSearchParams({
        title: book.title,
        author: book.author_name.join(", "),
      });
      const response = await appFetch("/api/v1/library/matches?" + params, {
        signal: AbortSignal.timeout(20000),
      });
      if (!response.ok) throw new Error("Library check unavailable");
      const matches = await response.json();
      if (!Array.isArray(matches))
        throw new Error("Unexpected library response");
      ownership[book.key] = {
        state: matches.length ? "found" : "No exact match found",
        count: matches.length,
        links: matches,
      };
    } catch {
      ownership[book.key] = { state: "Library check unavailable" };
    }
  }
  let dialog: HTMLDialogElement;
  let summaries = $state<
    Record<string, { text: string | null; error?: string }>
  >({});
  const pending = new Set<string>();
  let hoverTimer: ReturnType<typeof setTimeout>;
  let hovered = $state("");
  async function loadSummary(book: Book) {
    if (
      (summaries[book.key] && !summaries[book.key].error) ||
      pending.has(book.key)
    )
      return;
    const id = book.key.match(/^\/works\/(OL[0-9]+W)$/)?.[1];
    if (!id) {
      summaries[book.key] = {
        text: book.brief ?? book.audio?.description ?? null,
      };
      return;
    }
    pending.add(book.key);
    delete summaries[book.key];
    try {
      const response = await appFetch("/api/v1/books/" + id, {
        signal: AbortSignal.timeout(15000),
      });
      if (!response.ok) throw new Error(await response.text());
      const data = await response.json();
      summaries[book.key] = { text: data.description };
    } catch (e) {
      summaries[book.key] = {
        text: null,
        error: e instanceof Error ? e.message : "Description unavailable",
      };
    } finally {
      pending.delete(book.key);
    }
  }
  function startHover(book: Book, event: PointerEvent) {
    if (event.pointerType !== "mouse") return;
    clearTimeout(hoverTimer);
    hoverTimer = setTimeout(() => {
      hovered = book.key;
      void loadSummary(book);
    }, 600);
  }
  function endHover() {
    clearTimeout(hoverTimer);
    hovered = "";
  }
  type SourceList = {
    enabled: boolean;
    results: {
      engine: string;
      tracks: number;
      bytes: number;
      priority: number;
    }[];
  };
  let sources = $state<SourceList>();
  function size(bytes: number) {
    return bytes < 1024
      ? bytes + " B"
      : bytes < 1048576
        ? (bytes / 1024).toFixed(1) + " KiB"
        : (bytes / 1048576).toFixed(1) + " MiB";
  }
  // The page takes its colour from the cover, as a film's does from its picture.
  let bookColour = $state.raw<Colour>(plain);
  $effect(() => {
    const src = preview && bookCover(preview);
    bookColour = plain;
    if (!src) return;
    let current = true;
    const img = new Image();
    img.onload = () => {
      if (!current) return;
      try {
        const c = document.createElement("canvas"); c.width = 32; c.height = 48;
        const x = c.getContext("2d");
        x?.drawImage(img, 0, 0, 32, 48);
        if (x) bookColour = colourOf(x.getImageData(0, 0, 32, 48).data);
      } catch {/* A cover that can't be read keeps the plain colour. */}
    };
    img.src = src;
    return () => {current = false};
  });
  // The other pages borrow the same colours, from whichever cover they show.
  const moods = $state<Record<string, Colour>>({});
  function mood(src?: string) {
    const c = (src && moods[src]) || {l: .76, s: .15, h: 42};
    if (src && typeof Image !== "undefined" && !asked.has(src)) {
      asked.add(src);
      const img = new Image();
      img.onload = () => {
        try {
          const c = document.createElement("canvas"); c.width = 32; c.height = 48;
          const x = c.getContext("2d");
          x?.drawImage(img, 0, 0, 32, 48);
          if (x) moods[src] = colourOf(x.getImageData(0, 0, 32, 48).data);
        } catch {/* The house colour stays. */}
      };
      img.src = src;
    }
    return `--l:${c.l};--s:${c.s};--hue:${c.h}`;
  }
  const asked = new Set<string>();
  const shelfArt = $derived([...library.map(i => bookCover(libraryBook(i))), ...selections.map(p => p[5])].filter((x): x is string => !!x));
  const featured = new Known(() => !cinema && selected === "Home" ? {title: spotlight[0], author: spotlight[1]} : undefined);
  const known = new Known(() => preview ? {title: preview.title, author: preview.author_name[0] ?? "", work: preview.key,
    readers: preview.ratings_average && preview.ratings_count ? {value: Math.round(preview.ratings_average * 10) / 10, count: preview.ratings_count} : null} : undefined);
  function bookClosed() {
    if (bookOnTop) window.history.back();
    // Keep the page while it folds away.
    setTimeout(() => {if (!dialog.open) preview = null;}, 240);
  }
  function openPreview(book: Book) {
    sources = undefined;
    const item = localEdition(book);
    if (!item && !book.key.startsWith("abs:")) void loadEditions(book);
    if (!item && !simple && !book.brief && queue?.enabled)
      void api("sources?key=" + encodeURIComponent(book.key))
        .then((data) => {
          if (preview?.key === book.key) sources = data;
        })
        .catch(() => {});
    endHover();
    notice = "";
    preview = book;
    if (!dialog.open) {
      dialog.showModal();
      // The phone's Back button closes the book rather than leaving the page behind it.
      window.history.pushState({...window.history.state,book:true},"");
      bookOnTop=true;
    }
    dialog.scrollTop = 0;
    void loadSummary(book);
    if (!item && !book.key.startsWith("abs:")) void checkOwnership(book);
  }

  type Integration = { name: string; setting: string; configured: boolean };
  type Provider = { name: string; discovery: boolean; acquisition: boolean };
  let integrations = $state<Integration[]>([]);
  let providers = $state<Provider[]>([]);
  let settingsError = $state("");
  let libraryStatus = $state("");
  let libraryTesting = $state(false);
  async function checkLibrary() {
    libraryTesting = true;
    libraryStatus = "";
    try {
      const response = await appFetch("/api/v1/library/status", {
        signal: AbortSignal.timeout(8000),
      });
      if (!response.ok) throw new Error("Library check unavailable");
      const result = await response.json();
      libraryStatus = result.authenticated
        ? result.message +
          " · " +
          result.library_count +
          " accessible libraries"
        : result.message;
    } catch (e) {
      libraryStatus = e instanceof Error ? e.message : "Library check failed";
    } finally {
      libraryTesting = false;
    }
  }
  let testResults = $state<Record<string, string>>({});
  let testing = $state<Record<string, boolean>>({});
  const testable = [
    "REQUEST_ABS_URL",
    "REQUEST_QBIT_URL",
    "REQUEST_OLLAMA_URL",
    "REQUEST_OMDB_API_KEY",
    "REQUEST_OIDC_ISSUER",
  ];
  async function testConnection(setting: string) {
    testing[setting] = true;
    try {
      const response = await appFetch(
        "/api/v1/integrations/" + setting + "/test",
        { method: "POST", signal: AbortSignal.timeout(15000) },
      );
      if (!response.ok)
        throw new Error("Test unavailable or invalid configuration");
      const result = await response.json();
      testResults[setting] = result.message;
    } catch (e) {
      testResults[setting] =
        e instanceof Error ? e.message : "Connection failed";
    } finally {
      testing[setting] = false;
    }
  }
  let engines = $state<
    { name: string; configured: boolean; reachable: boolean; message: string }[]
  >([]);
  let enginesError = $state("");
  let checkingEngines = $state(false);
  const soulStatus = $derived(engines.find(e=>e.name==="slskd"));
  const soulMessage = $derived(checkingEngines ? "Checking connection…" : enginesError || soulStatus?.message || "Status unavailable");
  async function loadEngines() {
    if(checkingEngines) return;
    checkingEngines=true;
    try {
      const r = await appFetch("/api/v1/engines", {
        signal: AbortSignal.timeout(8000),
      });
      if (!r.ok) throw new Error("Engine check failed");
      engines = await r.json();
      enginesError = "";
    } catch {
      enginesError = "Engine check unavailable";
    } finally {
      checkingEngines=false;
    }
  }
  let settingsLoading = $state(false);
  async function loadSettings() {
    settingsLoading = true;
    settingsError = "";
    try {
      const responses = await Promise.all(
        ["/api/v1/integrations", "/api/v1/providers"].map((url) =>
          appFetch(url, { signal: AbortSignal.timeout(5000) }),
        ),
      );
      if (responses.some((r) => !r.ok))
        throw new Error("Unable to load integrations");
      [integrations, providers] = await Promise.all(
        responses.map((r) => r.json()),
      );
    } catch (e) {
      settingsError =
        e instanceof Error ? e.message : "Unable to load integrations";
    } finally {
      settingsLoading = false;
    }
  }
</script>

<svelte:head><title>Request · {cinema&&heading?heading:selected}</title></svelte:head>
<svelte:window
  onkeydown={(e) => {
    if(cinema)return;
    if (e.key === "Escape") suggesting = false;
    if (
      e.key === "/" &&
      !dialog.open &&
      !(document.activeElement instanceof HTMLInputElement)
    ) {
      e.preventDefault();
      field.focus();
    }
  }}
/>
{#if cinema}
  <Cinema bind:heading start={startTab} searching={startSearch} {openBook} books={library} {picks} {modern} {leave} {streaming} {movieRequests} {showRequests} {couch} {returning} problem={queue?.problem||""}/>
{/if}
{#if !cinema}
  <div class="fn roombar"><TopBar current={selected === "Downloads" ? "Downloads" : "Audiobooks"} go={visit} search={()=>visit("Home",true)} leave={turnTo}/></div>
{/if}
<header style:display={cinema || selected === "Downloads" ? "none" : undefined}>
  <nav aria-label="Main">
    {#each nav as [name, Icon]}<button
        aria-current={selected === name || (["Browse","Home"].includes(selected) && name==="For you") ? "page" : undefined}
        onclick={() => turnTo(name)}
      >
        <Icon size={18} />{name}{#if name === "Downloads" && active}<b>
            {active}
          </b>{/if}
      </button>{/each}
  </nav>
  <form
    class="lookup"
    onfocusout={(e) => {
      if (!e.currentTarget.contains(e.relatedTarget as Node | null))
        suggesting = false;
    }}
    onsubmit={(e) => {
      e.preventDefault();
      void searchBooks();
    }}
  >
    <button type="button" class="open-search" aria-label="Browse books" onclick={()=>{navigate("Browse");field.focus();}}><Search size={18}/></button><input
      bind:this={field}
      required
      minlength="2"
      maxlength="120"
      bind:value={bookQuery}
      oninput={() => (suggesting = true)}
      placeholder="Search books" title="Search by title or author"
      aria-label="Search catalog"
    /><button aria-label="Search"><ArrowRight size={18} /></button>
    {#if suggesting && suggestions.length}
      <div class="suggestions">
        {#each suggestions as title}<button
            type="button"
            onclick={() => find(title, mode)}
          >
            <Search size={14} />{title}
          </button>{/each}
      </div>{/if}
  </form>
  <button class="settings-button" aria-label="Audiobook settings" title="Audiobook settings"
    aria-current={selected === "Settings" ? "page" : undefined}
    onclick={() => turnTo("Settings")}><SlidersHorizontal size={20}/></button>
</header>
{#snippet loadingStatus(label:string)}
  <div class="waiting" role="status"><RefreshCw size={18}/>{label}</div>
{/snippet}
{#snippet warning()}
  {#if queue?.problem}<div role="status" class="warning">
      <AlertCircle size={19} /><span>Downloads are off. {queue.problem}. Everything else still works.</span>
    </div>{/if}
  {#if queueError}<div role="alert" class="warning">
      <AlertCircle size={19} /><span>
        {queueError}
        {activityReady
          ? "Showing last known activity."
          : queue?.enabled
            ? "Showing the last queue snapshot."
            : ""}
      </span><button disabled={refreshing} onclick={refresh}>Retry</button>
    </div>{/if}
{/snippet}
{#snippet jacket(title: string, src?: string, eager = false)}
  <span class="binding" aria-hidden="true">
    <span>{title}</span>
    {#if src}{#key src}<img
          {src}
          alt=""
          referrerpolicy="no-referrer"
          loading={eager ? "eager" : "lazy"}
          onerror={(e) => { missingCovers[src]=true; e.currentTarget.setAttribute("hidden",""); }}
        />{/key}{/if}
  </span>
{/snippet}
{#snippet jobJacket(job: Job)}
  {@const src = jobCover(job)}
  <span class="job-jacket" aria-hidden="true">
    {#if src}
      {#key src}
        <img {src} alt="" loading="lazy" referrerpolicy="no-referrer"
          onerror={() => { missingCovers[src] = true; }} />
      {/key}
    {:else}
      <Headphones size={22} />
      <span>{friendlyTitle(job.title)}</span>
    {/if}
  </span>
{/snippet}
{#snippet lot(rows: Entry[])}
  <div class="jobs">
    {#each rows as entry (entry.key)}
      {#if entry.job}{@render bookJob(entry.job)}{:else if entry.group}
        <details><summary>{entry.title?.title} · {entry.group.length} items</summary>
          {#each entry.group as part (part.key)}<Reel title={part} {reels}/>{/each}
        </details>
      {:else if entry.title}<Reel title={entry.title} {reels}/>{/if}
    {/each}
  </div>
{/snippet}
{#snippet readyWall(rows: Entry[])}
  <ul class="readywall">
    {#each rows as {key, job, title, group} (key)}
      {@const src = job ? jobCover(job) : title?.poster}
      {@const name = job ? friendlyTitle(job.title) : title?.title ?? ""}
      {@const to = job ? (job.item_id ? "/api/v1/activity/" + job.job_id + "/open" : "") : title?.link}
      <li>
        {#if group}<SeriesCard rows={group} {reels}/>{:else}
        <svelte:element this={to ? "a" : "span"} class="poster" href={to || undefined} target={to ? "_blank" : undefined} rel={to ? "noreferrer" : undefined}
          aria-label={to ? (job ? "Listen to " : "Watch ") + name : undefined}>
          {#if job}{@render jobJacket(job)}{:else}<b class="plain" aria-hidden="true">{name}</b>{#if src}<img {src} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={e => e.currentTarget.setAttribute("hidden", "")}/>{/if}{/if}
          {#if to}<i aria-hidden="true">{job ? "Listen" : "Watch"} ↗</i>{/if}
          {#if title?.quality === "2160p"}<em>4K</em>{/if}
        </svelte:element>
        {#if title?.tmdb}<a class="name" href={titleAddress(title.kind, title.tmdb, title.title, title.season)}>{name}</a>{:else}<strong>{name}</strong>{/if}
        <small>{job ? job.book_author || "Audiobook" : title?.season != null ? "Season " + title.season + (title.episode ? " · Episode " + title.episode : "") : title?.year}</small>
        {#if job}<button aria-expanded={managing === job.job_id} aria-label={"Manage " + name} onclick={() => { managing = managing === job.job_id ? -1 : job.job_id; expandedJobs[job.job_id] = true; }}>Manage</button>
        {:else if title?.home}<button aria-pressed={!!title.kept} aria-label={(title.kept ? "Let go of " : "Keep ") + name} disabled={!!reels.busy} onclick={() => reels.hold(title)}><Pin size={14} fill={title.kept ? "currentColor" : "none"} />{reels.busy === title.key ? "Working…" : title.kept ? "Kept" : "Keep"}</button>{/if}
        {/if}
      </li>
    {/each}
  </ul>
{/snippet}
{#snippet bookJob(job: Job)}
        <article class="job">
          <div class="thumb">{@render jobJacket(job)}</div>
          <div class="info">
            <div class="line">
              <div>
                <strong>
                  {friendlyTitle(job.title)}
                </strong>
                {#if job.book_author}<small>{job.book_author}</small>{/if}
                {#if job.fallback_from}<small>The previous download stopped. Request tried another recording.</small>{/if}
                {#if expandedJobs[job.job_id]}<small>
                    {(
                      {
                        librivox: "LibriVox",
                        slskd: "Soulseek",
                        audiobookbay: "AudiobookBay",
                        openlibrary: "Open Library",
                        audible: "Audible",
                        google: "Google Books",
                        hardcover: "Hardcover",
                      } as Record<string, string>
                    )[job.provider] || job.provider} · Attempt
                    {job.attempt + 1} · {new Date(
                      job.updated_at * 1000,
                    ).toLocaleString()}
                  </small>{/if}
              </div>
              <b
                class:failed={job.state === "failed"}
                class:done={job.state === "completed"}
              >
                {phase(job)}
              </b>
            </div>
            {#if expandedJobs[job.job_id]}{#if job.listing}<a
                  href={job.listing}
                  target="_blank"
                  rel="noreferrer"
                >
                  AudiobookBay listing ↗
                </a>{/if}

              {#if job.source === "Audiobookshelf"}<small>
                  Already in Audiobookshelf · No transfer needed
                </small>
              {:else if job.source}<small>
                  Source · {job.source}
                </small>{/if}{/if}
            {#if job.state==="transferring"}
              <div class="transfer-progress">
                {#if job.bytes_total && job.bytes_total>0 && job.bytes_done!=null}
                  <progress aria-label="Transferred bytes" max={job.bytes_total} value={job.bytes_done}></progress>
                {:else if !job.paused && job.client_state!=="stopped"}
                  <progress aria-label="Waiting for download details"></progress>
                {/if}
                <small>{transferSummary(job)}</small>
              </div>
            {:else if ["queued","searching","verifying","importing"].includes(job.state) && !job.command}
              <div class="transfer-progress">
                <progress aria-label={phase(job)}></progress>
                <small>{job.state==="verifying"?"Checking file integrity and audio playback.":job.state==="importing"?"Waiting for Audiobookshelf to index the book.":job.state==="queued"?"Waiting for the download client.":"Looking for a recording."}</small>
              </div>
            {/if}
            {#if job.error}<small role="status">{explain(job)}</small>{/if}
            {#if job.item_id}<a class="primary"
                href={"/api/v1/activity/" + job.job_id + "/open"}
                target="_blank"
                rel="noreferrer"
              >
                Listen in Audiobookshelf ↗
              </a>{/if}
            {#if soulEnabled && prefs.soul && job.provider==="audiobookbay" && !job.command && !previousAttempts.has(job.job_id) && ["failed","transferring","cancelled"].includes(job.state)}
              <button class="soft" disabled={busy} onclick={()=>trySoul(job.title,job.book_author,job)}>Search Soulseek</button>
            {/if}
            {#if job.command}
              <small role="status">Updating download…</small>
            {:else if ["requested","awaiting_selection"].includes(job.state)}
              <button class="primary" onclick={()=>searchAgain(job)}>Find a recording</button>
            {:else if job.state==="failed" && !previousAttempts.has(job.job_id)}
              <button class="primary" onclick={()=>searchAgain(job)}>Find another recording</button>
            {:else if job.paused && job.managed && job.state==="transferring" && ours(job)}
              <button class="primary" disabled={busy} onclick={()=>mutate("queue/jobs/"+job.job_id+"/resume")}>Resume</button>
            {/if}
            <details class="manage" open={expandedJobs[job.job_id] ?? false}
              ontoggle={event=>expandedJobs[job.job_id]=event.currentTarget.open}>
              <summary>Manage download</summary>
            <div class="actions">
              {#if job.state==="completed" && job.item_id}
                <button disabled={syncing || checkingJob!=null} onclick={()=>verifyImport(job)}>
                  {checkingJob===job.job_id ? "Checking library…" : "Verify in Audiobookshelf"}
                </button>
                <button disabled={busy} onclick={()=>downloadAgain(job)}>Download again</button>
              {/if}
              <button
                aria-expanded={!!history[job.job_id]}
                onclick={() => showHistory(job.job_id)}
              >
                Timeline
              </button>
              {#if terminal.includes(job.state) && !job.command}<button disabled={busy} onclick={()=>dismissHistory([job])}>Remove from history</button>{/if}
              {#if job.command}<small>
                  {job.command === "pause"
                    ? "Pausing…"
                    : job.command === "resume"
                      ? "Resuming…"
                      : job.command === "remove"
                        ? "Removing…"
                        : "Restarting…"}
                </small>
              {:else}
                {#if !job.paused && job.managed && job.state === "transferring" && ours(job)}
                  <button
                    disabled={busy}
                    onclick={() =>
                      mutate(
                        "queue/jobs/" +
                          job.job_id +
                          (job.paused ? "/resume" : "/pause"),
                      )}
                  >
                    {job.paused ? "Resume" : "Pause"}
                  </button>
                {/if}
                {#if !["failed","requested","awaiting_selection"].includes(job.state)}
                  <button onclick={() => searchAgain(job)}>Search again</button>
                {/if}
                {#if ["queued", "transferring"].includes(job.state) && ours(job)}
                  <button
                    disabled={busy}
                    onclick={() => manage(job, "restart")}
                  >
                    Restart
                  </button>
                {/if}
                {#if (job.state==="failed" && job.managed && !previousAttempts.has(job.job_id) && !job.error?.startsWith("Could not remove.")) || job.state === "requested" || (["queued", "transferring"].includes(job.state) && ours(job))}
                  <button disabled={busy} onclick={() => manage(job, "remove")}>
                    {job.state==="failed" ? "Clean up unfinished files" : "Remove"}
                  </button>
                {/if}
                {#if job.state === "requested"}<button
                    disabled={busy}
                    onclick={() => mutate("activity/" + job.job_id + "/cancel")}
                  >
                    Cancel
                  </button>
                {:else if ["cancelled", "failed"].includes(job.state) && !activity.some((other) => other.provider === job.provider && other.external_id === job.external_id && other.job_id > job.job_id)}
                  <button
                    disabled={busy}
                    onclick={() =>
                      job.state === "failed" &&
                      job.managed &&
                      ours(job) &&
                      !job.error?.startsWith("Could not remove.")
                        ? manage(job, "restart")
                        : mutate("activity/" + job.job_id + "/retry")}
                  >
                    Restart
                  </button>{/if}{/if}
            </div>
            {#if libraryChecks[job.job_id] && checkingJob!==job.job_id}
              <p role="status">{libraryChecks[job.job_id]}</p>
            {/if}
            {#if history[job.job_id]}<ol class="timeline">
                {#each [...history[job.job_id]].reverse() as event}<li>
                    {event.state.replaceAll("_", " ")} · {new Date(
                      event.created_at * 1000,
                    ).toLocaleString()}
                  </li>{/each}
              </ol>{/if}
            </details>
          </div>
        </article>
{/snippet}
{#snippet collectionShelf(items: LibraryItem[], grid = false)}
  <div class={grid ? "library-grid" : "shelf"}>
    {#each items as item (item.id)}
      {@const book = libraryBook(item)}
      <div class="collection-item">
        <button class="card" onclick={() => openPreview(book)}>
          <div class="album">{@render jacket(item.title,bookCover(book))}</div>
          <strong>{item.title}</strong><small>{item.author}{versions(item).length>1?" · "+versions(item).length+" recordings":""}</small>
        </button>
        {#if item.progress && !item.finished}
          <progress value={item.progress} max="1" aria-label={"Listening progress for " + item.title}></progress>
        {/if}
        <a class="listen" href={item.url} target="_blank" rel="noreferrer">
          {item.finished ? "Listen again" : item.progress ? "Resume · " + Math.round(item.progress*100) + "%" : "Listen"} ↗
        </a>
      </div>
    {/each}
  </div>
{/snippet}
{#if soulTarget}
  <SoulSearch title={soulTarget.title} author={soulTarget.author} direct={directSoul}
    torrent={!!soulTarget.job && !terminal.includes(soulTarget.job.state)}
    search={searchSoul} select={chooseSoul} close={()=>soulTarget=undefined} {size}/>
{/if}
  {#if resolving}
    <aside class="transfer-note" role="status">
      <div><strong>{resolving}</strong><small>Looking for a complete recording · {elapsed}s</small></div>
      <progress aria-label="Finding a recording"></progress>
    </aside>
  {:else if tracked && (cinema || selected!=="Downloads")}
    <aside class="transfer-note">
      <div role="status"><strong>{tracked.title}</strong>
        <small>{phase(tracked)}{tracked.state==="transferring"?" · "+transferSummary(tracked):""}</small>
        {#if tracked.provider==="librivox" && tracked.one_click}<small>Only LibriVox had this one: a free reading by volunteers.</small>{/if}
      </div>
      <button onclick={()=>navigate("Downloads")}>View downloads</button>
      <button aria-label="Dismiss download update" onclick={()=>recent=undefined}><X size={18}/></button>
    </aside>
  {/if}
  {#if downloadError}<div class="transfer-note" role="alert"><span>{downloadError}</span>
    {#if failedBook && prefs.soul && soulEnabled}<button onclick={()=>failedBook && trySoul(failedBook.title,failedBook.author_name[0])}>Search Soulseek</button>{/if}
    {#if failedBook}<button disabled={busy} onclick={()=>failedBook && downloadBook(failedBook)}>Try again</button>{/if}
    <button onclick={()=>{downloadError="";failedBook=undefined;}}>Dismiss</button>
  </div>{/if}
<main style:display={cinema?"none":undefined}>
  {#if selected !== "Downloads"}{@render warning()}{/if}
  {#if selected==="Settings"}
    <div class="fn lit desktop" style={mood()}>
      <Banner name="Settings" art={shelfArt} facts={["Search", "This device", "Backups", "Sources"]}>
        <p class="fnline">The audiobook side.</p>
        <p>{#if focused}Search preferences apply to this browser.{:else}Search preferences apply to this browser. Server credentials stay in your stack.{/if}</p>
        <div class="fnactions">
          <button class="fnaction" onclick={loadSettings} disabled={settingsLoading}><RefreshCw size={16}/>Refresh status</button>
          <button class="fnoutline" onclick={() => visit("Settings")}>Movie and TV settings</button>
        </div>
      </Banner>
    </div>
  {/if}
  <Device shown={selected==="Settings"} />
  {#if selected === "Home"}
    {#if shelfName!=="author"}
    <section class="hero" aria-label="Featured classics">
      <div class="fn lit desktop" style={mood(spotlight[5])}>
      <Banner name={spotlight[0]} cover={spotlight[5]} facts={featured.facts(spotlight[1], Number(spotlight[3]) || undefined).concat(featured.sound ? [] : [spotlight[4]])}>
        {#snippet side()}<BookSide known={featured} open={(film) => location.assign(titleAddress(film.kind, film.tmdb ?? "", film.title))}/>{/snippet}
        <p class="fnline">“{excerpts[spotlight[0]]}”</p>
        <p>{spotlight[2]}</p>
        <div class="fnactions">
          {#if featuredUrl}
            <a class="fnaction" href={featuredUrl} target="_blank" rel="noreferrer">Listen in Audiobookshelf ↗</a>
          {:else if featuredJob}
            <button class="fnaction" onclick={() => navigate("Downloads")}>
              {featuredJob.state === "completed" ? "View download" : "View progress"}
            </button>
          {:else if queue?.enabled && canGet}
            <button class="fnaction" disabled={busy || !featuredMatch || featuredMatch.state === "checking"}
              onclick={() => downloadBook(featuredBook)}>
              <Download size={18} />{resolving===featuredBook.title ? "Finding recording…" : !featuredMatch || featuredMatch.state === "checking" ? "Checking library…" : "Download"}
            </button>
          {:else}
            <button class="fnaction" onclick={() => find(spotlight[0], "audio")}>
              <Headphones size={18} />Find recordings
            </button>
          {/if}
          <button class="fnoutline" onclick={() => openPreview(featuredBook)}>Book details</button>
          <button class="fnoutline bookmark" aria-pressed={isSaved(featuredBook)}
            aria-label="Save for later" title="Save for later" disabled={saving || !queue} onclick={() => toggleBookmark(featuredBook)}>
            <Bookmark size={18}/>
          </button>
          <div class="slider">
            <button aria-label="Previous spotlight" onclick={() => slide(-1)}><ChevronLeft size={18} /></button>
            <span>{feature + 1} / {picks.length}</span>
            <button aria-label="Next spotlight" onclick={() => slide(1)}><ChevronRight size={18} /></button>
          </div>
        </div>
        {#if canBay && queue?.enabled && !featuredJob && !featuredUrl}
          <p class="fine">Only download authorized recordings. Torrents can also share files.</p>
        {/if}
        {#if saveError}<p class="fine" role="alert">{saveError}</p>{/if}
        {#if featuredMatch?.state === "Library check unavailable"}<p class="fine">Library check unavailable</p>{/if}
      </Banner>
      </div>
    </section>
    {#if listening.length}
      <div class="line"><h2>Continue listening</h2><small>Audiobookshelf account</small></div>
      {@render collectionShelf(listening.slice(0,6))}
    {/if}
    {#if recommendations.length && inspiration}
      <h2>Because you listened to {inspiration.title}</h2>
      {@render collectionShelf(recommendations.slice(0,6))}
    {/if}
    {#if library.length}
      <div class="line">
        <h2>Recently added</h2>
        <button onclick={() => turnTo("Library")}>Library <ChevronRight size={17}/></button>
      </div>
      {@render collectionShelf(library.slice(0,6))}
      {#if syncIssue}<small>{syncIssue}</small>{/if}
    {/if}
    <h2>Modern favourites</h2>
    <div class="shelf" data-modern>
      {#each modern as p}
        <button class="card" onclick={()=>openPreview(pick(p))}>
          <div class="jacket">{@render jacket(p[0],p[5])}</div>
          <strong>{p[0]}</strong><small>{p[1]}</small>
        </button>
      {/each}
    </div>
    <div class="line">
      <h2>Classics to explore</h2>
      <button onclick={() => {
        bookQuery = "";
        advanced = false;
        changeMode("all");
        navigate("Browse");
      }}>
        View all <ChevronRight size={17} />
      </button>
    </div>
    <div class="shelf" data-classics>
      {#each picks.filter(p => p !== spotlight) as p}
        <button
          class="card"
          onclick={() => openPreview(pick(p))}
          onpointerenter={(e) => startHover(pick(p), e)}
          onpointerleave={endHover}
        >
          <div class="jacket">
            {@render jacket(p[0], p[5])}
          </div>
          <strong>{p[0]}</strong><small>{p[1]}</small>
          {#if hovered === "pick:" + p[0]}<span class="brief">{p[2]}</span>{/if}
        </button>{/each}
    </div>
    {:else}
      <button class="soft" onclick={()=>navigate("Home")}>← Back to Home</button>
    {/if}
    <section id="browse">
        <div class="tabs">
          <button
            aria-pressed={shelfName === "trending"}
            onclick={() => browse("trending")}
          >
            Trending
          </button>
          <button
            aria-pressed={shelfName === "new"}
            onclick={() => browse("new")}
          >
            New releases
          </button>
          {#if suggestedAuthor}<button
              aria-pressed={shelfName === "suggested"}
              onclick={() => browse("suggested", suggestedAuthor)}
            >
              For you
            </button>{/if}
        </div>
        {#if shelfName!=="author"}
          <div class="choices" aria-label="Genres">
            {#each genres as g}<button class="soft" aria-pressed={shelfName===g} onclick={()=>browse(g)}>{g}</button>{/each}
          </div>
          {#if library.length}
            <details class="shelf-tools">
            <summary>Browse by length, series or narrator</summary>
            <div class="choices">
              {#each collections as c}<button class="soft" aria-pressed={shelfName===c} onclick={()=>browse(c)}>{c}</button>{/each}
            </div>
            {#if narrators.length}<h3>Popular narrators in your library</h3>
              <div class="choices">
                {#each narrators as [reader,count]}<button class="soft" aria-pressed={shelfName==="narrator" && shelfAuthor===reader} onclick={()=>browse("narrator",reader)}>{reader} · {count}</button>{/each}
              </div>
            {/if}
            </details>
          {/if}
        {/if}
        <h2>
          {shelfName==="narrator" ? "Read by "+shelfAuthor : genres.includes(shelfName)||collections.includes(shelfName) ? shelfName :
          shelfName === "author"
            ? shelfAuthor
            : shelfName === "suggested"
              ? "More by " + shelfAuthor
              : shelfName === "new"
                ? "First published this year"
                : "Trending on Open Library"}
        </h2>
        {#if shelfName==="author"}
          {#if bio}<p class="bio">{bio}</p><a href={attribution} target="_blank" rel="noreferrer">Open Library ↗</a>{/if}
          {#each seriesGroups as group}
            <h3>{group.name}</h3>
            <div class="choices">
              {#each group.items as i}<button class="soft" onclick={()=>openPreview(libraryBook(i))}>{seriesInfo(i.series).position??"•"} · {i.title}</button>{/each}
              {#each group.gaps as gap}<button class="soft" onclick={()=>find(group.name+" book "+gap,"all")}>Find possible gap · Book {gap}</button>{/each}
            </div>
          {/each}
          <h3>Works on Open Library</h3>
          {#if collection && !collection.stale && !syncIssue}<label><input type="checkbox" bind:checked={missing}/> Missing from library</label>{/if}
        {/if}
        {#if collections.includes(shelfName)||shelfName==="narrator"}
          {#if localShelf.length}{@render collectionShelf(localShelf,true)}{:else}<p>No matching recordings in your library yet.</p>{/if}
        {:else if shelfBusy && !shelfBooks.length}{@render loadingStatus("Loading books…")}
        {:else if shelfError && !moreWorks}<p role="status">{shelfError}</p>
          <button class="soft" onclick={() => browse(shelfName, shelfAuthor)}>
            Retry shelf
          </button>
        {:else if !visibleWorks.length}<p>No matching titles here yet.</p>
        {:else}
          <div class="shelf">
            {#each visibleWorks.slice(0, shelfName === "author" ? visibleWorks.length : 6) as book (book.key)}
              <button class="card" onclick={() => openPreview(book)}>
                <div class="jacket">
                  {@render jacket(book.title, bookCover(book))}
                </div>
                <strong>{book.title}</strong><small>
                  {book.author_name.join(", ")}{localEdition(book)?" · In library":""}
                </small>
              </button>
            {/each}
          </div>
        {/if}
        {#if moreWorks}
          <button class="soft" disabled={shelfBusy} onclick={()=>browse("author",shelfAuthor,page+1)}>{shelfBusy?"Loading…":shelfError?"Retry next page":"More works"}</button>
        {/if}
      </section>
    {#if trending.length && shelfName!=="author"}
      <h2>Trending in your household</h2>
      <p>
        Matching titles in the latest 100 requests updated in the past 30 days.
      </p>
      <div class="actions">
        {#each trending as item}<button onclick={() => find(item.title, "all")}>
            {item.title}<b>{item.count}</b>
          </button>{/each}
      </div>
    {/if}
    {#if !focused && queue?.enabled}<Discovery
        find={(q) => find(q, "all")}
        {refresh}
      />{/if}
  {:else if selected === "Library"}
    {@const now = listening[0] ?? library.find(i => !i.finished) ?? library[0]}
    {@const hours = Math.round(library.reduce((n, i) => n + i.seconds, 0) / 3600)}
    <div class="fn lit desktop" style={mood(now && bookCover(libraryBook(now)))}>
      <Banner name="Library" cover={now && bookCover(libraryBook(now))} art={shelfArt} busy={syncing}
        facts={[library.length + (library.length === 1 ? " audiobook" : " audiobooks"), new Set(library.map(i => i.author)).size + (new Set(library.map(i => i.author)).size === 1 ? " author" : " authors"),
          library.filter(i => i.finished).length + " finished", collection ? "Synced " + new Date(collection.synced * 1000).toLocaleTimeString([], {hour: "numeric", minute: "2-digit"}) : ""]}
        marks={library.length ? [{value: String(library.length), name: library.length === 1 ? "Audiobook" : "Audiobooks"}, ...(hours ? [{value: String(hours), name: hours === 1 ? "Hour" : "Hours"}] : [])] : []}>
        {#snippet stamp()}{#if now}
          <Stamp name="Up next" label={now.title} word={now.progress && !now.finished ? Math.round(now.progress * 100) + "% in" : now.finished ? "Finished" : "Up next"} mood="open"/>
        {/if}{/snippet}
        {#if now}
          <p class="fnline">{now.progress && !now.finished ? "Pick up where you left off." : now.finished ? "Hear it again." : "Ready when you are."}</p>
          <p><strong>{now.title}</strong> by {now.author}{now.reader ? ", read by " + now.reader : ""}.</p>
        {:else}<p class="fnline">{syncing ? "Opening your library…" : "Your library is ready for its first audiobook."}</p>{/if}
        {#if collection && !collection.progress_available}<p>Listening progress unavailable.</p>{/if}
        {#if syncIssue}<p role="status">{syncIssue}</p>{/if}
        <div class="fnactions">
          {#if now}<a class="fnaction" href={now.url} target="_blank" rel="noreferrer">{now.finished ? "Listen again" : now.progress ? "Keep listening" : "Start listening"} ↗</a>
          {:else}<button class="fnaction" onclick={()=>navigate("Browse")}>Find a book</button>{/if}
          {#if queue?.enabled}<button class="fnoutline" disabled={syncing} onclick={() => refreshCollection(true)}>
            <RefreshCw size={16}/>{syncing ? "Syncing…" : "Refresh"}
          </button>{/if}
        </div>
      </Banner>
    </div>
    {#if collection && library.length}
      <div class="line"><h2>On your shelves</h2>
      <input type="search" class="library-filter" aria-label="Filter library" placeholder="Filter by book, series, author or narrator"
        bind:value={libraryQuery} oninput={() => displayLimit = 48}/></div>
      {#if matching.length}
        {@render collectionShelf(matching.slice(0,displayLimit),true)}
        {#if matching.length > displayLimit}
          <button class="soft" onclick={() => displayLimit += 48}>Show more books</button>
        {/if}
      {:else}
        <p>No books match “{libraryQuery}”.</p>
        <button class="soft" onclick={()=>libraryQuery=""}>Clear filter</button>
      {/if}
    {/if}
    {#if imported.length}
      <div class="line">
        <h2>Added to Audiobookshelf</h2>
        <small>Recent imports · {imported.length}</small>
      </div>
      <div class="library-grid">
        {#each imported as job (job.item_id)}
          <a class="library-book" href={"/api/v1/activity/" + job.job_id + "/open"}
            target="_blank" rel="noreferrer">
            {@render jobJacket(job)}
            <strong>{friendlyTitle(job.title)}</strong>
            {#if job.book_author}<small>{job.book_author}</small>{/if}
            <span class="listen">Listen in Audiobookshelf ↗</span>
          </a>
        {/each}
      </div>

    {/if}
    <h2>Saved for later</h2>
    <p>{queue?.enabled ? "Shared household bookmarks" : "Saved in this browser"}</p>
    {#if saveError}<p role="alert">{saveError}</p>{/if}
    <div class="library-grid">
      {#each bookmarks as entry (entry.key)}
        {@const book = savedBook(entry)}
        <div class="collection-item">
          <button class="card" onclick={() => openPreview(book)}>
            <div class="jacket">{@render jacket(book.title, bookCover(book))}</div>
            <strong>{book.title}</strong><small>{book.author_name.join(", ")}</small>
          </button>
          <button disabled={saving} onclick={() => toggleBookmark(book)}>Remove bookmark</button>
        </div>
      {:else}
        <div><p>Tap Save for later on a book to keep it here.</p><button class="soft" onclick={() => navigate("Home")}>Explore books</button></div>
      {/each}
    </div>
  {:else if selected === "Browse"}
    <div class="line">
      <h1>{submitted ? "Search results" : "Browse books"}</h1>
      {#if focused}<button
          class="soft"
          aria-pressed={advanced}
          onclick={toggleOptions}
        >
          {advanced ? "Simple view" : "More options"}
        </button>
      {:else if submitted}<small>Results for “{submitted}”</small>{/if}
    </div>
    {#if simple || smart}
      {#if smart}<p>{smart}</p>
        {#if !loading && books.some(b=>matchedEditions[b.key])}<small>Recording length and narrator can vary by edition. Check Book details before downloading.</small>{/if}
      {/if}
      {#if !submitted}
        <p>Try a title, an author, or “scary books under 10 hours”.</p>
        <div class="shelf">
          {#each picks as p}<button
              class="card"
              onclick={() => find(p[0], "all")}
            >
              <div class="jacket">{@render jacket(p[0], p[5])}</div>
              <strong>{p[0]}</strong><small>{p[1]}</small>
            </button>{/each}
        </div>
      {:else}
        {#if loading}{@render loadingStatus("Finding audiobooks for “"+submitted+"”…")}
        {:else if !books.length}
          <p role="status">
            {smart ? "No verified match. Try removing a filter or searching by title." : error ||
              "No books found. Try a shorter title or check the author’s spelling."}
          </p>
          {#if soulEnabled && prefs.soul}
            <button class="soft" onclick={()=>trySoul(parseBook(submitted).title,parseBook(submitted).author)}>Search Soulseek</button>
          {/if}
          {#if error}<button class="soft" onclick={searchBooks}>
              Try again
            </button>{/if}
        {:else}
          <p>Results for “{submitted}”</p>
          <small>
            Only download recordings you have permission to use.{canBay
              ? " Torrent downloads can also share files with others."
              : ""}
          </small>
          {#each books.slice(0, shown) as book (book.key)}
            {@const existing = queue?.requests.find((j) => sameBook(j, book))}
            {@const recording = localEdition(book)}
            {@const detail = matchedEditions[book.key] ?? editions[book.key]?.[0]}
            {@const owned = recording ?? ownership[book.key]?.links?.[0]}
            <article class="recording">
              <div class="spine">
                {@render jacket(book.title, bookCover(book))}
              </div>
              <div>
                <h2>
                  <button class="booklink" onclick={() => openPreview(book)}>
                    {book.title}
                  </button>
                </h2>
                {#if book.author_name.length}<button
                    class="booklink writer"
                    onclick={() => viewAuthor(book.author_name[0])}
                  >
                    {book.author_name.join(", ")}
                  </button>{:else}Unknown author{/if}
                <small>{[book.first_publish_year, recording?.reader || detail?.reader ? "Read by "+(recording?.reader || detail?.reader) : "",
                  recording?.seconds ? Math.round(recording.seconds/60)+" min" : detail?.minutes ? detail.minutes+" min":""].filter(Boolean).join(" · ")}</small>
                <button
                  class="booklink writer"
                  onclick={() => openPreview(book)}
                >
                  Book details
                </button>
                {#if soulEnabled && prefs.soul && !owned && (!existing || existing.provider==="audiobookbay" && existing.state==="transferring")}
                  <button class="booklink writer" onclick={()=>trySoul(book.title,book.author_name[0],existing)}>Search Soulseek</button>
                {/if}
                {#if ownership[book.key]?.state === "Library check unavailable"}<small>
                    Library check unavailable
                  </small>{/if}
              </div>
              {#if owned}<a
                  class="primary"
                  href={owned.url}
                  target="_blank"
                  rel="noreferrer"
                >
                  Listen in Audiobookshelf ↗
                </a>
              {:else if existing?.state==="completed" && existing.item_id}
                <a class="primary" href={"/api/v1/activity/"+existing.job_id+"/open"} target="_blank" rel="noreferrer">Listen in Audiobookshelf ↗</a>
              {:else if existing}<button
                  class="soft"
                  onclick={() => navigate("Downloads")}
                >
                  {existing.state === "completed"
                    ? "In library"
                    : "View progress"}
                </button>
              {:else if !book.author_name.length}<small>Author unknown</small>
              {:else if !canGet}<small>Downloads disabled</small>
              {:else}<button
                  class="primary"
                  disabled={busy || !queue?.enabled}
                  onclick={() => downloadBook(book)}
                >
                  {resolving === book.title ? "Finding…" : "Download"}
                </button>{/if}
            </article>
          {/each}
          {#if books.length > shown}<button
              class="soft"
              onclick={() => {
                for (const b of books.slice(shown, shown + 5))
                  void checkOwnership(b);
                shown += 5;
              }}
            >
              Show more books
            </button>{/if}
        {/if}
      {/if}
    {:else}
      <div class="actions">
        {#each [["all", "All sources"], ...(prefs.soul && soulEnabled ? [["soul", "Soulseek"]] : []), ...(!focused && prefs.books ? [["books", "Open Library"]] : []), ...(!focused && prefs.audio || canVox ? [["audio", "LibriVox"]] : []), ...(!focused && prefs.approved && queue?.enabled ? [["approved", "Approved"]] : []), ...(prefs.bay && bayEnabled ? [["bay", "AudiobookBay"]] : [])] as [key, label]}<button
            aria-pressed={mode === key}
            onclick={() => {
              if (focused && searchedAll && submitted === bookQuery.trim()) {
                mode = key;
                return;
              }
              changeMode(key);
              if (bookQuery.trim().length >= 2) void searchBooks();
              else field.focus();
            }}
          >
            {label}
          </button>{/each}
      </div>
      <p>
        {mode === "all"
          ? focused
            ? "Search your audiobook sources by title and author."
            : "Search books, recordings and approved sources together."
          : mode === "soul"
            ? "Search Soulseek for audio folders."
            : mode === "bay"
              ? "Choose a recording or open its original listing."
              : mode === "approved"
                ? "Search approved recordings by title."
                : mode === "books"
                  ? "Search works by title or author. Book matches don’t guarantee an audio edition."
                  : "Search public-domain recordings by title."}
      </p>
      {#if !focused && queue?.enabled && mode === "all" && submitted.length >= 2}{#key submitted}<Discovery
            query={submitted}
            reader={prefs.reader}
            language={prefs.language}
            find={(q) => find(q, "all")}
            {refresh}
          />{/key}{/if}
      {#if !focused && prefs.libby && submitted}<a
          class="libby"
          rel="noreferrer"
          target="_blank"
          href={libby(submitted)}
        >
          {prefs.library ? "Search in Libby" : "Open Libby"} ↗
        </a>{/if}
      {#if loading}<p role="status">
          {soulLoading ? "Searching Soulseek…" : "Searching…"}
        </p>{/if}{#if error}<p role="alert">
          {error} <button onclick={searchBooks}>Retry</button>
        </p>
      {/if}{#if soulDone && (mode === "all" || mode === "soul")}{#key submitted}<Soulseek
            {folders}
            direct={directSoul}
            {busy}
            save={downloadFolder}
            {size}
            notice={soulNotice}
          />{/key}{/if}
      {#if mode === "bay" && !loading && searched && !listings.length && !error}<p>
          No AudiobookBay matches.
        </p>{/if}
      {#if mode!=="bay" && !books.length && !listings.length && !soulDone}{#if searched && !loading && !error}<p>
            No matches. Try a shorter title.
          </p>{/if}
        {#if !loading}<h2>Try a title</h2>
          <div class="shelf">
            {#each picks as p}<button
                class="card"
                onclick={() => find(p[0], mode)}
              >
                <div class="jacket">{@render jacket(p[0], p[5])}</div>
                <strong>{p[0]}</strong><small>{p[1]}</small>
              </button>{/each}
          </div>
        {/if}{:else if books.length}
        <div class="results">
          {#each books as book}
            <button
              class="card"
              onclick={() => openPreview(book)}
              onpointerenter={(e) => startHover(book, e)}
              onpointerleave={endHover}
            >
              <div class="jacket">
                {@render jacket(book.title, bookCover(book))}
              </div>
              <strong>{book.title}</strong><small>
                {book.author_name.join(", ")}
              </small><small>
                {book.recording ?? book.first_publish_year ?? ""}
              </small>
              <small>
                {providerLabel(book)}{book.engines
                  ? " · " + book.engines.join(", ")
                  : ""}
              </small>
              {#if current(book)}<small>{current(book)?.state}</small>{/if}
              {#if hovered === book.key}<span class="brief">
                  {summaries[book.key]?.text ??
                    editions[book.key]?.find(
                      (h) =>
                        ["Google Books", "Hardcover"].includes(h.provider) &&
                        h.details,
                    )?.details ??
                    summaries[book.key]?.error ??
                    (summaries[book.key]
                      ? "No description available."
                      : "Loading…")}
                </span>{/if}
            </button>{/each}
        </div>{/if}
      {#if listings.length && mode !== "soul"}
        <h2>AudiobookBay listings</h2>
        <p>
          {directBay
            ? "Choose a recording you have permission to download and share."
            : "Only recordings approved in the server catalog can be downloaded."}
        </p>
        <p role="status">{bayNotice}</p>
        {#each listings as listing}
          <article class="listing">
            {#if listing.cover}<div class="listing-art">{@render jacket(listing.title, listing.cover)}</div>{/if}
            <a href={listing.url} target="_blank" rel="noreferrer">
              {listing.title} ↗
            </a>
            {#if listing.details}<small>{listing.details}</small>{/if}
            {#each approvals.filter((s) => s.url === listingId(listing.url)) as approved}
              <small>
                {approved.title} · {approved.tracks} audio files · {size(
                  approved.bytes,
                )}
              </small>
              <div class="actions">
                <button
                  class="primary"
                  disabled={busy}
                  onclick={() => getListing(approved)}
                >
                  Download via qBittorrent
                </button>
                <button onclick={() => navigate("Downloads")}>Downloads</button>
              </div>
            {:else}{#if directBay && queue?.enabled}
                <div class="actions">
                  <button
                    class="primary"
                    disabled={busy}
                    onclick={() => getListing(listing, true)}
                  >
                    {busy ? "Checking listing…" : viaTorBox ? "Download via TorBox" : "Download via qBittorrent"}
                  </button>
                </div>
              {:else}<small>
                  {queue?.enabled
                    ? "No approved download for this listing"
                    : "Household queue disabled"}
                </small>{/if}{/each}
          </article>
        {/each}
      {/if}
    {/if}
  {:else if selected === "Downloads"}
    {@const {going, ready, stopped} = entries}
    {@const latest = going[0] ?? ready[0] ?? stopped[0]}
    {@const cover = latest?.job ? jobCover(latest.job) : latest?.title?.poster}
    {@const empty = !latest && !reels.waiting.length}
    {@const loading = !reels.loaded || (!queueError && (!queue || (queue.enabled && !activityReady)))}
    <div class="fn lit desktop" style={mood(cover)}>
      <Banner name="Downloads" {cover} art={shelfArt}
        facts={empty ? ["Movies", "Shows", "Audiobooks"] : kinds}
        marks={empty ? [] : [{value: String(ready.length), name: "Ready"}, ...(going.length ? [{value: String(going.length), name: "On the way"}] : []), ...(stopped.length ? [{value: String(stopped.length), name: "Didn’t make it"}] : []), ...(reels.waiting.length ? [{value: String(waitingRows.length), name: "Waiting"}] : [])]}>
        {#snippet stamp()}<Stamp name="Downloads" label={going[0]?.title?.title ?? (going[0]?.job ? friendlyTitle(going[0].job.title) : "Right now")} word={going.length ? share(going[0]) : latest ? "All done" : loading ? "One moment" : "All quiet"} mood={going.length ? "open" : latest ? "up" : "plain"}/>{/snippet}
        {#if latest}
          <p class="fnline">{going.length ? "Coming in now." : ready.length ? "Fresh off the press." : "Last one didn’t make it."}</p>
          <p>{#if latest.job}<strong>{friendlyTitle(latest.job.title)}</strong>{latest.job.book_author ? " by " + latest.job.book_author : ""} · {phase(latest.job)}
            {:else if latest.title}<strong>{latest.title.title}</strong>{latest.title.season ? ", season " + latest.title.season : ""}{latest.title.episode ? ", episode " + latest.title.episode : ""} · {latest.title.message || (ready.length ? "Ready to watch" : "Stopped")}{/if}</p>
          {#if going.length > 1}<p>Then {going.slice(1, 4).map(nameOf).join(", ")}{going.length > 4 ? " and " + (going.length - 4) + " more" : ""}.</p>{/if}
        {:else}<p class="fnline">{loading ? "Looking…" : "Nothing on the way."}</p><p>Movies, shows and books you request turn up here.</p>{/if}
        <div class="fnactions">
          {#if latest?.group && latest.title?.tmdb && !going.length}<a class="fnaction" href={titleAddress("tv",latest.title.tmdb,latest.title.title)}>View episodes</a>
          {:else if latest?.title?.link && !going.length}<a class="fnaction" href={latest.title.link} target="_blank" rel="noreferrer">Start watching ↗</a>
          {:else if latest?.job?.item_id && !going.length}<a class="fnaction" href={"/api/v1/activity/" + latest.job.job_id + "/open"} target="_blank" rel="noreferrer">Start listening ↗</a>
          {:else}<button class="fnaction" onclick={() => visit("Home")}>Find something</button>{/if}
          <button class="fnoutline refresh" onclick={() => { void refresh(); void reels.load(); }} class:healthy={live && !queueError && activityReady}>
            <RefreshCw size={16} />{live && !queueError && activityReady ? "Live" : "Refresh"}
          </button>
        </div>
      </Banner>
    </div>
    {@render warning()}
    {#if queue && !queue.enabled && !movieRequests}<p>
        The household queue is off. Set <code>
          REQUEST_ENABLE_LAN_QUEUE=true
        </code> on your trusted LAN to enable requests.
      </p>{/if}
    <p class="said" role="status">{notice || reels.said}</p>
    {#if going.length}<section class="lot" aria-labelledby="lot-going">
      <h2 id="lot-going">On the way</h2>
      {@render lot(going)}
    </section>{/if}
    {#if stopped.length || previousAttempts.size}<section class="lot" aria-labelledby="lot-stopped">
      <div class="lothead"><h2 id="lot-stopped">Didn’t make it</h2>
        {#if previousAttempts.size}<button aria-pressed={earlier} onclick={() => (earlier = !earlier)}>Earlier attempts ({previousAttempts.size})</button>{/if}
        {#if clearable > 1}<button disabled={busy} onclick={clearStopped}>Clear all ({clearable})</button>{/if}
      </div>
      {@render lot(stopped)}
    </section>{/if}
    {#if ready.length}{@const books = past.filter(j => j.state === "completed")}<section class="lot" aria-labelledby="lot-ready">
      <div class="lothead"><h2 id="lot-ready">Ready</h2>
        {#if books.length > 1}<button disabled={busy} onclick={() => dismissHistory(books)}>Clear book history ({Math.min(1000, books.length)})</button>{/if}
      </div>
      {@render readyWall(allReady ? ready : ready.slice(0, 18))}
      {#each past.filter(j => j.job_id === managing) as j (j.job_id)}<div class="jobs">{@render bookJob(j)}</div>{/each}
      {#if ready.length > 18}<button class="soft" onclick={() => (allReady = !allReady)}>{allReady ? "Show fewer" : "Show all " + ready.length}</button>{/if}
    </section>{/if}
    {#if reels.waiting.length}<section class="lot" aria-labelledby="lot-waiting">
      <h2 id="lot-waiting">Waiting for</h2>
      {@render lot(waitingRows)}
    </section>{/if}
    {#if empty && !loading}<div class="empty">
        <Activity size={28} />
        <h2>{queueError ? "Downloads unavailable" : "No downloads yet"}</h2>
        <button class="soft" onclick={() => visit("Home")}>Find something</button>
      </div>{/if}
    {#if more}<button class="soft" onclick={() => { limit += 100; void refresh(); }}>Load older activity</button>{/if}
  {:else if selected === "Settings"}
    {#key seedTitle}<MovieStream {seedTitle} {seedYear}/>{/key}
    {#if focused}
      <article class="recording">
        <div class="spine"><Headphones size={25} /></div>
        <div>
          <h2>Audiobook search</h2>
          <small>
            {advanced
              ? "Source details are visible."
              : "Choose a book and Request will find a recording."}
          </small>
        </div>
        <button class="soft" onclick={toggleOptions}>
          {advanced ? "Use simple view" : "Show source details"}
        </button>
      </article>
    {/if}
    <details class="advanced-settings">
      <summary>Advanced settings</summary>
      <div class="settings-links">
        <a href="#preferences">Search</a><a href="#backups">Backups</a><a
          href="#providers"
        >
          Providers
        </a><a href="#prowlarr">Prowlarr</a><a href="#engines">Engines</a><a href="#connections">Connections</a>
      </div>
      <section id="backups" class="prefs">
        <div class="line">
          <h2>Offline backups</h2>
          <button onclick={loadOffline} disabled={offlineBusy}>
            <RefreshCw size={16} />Refresh
          </button>
        </div>
        {#if offlineError}<p role="alert">{offlineError}</p>
        {:else if offline}
          <p>
            {offline.enabled
              ? "Monitoring approved files"
              : "New backups disabled"} · {size(storedBytes)} verified
          </p>
          <small>
            Loan deadlines apply only to the server’s offline copies. Originals
            are untouched.
          </small>
          {#each offline.records as record (record.id)}
            <article>
              <div class="line">
                <strong>{record.title}</strong><b>{record.state}</b>
              </div>
              <small>
                {record.expires
                  ? (record.state === "expired" ? "Expired " : "Due ") +
                    new Date(record.expires * 1000).toLocaleString()
                  : "Owned"} · {size(record.bytes)}
              </small>
              {#if record.checked}<small>
                  Last checked {new Date(
                    record.checked * 1000,
                  ).toLocaleString()}
                </small>{/if}
              {#if record.error}<p role="alert">{record.error}</p>{/if}
              {#if record.state === "verified"}<details>
                  <summary>Locate on server</summary><code>
                    offline/{record.token}-*
                  </code><small>
                    Relative to the Request data directory, in playback order.
                  </small>
                </details>{/if}
            </article>
          {:else}<p>No backup records yet.</p>{/each}
        {:else}<p>Checking backup status…</p>{/if}
      </section>
      <section id="preferences" class="prefs">
        <h2>Search preferences</h2>
        <p>Saved in this browser. These choices affect search results only.</p>
        <div class="choices">
          {#if soulEnabled}<label>
              <input type="checkbox" bind:checked={draft.soul} />Soulseek
            </label>{/if}
          <label>
            <input
              type="checkbox"
              bind:checked={draft.bay}
              disabled={!bayEnabled}
            />AudiobookBay {bayEnabled ? "" : "(server disabled)"}
          </label>
          {#if soulEnabled}<label>
              <input type="checkbox" bind:checked={draft.extras} />Show other
              sources
            </label>{/if}
          {#if !soulEnabled || draft.extras}
            <label>
              <input type="checkbox" bind:checked={draft.books} />Open Library
            </label>
            <label>
              <input type="checkbox" bind:checked={draft.audio} />LibriVox
            </label>
            <label>
              <input
                type="checkbox"
                bind:checked={draft.approved}
                disabled={!queue?.enabled}
              />Approved sources {queue?.enabled ? "" : "(queue off)"}
            </label>
            <label>
              <input type="checkbox" bind:checked={draft.preferLocal} />Prefer
              approved matches
            </label>
            <label>
              <input type="checkbox" bind:checked={draft.libby} />Libby links
            </label>
          {/if}
        </div>
        {#if !soulEnabled || draft.extras}<div class="fields">
            <label>
              Preferred language<input
                placeholder="English"
                maxlength="60"
                bind:value={draft.language}
              />
            </label>
            <label>
              Preferred narrator<input
                placeholder="Reader name"
                maxlength="100"
                bind:value={draft.reader}
              />
            </label>
            <label>
              Libby library<input
                placeholder="Library short name or link"
                disabled={!draft.libby}
                bind:value={draft.library}
              />
            </label>
          </div>
          <small>
            Paste your Libby library page link to search by title. Leave blank
            to open Libby’s home page. Borrowing and holds stay in Libby.
          </small>{/if}
        <div class="actions">
          <button class="primary" onclick={savePrefs}>
            Save preferences
          </button><button
            onclick={() => {
              draft = { ...defaults };
              saved = "Save to apply defaults.";
            }}
          >
            Restore defaults
          </button>
        </div>
        <div role="status">{saved}</div>
      </section>
      {#if settingsError}<p role="alert">
          {settingsError}
        </p>{:else if settingsLoading}<p>Loading integrations…</p>{:else}
        <h2 id="providers">Catalog providers</h2>
        <div class="integration-grid">
          {#if focused}
            <article class="integration-card">
              <strong>Soulseek</strong><small>
                {soulMessage}
              </small><small>
                {directSoul
                  ? soulStatus?.reachable && !enginesError && !checkingEngines ? "Downloads enabled" : "Downloads configured · connection unverified"
                  : "Search only · check the slskd volume and download setting"}
              </small>
            </article>
            <article class="integration-card">
              <strong>AudiobookBay</strong><small>
                {bayEnabled ? "Search enabled" : "Search disabled"}
              </small><small>
                {directBay
                  ? viaTorBox ? "TorBox downloads enabled" : "qBittorrent downloads enabled"
                  : "Direct downloads disabled"}
              </small>
            </article>
            <article class="integration-card">
              <strong>LibriVox</strong><small>Search enabled</small><small>
                {directVox ? "Downloads enabled, from archive.org" : "Downloads disabled"}
              </small>
            </article>
          {:else}{#each providers as provider}<article class="integration-card">
                <strong class:configured={provider.discovery}>
                  {provider.name}
                </strong><small>
                  {provider.discovery
                    ? "Discovery available"
                    : "Discovery pending"}
                </small><small>
                  {provider.acquisition
                    ? "Approved sources configured"
                    : "Acquisition disabled"}
                </small>
              </article>{/each}{/if}
        </div>
        <Prowlarr />
        <h2 id="engines">Acquisition engines</h2>
        <button class="primary" onclick={loadEngines}>
          Check engines
        </button>{#if enginesError}<p role="alert">{enginesError}</p>{/if}
        <div class="integration-grid">
          {#each engines.filter((e) => !focused || e.name === "slskd") as engine}<article
              class="integration-card"
            >
              <strong>{engine.name}</strong><small>{engine.message}</small>
            </article>{/each}
        </div>
        <h2 id="connections">Server connections</h2>
        <div class="integration-grid">
          {#each integrations.filter((i) => !focused || ["Audiobookshelf", "qBittorrent", "Soulseek"].includes(i.name)) as integration}
            {@const isSoul = integration.setting==="REQUEST_SLSKD_URL"}
            <article
              class="integration-card"
            >
              <strong class:configured={isSoul ? !!soulStatus?.reachable && !enginesError && !checkingEngines : integration.configured}>
                {integration.name}
              </strong><small aria-live="polite">{#if isSoul}{soulMessage}{:else}
                {integration.configured
                  ? testResults[integration.setting] ? "Configured" : "Configured · untested"
                  : "Not configured"}{/if}
              </small><code>
                {integration.setting}
              </code>{#if integration.setting === "REQUEST_ABS_URL"}<button
                  class="primary"
                  disabled={libraryTesting || !integration.configured}
                  onclick={checkLibrary}
                >
                  {libraryTesting ? "Checking…" : "Verify library access"}
                </button>{#if libraryStatus}<small aria-live="polite">
                    {libraryStatus}
                  </small>{/if}{/if}{#if testable.includes(integration.setting)}<button
                  class="primary"
                  disabled={!integration.configured ||
                    testing[integration.setting]}
                  onclick={() => testConnection(integration.setting)}
                >
                  {testing[integration.setting]
                    ? "Testing…"
                    : integration.setting==="REQUEST_QBIT_URL" ? "Test login" : "Test connection"}
                </button>{#if testResults[integration.setting]}<small
                    aria-live="polite"
                  >
                    {testResults[integration.setting]}
                  </small>{/if}{:else if isSoul}
                  <button class="primary" disabled={checkingEngines || !integration.configured} onclick={loadEngines}>
                    {checkingEngines ? "Checking…" : "Test Soulseek"}
                  </button>
                {:else if integration.setting==="REQUEST_PROWLARR_URL"}<a href="#prowlarr">Status and test search</a>
                {:else}<small>
                  Connection adapter pending
                </small>{/if}
            </article>{/each}
        </div>{/if}
    </details>
  {/if}
</main>
<dialog
  class="bookpage"
  bind:this={dialog}
  aria-labelledby="title"
  onclose={bookClosed}
>
  {#if preview}
    {@const book = preview}
    {@const job = current(book)}
    {@const local = localEdition(book)}
    {@const ready = queue?.requests.find(j=>sameBook(j,book) && j.state==="completed" && j.item_id)}
    {@const related = relatedBooks(book, local)}
    {@const edition = (selected==="Browse" && matchedEditions[book.key]) || editions[book.key]?.find(
      (h) => h.reader || h.minutes || h.series,
    )}
    {@const cover = bookCover(book)}
    {@const series = local ? local.series : edition?.series ? edition.series + (edition.position ? " · Book " + edition.position : "")
      : known.sound?.series ? known.sound.series + (known.sound.place ? " · Book " + known.sound.place : "") : ""}
    {@const told = local?.description || summaries[book.key]?.text || known.sound?.about ||
      editions[book.key]?.find((h) => ["Google Books", "Hardcover"].includes(h.provider) && h.details)?.details}
    <div class="fn lit" style="--l:{bookColour.l};--s:{bookColour.s};--hue:{bookColour.h}">
    <div class="fnhero full paper">
      <div class="fnstage">{#if cover}{#key cover}<img class="fnscene haze" src={cover} alt="" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute("hidden","")}/>{/key}{/if}</div>
      <div class="preview-art">{@render jacket(book.title, cover, true)}</div>
      <div class="fncopy">
        <h1 id="title" class:long={book.title.length>22}><span>{book.title}</span></h1>
        <TitleBill kind="book" onfirst={book.author_name[0] ? () => viewAuthor(book.author_name[0]) : undefined}
          facts={known.facts(book.author_name.join(", "), book.first_publish_year || Number(book.audio?.copyright_year) || undefined,
            local?.reader || edition?.reader || book.audio?.readers?.slice(0,2).join(" & ") || "",
            Math.round((local?.seconds ?? 0) / 60) || edition?.minutes || 0)}/>
        <div class="fnunder">
          <div class="fnact">
            {#if series}<p class="fnline">{series}</p>{/if}
            {#if told}{#key book.key}<Blurb text={told} full/>{/key}
            {:else}<p>{summaries[book.key]?.error ?? (summaries[book.key] ? "No description available." : "Loading description…")}</p>
              {#if summaries[book.key]?.error}<button class="more" onclick={() => loadSummary(book)}>Retry description</button>{/if}{/if}
            {#if known.review}<TitleReview review={known.review}/>{/if}
            <div class="fnactions">
              {#if local}
                <a class="fnaction" href={local.url} target="_blank" rel="noreferrer">{local.progress && !local.finished ? "Resume" : "Listen"} in Audiobookshelf ↗</a>
              {:else if book.key.startsWith("abs:")}
                <p>This saved edition isn’t in the current library. Refresh My Library to check again.</p>
              {:else}
                {@const owned = (ownership[book.key]?.links ?? []).filter(l => l.url)}
                {#each owned as link}<a class="fnaction" href={link.url} target="_blank" rel="noreferrer">Open in Audiobookshelf ↗</a>{/each}
                {#if simple || (smart && selected==="Browse")}
                  {#if owned.length || ownership[book.key]?.links?.length}
                    <!-- It is in the library. The button above opens it. -->
                  {:else if ready}
                    <a class="fnaction" href={"/api/v1/activity/"+ready.job_id+"/open"} target="_blank" rel="noreferrer">Listen in Audiobookshelf ↗</a>
                  {:else if queue?.requests.some((j) => sameBook(j, book))}
                    <button class="fnaction" onclick={() => { dialog.close(); navigate("Downloads"); }}>View progress</button>
                  {:else}
                    <button class="fnaction" disabled={busy || !queue?.enabled || !book.author_name[0] || !canGet}
                      onclick={() => downloadBook(book)}>Download</button>
                  {/if}
                {:else if book.brief}
                  <button class="fnaction" onclick={() => find(book.title, "audio")}>Find recordings</button>
                  {#if !focused}<button class="fnoutline" onclick={() => find(book.title, "books")}>Find book</button>{/if}
                {:else}
                  {#if job && !["cancelled", "failed"].includes(job.state)}
                    <button class="fnaction" onclick={() => { dialog.close(); navigate("Downloads"); }}>{canVox && book.recording ? phase(job) : job.state} · View activity</button>
                  {:else}
                    <button class="fnaction" disabled={busy || !queue?.enabled} onclick={() => requestBook(book)}>
                      {busy ? "Saving…" : !queue?.enabled ? "Queue unavailable" : book.recording ? (canVox ? "Download recording" : "Request recording") : "Request book"}
                    </button>
                  {/if}
                  {#if !book.recording}<button class="fnoutline" onclick={() => find(book.title, "audio")}>Find recordings</button>{/if}
                {/if}
              {/if}
              <button class="fnoutline save-book" aria-pressed={isSaved(book)} disabled={saving || !queue} onclick={() => toggleBookmark(book)}>
                <Bookmark size={16}/>{isSaved(book) ? "Saved for later" : "Save for later"}
              </button>
              {#if !focused && prefs.libby}<a class="fnoutline libby" href={libby(book.title)} rel="noreferrer" target="_blank">
                {prefs.library ? "Search in Libby" : "Open Libby"} ↗</a>{/if}
            </div>
            {#if saveError}<p role="alert">{saveError}</p>{/if}
            <p class="fine" role="status">{notice || [
              local ? "In your Audiobookshelf library" : book.recording ? (canVox ? "Read by volunteers, and free to use in the USA. Elsewhere, check that the book is out of copyright" : "LibriVox recording") : "",
              !local && !book.key.startsWith("abs:") ? "Audiobookshelf · " + (ownership[book.key]?.state ?? "Checking…") : "",
              !local && edition && !book.recording ? "The available recording may differ" : "",
              (simple || (smart && selected==="Browse")) && !local && canBay ? "Only download recordings you have permission to use. Torrents can also share files" : "",
            ].filter(Boolean).join(". ").replace(/([^.…])$/, "$1.")}</p>
          </div>
          <BookSide {known} open={(film) => location.assign(titleAddress(film.kind, film.tmdb ?? "", film.title))}/>
        </div>
      </div>
      <button class="fnback" aria-label="Close preview" onclick={() => dialog.close()}><ArrowLeft size={16}/> Back</button>
    </div>
    <div class="bookmore">
      {#if local && versions(local).length>1}
        <details class="shelf-tools">
          <summary>All recordings ({versions(local).length})</summary>
          {#each versions(local) as v (v.id)}
            <button class="soft" disabled={v.id===local.id} onclick={()=>openPreview(libraryBook(v))}>
              {v.reader || v.title} · {Math.round(v.seconds/60)} min{v.id===local.id?" · Selected":""}
            </button>
          {/each}
        </details>
      {/if}
      {#if book.audio?.chapters?.length}<details>
        <summary>Section titles ({book.audio.chapters.length})</summary>
        <ol>{#each book.audio.chapters as chapter}<li>{chapter}</li>{/each}</ol>
      </details>{/if}
      {#if !simple && !book.brief && !local && !book.key.startsWith("abs:")}<p class="fine">
        {#if sources?.enabled}
          {#each sources.results as candidate, i}
            <span>
              {i === 0 ? "First choice" : "Alternative"} · {candidate.engine} · {candidate.tracks}
              tracks · {size(candidate.bytes)}
            </span><br />
          {:else}{canVox && book.recording ? "Comes straight from LibriVox’s files at archive.org." : "No approved source yet. Your request will stay pending."}{/each}
        {:else if sources}Automatic acquisition is off.{:else}Source status
          unavailable.{/if}
      </p>{/if}
      {#if related.length}
        <h2>Related in your library</h2>
        <div class="shelf">
          {#each related as item}
            <button class="card" onclick={() => openPreview(libraryBook(item))}>
              <span class="jacket">{@render jacket(item.title,bookCover(libraryBook(item)))}</span>
              <strong>{item.title}</strong><small>{item.author}</small>
            </button>
          {/each}
        </div>
      {/if}
    </div>
    </div>
  {/if}
</dialog>
