import { appFetch } from './session';
import { deviceHeader } from './push';

/** A movie or a season on the Downloads page. */
export type Title = {
  key: string; id: number; kind: 'movie' | 'tv'; state: 'going' | 'ready' | 'stopped' | 'waiting';
  title: string; year?: number; season?: number; episode?: number; subscription?: boolean; batch?:boolean; pending?: number; ended?: boolean; tmdb?: string; poster?: string; quality?: string;
  link?: string; message: string; progress?: number; other?: boolean; last?: string; at: number;
  /** TorBox holds on to it for good. */
  kept?: boolean;
  /** A movie Request already looks for, rather than one that isn't out yet. */
  looking?: boolean;
  /** Its place in Jellyfin, when it has one: what Keep, Get it again and Clear it out work on. */
  home?: string;
  /** TorBox no longer has the file behind it. */
  lost?: boolean;
};
type Ask = { id: number; subject?: string; kind: 'movie' | 'tv'; title: string; poster: string | null; year: number | null; season: number | null; episode?: number | null;
  tmdb: string | null; quality?: string | null; state: string; message: string; progress: number | null; other: boolean; at: number };
type Kept = { id: number; subject?: string; batch?:boolean; kind: 'movie' | 'season' | 'finale' | 'premiere' | 'subscription'; episode?: number; pending?: number; title: string; year?: number; season?: number; tmdb?: string | null;
  quality?: string | null; kept?: boolean; lost?: { why: string | null } | null;
  state: string; link: string | null; art?: string | null; poster?: string | null; last?: string | null; looking?: boolean; at?: number };

/** What Request is doing about movies and shows. Reads its own notes only, so asking often costs nothing. */
export class Reels {
  #asks = $state.raw<Ask[]>([]);
  #kept = $state.raw<Kept[]>([]);
  busy = $state('');
  said = $state('');
  loaded = $state(false);
  #titles = $derived.by(() => {
    const homes = new Map(this.#kept.map(k => [k.subject, k]));
    const asked = this.#asks.map((a): Title => {
      const home = a.subject ? homes.get(a.subject) : undefined;
      return {
        key: 'ask' + a.id, id: a.id, kind: a.kind, state: a.state === 'working' ? 'going' : 'stopped', title: a.title,
        year: a.year ?? undefined, season: a.season ?? undefined, episode: a.episode ?? undefined, tmdb: a.tmdb ?? undefined, poster: a.poster ?? home?.art ?? undefined,
        quality: a.quality ?? undefined, message: a.message, progress: a.progress ?? undefined, other: a.other, at: a.at,
        home: home?.lost ? home.kind + '/' + home.id : undefined, lost: !!home?.lost,
      };
    });
    const listed = new Set(this.#asks.map(a => a.subject));
    const kept = this.#kept.flatMap((k): Title[] => {
      const base = {
        key: k.kind + k.id, id: k.id, kind: k.kind === 'movie' || k.kind === 'premiere' ? 'movie' as const : 'tv' as const, title: k.title, year: k.year, season: k.season, episode: k.episode, batch:k.batch, subscription: k.kind === 'subscription', pending: k.pending, ended:k.state==='ended',
        tmdb: k.tmdb ?? undefined, poster: k.art ?? k.poster ?? undefined, link: k.link ?? undefined, quality: k.quality ?? undefined,
        kept: !!k.kept, lost: !!k.lost, last: k.last ?? undefined, looking: k.looking, at: k.at ?? 0, message: '',
      };
      if (k.kind === 'finale' || k.kind === 'premiere' || k.kind === 'subscription') return [{ ...base, state: 'waiting' }];
      const home = k.kind + '/' + k.id;
      if (k.state === 'available' && !k.lost) return [{ ...base, home, state: 'ready' }];
      // The request for it says more.
      if (listed.has(k.subject)) return [];
      if (k.lost?.why) return [{ ...base, home, state: 'stopped', message: 'TorBox let this one go. ' + k.lost.why }];
      return [{ ...base, home, state: 'going', message: k.lost ? 'TorBox let this one go. Request is finding another copy.' : 'Jellyfin hasn’t listed it yet.' }];
    });
    return [...asked, ...kept];
  });
  #only = (state: Title['state']) => this.#titles.filter(t => t.state === state);
  going = $derived(this.#only('going'));
  ready = $derived(this.#only('ready'));
  stopped = $derived(this.#only('stopped'));
  waiting = $derived(this.#only('waiting').sort((a, b) => (a.last ?? '9').localeCompare(b.last ?? '9')));

  private snapshot?: () => Promise<Kept[] | undefined>;
  constructor(open: () => boolean, snapshot?: () => Promise<Kept[] | undefined>) {
    this.snapshot = snapshot;
    $effect(() => {
      if (!open()) return;
      let timer: ReturnType<typeof setTimeout>, over = false, quiet = 0;
      const again = async () => {
        // With nothing on the way, every fifth turn is enough. A retry can start something in between.
        if (document.visibilityState === 'visible' && (quiet++ % 5 === 0 || this.going.length)) await this.load();
        if (!over) timer = setTimeout(again, 4000);
      };
      const seen = () => { if (document.visibilityState === 'visible') void this.load(); };
      void again();
      document.addEventListener('visibilitychange', seen);
      return () => { over = true; clearTimeout(timer); document.removeEventListener('visibilitychange', seen); };
    });
  }
  async load() {
    const read = async <T>(path: string): Promise<T[] | undefined> => {
      try {
        const r = await appFetch('/api/v1/' + path, { signal: AbortSignal.timeout(12000) });
        const rows = r.ok ? await r.json() : undefined;
        return Array.isArray(rows) ? rows : undefined;
      } catch { return undefined; }
    };
    const [asks, kept] = await Promise.all([read<Ask>('asks'), this.snapshot ? this.snapshot() : read<Kept>('watching')]);
    if (asks) this.#asks = asks;
    if (kept) this.#kept = kept;
    this.loaded = true;
  }
  /** Says what the server said, or the given words when it said nothing. */
  async #post(t: Title, path: string, good = '', body?: object) {
    if (this.busy) return false;
    this.busy = t.key;
    this.said = '';
    try {
      const r = await appFetch('/api/v1/' + path, { method: 'POST', headers: { ...deviceHeader(), ...(body ? { 'Content-Type': 'application/json' } : {}) },
        ...(body ? { body: JSON.stringify(body) } : {}), signal: AbortSignal.timeout(60000) });
      const said = (await r.json().catch(() => null))?.message;
      this.said = r.ok ? (said ? t.title + ': ' + said : good)
        : said ?? (r.status === 423 ? 'Another title is being checked. Try again shortly.' : 'That didn’t work. Try again shortly.');
      await this.load();
      return r.ok;
    } catch { this.said = 'The connection was interrupted. Try again.'; return false; }
    finally { this.busy = ''; }
  }
  async manageReady(rows:Title[], action:'keep'|'done'){
    const targets=rows.filter(t=>t.home&&t.state==='ready'&&t.kind==='tv'&&(action==='done'||!t.kept));
    if(!targets.length||this.busy)return;
    if(action==='done'&&!window.confirm('Remove all '+targets.length+' ready entries for '+targets[0].title+' from Jellyfin? Your subscription will stay active if you have one.'))return;
    for(const t of targets){
      if(!await this.#post(t,'watching/'+t.home+'/'+action))break;
    }
  }
  /** Once more: a request that stopped, or a title TorBox let go of. */
  again = (t: Title) => this.#post(t, t.key.startsWith('ask') ? 'asks/' + t.id + '/again' : 'watching/' + t.home + '/again');
  /** Changed your mind: TorBox drops it, and a copy in Jellyfin stays. */
  stop = (t: Title) => this.#post(t, 'asks/' + t.id + '/stop', 'Okay, Request stopped getting ' + t.title + '.');
  /** Nothing was there today. Request looks again by itself. */
  wait = (t: Title) => this.#post(t, t.kind === 'tv' ? 'shows/finale' : 'movies/wait', '', {
    tmdb: Number(t.tmdb), ...(t.kind === 'tv' ? { season: t.season } : { title: t.title, year: t.year }), ...(t.quality ? { quality: t.quality } : {}) });
  dismiss = (t: Title) => this.#post(t, 'asks/' + t.id + '/dismiss', t.title + ' is off the list.');
  clear = (t: Title) => this.#post(t, 'watching/' + t.home + '/done');
  hold = (t: Title) => this.#post(t, 'watching/' + t.home + (t.kept ? '/let-go' : '/keep'));
  unsubscribe = (t: Title) => this.#post(t, 'watching/subscription/' + t.id + '/done');
  stopWaiting = (t: Title) => this.#post(t, 'watching/' + (t.kind === 'tv' ? 'finale/' : 'premiere/') + t.id + '/done', 'Okay, Request won’t wait for ' + t.title + '.');
}
