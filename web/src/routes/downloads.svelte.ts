import { appFetch } from './session';
import { deviceHeader } from './push';

/** A movie or a season on the Downloads page. */
export type Title = {
  key: string; id: number; kind: 'movie' | 'tv'; state: 'going' | 'ready' | 'stopped' | 'waiting';
  title: string; year?: number; season?: number; tmdb?: string; poster?: string;
  link?: string; message: string; progress?: number; other?: boolean; last?: string; at: number;
};
type Ask = { id: number; kind: 'movie' | 'tv'; title: string; poster: string | null; year: number | null; season: number | null;
  tmdb: string | null; state: string; message: string; progress: number | null; other: boolean; at: number };
type Kept = { id: number; kind: 'movie' | 'season' | 'finale'; title: string; key?: string; year?: number; season?: number; tmdb?: string;
  state: string; link: string | null; art?: string | null; poster?: string | null; last?: string | null; at?: number };

const plain = (t: string) => t.replace(/[^a-z0-9]/gi, '').toLowerCase();
const subject = (t: { tmdb?: string | null; season?: number | null; title: string; year?: number | null; key?: string }) =>
  t.season != null ? 'tv' + t.tmdb + ':' + t.season : 'movie' + (t.key ?? plain(t.title)) + ':' + t.year;

/** What Request is doing about movies and shows. Reads its own notes only, so asking often costs nothing. */
export class Reels {
  #asks = $state.raw<Ask[]>([]);
  #kept = $state.raw<Kept[]>([]);
  busy = $state('');
  said = $state('');
  loaded = $state(false);
  #titles = $derived.by(() => {
    const asked = this.#asks.map((a): Title => ({
      key: 'ask' + a.id, id: a.id, kind: a.kind, state: a.state === 'working' ? 'going' : 'stopped', title: a.title,
      year: a.year ?? undefined, season: a.season ?? undefined, tmdb: a.tmdb ?? undefined, poster: a.poster ?? undefined,
      message: a.message, progress: a.progress ?? undefined, other: a.other, at: a.at,
    }));
    const listed = new Set(this.#asks.map(subject));
    const kept = this.#kept.filter(k => k.kind === 'finale' || k.state === 'available' || !listed.has(subject(k))).map((k): Title => ({
      key: k.kind + k.id, id: k.id, kind: k.kind === 'movie' ? 'movie' : 'tv',
      state: k.kind === 'finale' ? 'waiting' : k.state === 'available' ? 'ready' : 'going',
      title: k.title, year: k.year, season: k.season, tmdb: k.tmdb, poster: k.art ?? k.poster ?? undefined, link: k.link ?? undefined,
      message: k.kind === 'finale' ? '' : k.state === 'available' ? '' : 'Jellyfin hasn’t listed it yet.', last: k.last ?? undefined, at: k.at ?? 0,
    }));
    return [...asked, ...kept];
  });
  #only = (state: Title['state']) => this.#titles.filter(t => t.state === state);
  going = $derived(this.#only('going'));
  ready = $derived(this.#only('ready'));
  stopped = $derived(this.#only('stopped'));
  waiting = $derived(this.#only('waiting').sort((a, b) => (a.last ?? '9').localeCompare(b.last ?? '9')));

  constructor(open: () => boolean) {
    $effect(() => {
      if (!open()) return;
      let timer: ReturnType<typeof setTimeout>, over = false;
      const again = async () => {
        if (document.visibilityState === 'visible') await this.load();
        if (!over) timer = setTimeout(again, this.going.length ? 4000 : 20000);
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
    const [asks, kept] = await Promise.all([read<Ask>('asks'), read<Kept>('watching')]);
    if (asks) this.#asks = asks;
    if (kept) this.#kept = kept;
    this.loaded = true;
  }
  async #post(t: Title, path: string, good: string) {
    if (this.busy) return;
    this.busy = t.key;
    this.said = '';
    try {
      const r = await appFetch('/api/v1/' + path, { method: 'POST', headers: { ...deviceHeader() }, signal: AbortSignal.timeout(20000) });
      this.said = r.ok ? good : 'That didn’t work. Try again shortly.';
      await this.load();
    } catch { this.said = 'The connection was interrupted. Try again.'; }
    this.busy = '';
  }
  again = (t: Title) => this.#post(t, 'asks/' + t.id + '/again', '');
  dismiss = (t: Title) => this.#post(t, 'asks/' + t.id + '/dismiss', t.title + ' is off the list.');
  stopWaiting = (t: Title) => this.#post(t, 'watching/finale/' + t.id + '/done', 'Okay, Request won’t wait for ' + t.title + '.');
}
