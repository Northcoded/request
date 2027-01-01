import { genres } from './discover';

/** What the address bar says about where someone is, both ways. */
export type Place = { tab?: string; query?: string; kind?: 'movie' | 'tv'; tmdb?: string; season?: number; age?: number;
  /** What For you is narrowed down to. */
  type?: string; lists?: string;
  /** Something at the Internet Archive. */
  item?: string; file?: string;
  /** One of the audiobook pages or Downloads, and whose books it shows. */
  away?: string; genre?: string; author?: string };

const tabs: Record<string, string> = {
  Home: '/', Movies: '/movies', 'TV Shows': '/tv-shows', Audiobooks: '/audiobooks',
  Explore:'/explore', 'For you': '/for-you', 'Video Store': '/video-store', 'Walk in': '/video-store/inside', 'My store': '/video-store/manage', Archive: '/archive', 'Coming soon': '/coming-soon', Cinemania: '/cinemania', 'My list': '/my-list', Settings: '/settings',
};
// The pages outside the main screen.
const away: Record<string, string> = {
  Library: '/library', Downloads: '/downloads', Settings: '/audiobooks/settings', Browse: '/audiobooks/search',
};
const flip = (o: Record<string, string>) => Object.fromEntries(Object.entries(o).map(([a, b]) => [b, a]));
const tabAt = flip(tabs), awayAt = flip(away);

const slug = (s: string) => s.normalize('NFD').replace(/[\u0300-\u036f'’]/g, '').toLowerCase()
  .replace(/[^a-z0-9]+/g, '-').slice(0, 60).replace(/^-|-$/g, '');

function words(part: string) {
  try { return decodeURIComponent(part); } catch { return part; }
}

/** The name is only there to read. The number finds the title. */
export function titleAddress(kind: string, tmdb: string, title: string, season?: number) {
  const name = slug(title);
  return `/${kind}/${tmdb}${name ? '/' + name : ''}${season ? '?season=' + season : ''}`;
}
export const driveAddress = (film: string) => '/drive-in' + (film ? '/' + film : '');
/** Something at the Internet Archive has its own name there. */
export const archiveAddress = (id: string, file?: string | null) => '/archive/' + encodeURIComponent(id) + (file ? '?file=' + encodeURIComponent(file) : '');
export function tabAddress(tab: string, query = '', age = 0, only: { type?: string; lists?: string } = {}) {
  const more = new URLSearchParams(query ? { q: query, ...(only.type ? { type: only.type } : {}) } : age ? { age: String(age) }
    : { ...(only.type ? { type: only.type } : {}), ...(only.lists ? { lists: only.lists } : {}) }).toString().replace(/\+/g, '%20');
  return (tabs[tab] ?? '/') + (more ? '?' + more : '');
}
export const awayAddress = (page: string, { genre = '', author = '', query = '' } = {}) =>
  page === 'Shelf' ? (author ? '/audiobooks/author/' + encodeURIComponent(author) : '/audiobooks/genre/' + slug(genre))
    : (away[page] ?? tabs.Audiobooks) + (page === 'Browse' && query ? '?q=' + encodeURIComponent(query) : '');

export function readAddress(href: string): Place {
  const { pathname, searchParams } = new URL(href);
  const path = pathname.replace(/(.)\/$/, '$1');
  const [, kind, tmdb] = /^\/(movie|tv)\/(\d{1,9})(?:\/|$)/.exec(path) ?? [];
  if (kind) return { kind: kind as 'movie' | 'tv', tmdb, season: Number(searchParams.get('season')) || undefined };
  // The older addresses still work.
  const view = searchParams.get('view');
  if (view === 'downloads') return { away: 'Downloads' };
  if (view === 'books' || path === '/audiobooks/find') return { tab: 'Audiobooks' };
  const query = searchParams.get('q')?.slice(0, 120) || undefined;
  if (awayAt[path]) return { away: awayAt[path], query };
  const [, shelf, name] = /^\/audiobooks\/(genre|author)\/([^/]+)$/.exec(path) ?? [];
  if (shelf === 'genre') {
    const genre = genres.find((g) => slug(g) === name);
    return genre ? { away: 'Shelf', genre } : { tab: 'Audiobooks' };
  }
  if (shelf) return { away: 'Shelf', author: words(name).slice(0, 120) };
  const [, item] = /^\/archive\/([\w.-]{1,120})$/.exec(path) ?? [];
  if (item) return { tab: 'Archive', item, file: searchParams.get('file')?.slice(0, 400) || undefined };
  if (path === tabs.Archive) return { tab: 'Archive', query, type: /^(taped|video|radio|audio|tv|kids|films|hosts|serials|sound|extras|19[4-9]\d|200\d)$/.exec(searchParams.get('type') ?? '')?.[0],
    lists: /^[a-z]{4,8}\.[\p{L}\d]+(-[\p{L}\d]+)*$|^[a-z]{2,16}(\.\d{4}|\.)?(\.[a-z]{2,8})?$|^[\p{L}\d]+(-[\p{L}\d]+)*$/u.exec(searchParams.get('lists') ?? '')?.[0] };
  if (path === tabs['My store']) return { tab: 'My store', type: ['stock', 'buy', 'floor', 'team', 'league'].find((t) => t === searchParams.get('type')),
    lists: searchParams.get('lists')?.slice(0, 80) || undefined };
  if (path === tabs['Coming soon']) return { tab: 'Coming soon', type: ['movie', 'tv', 'book'].find((t) => t === searchParams.get('type')) };
  const [, drive] = /^\/drive-in(?:\/(\d{1,9}))?$/.exec(path) ?? [];
  if (path.startsWith('/drive-in')) return { tab: 'Drive-in', type: drive };
  const age = Number(searchParams.get('age'));
  if (path === tabs['For you'] && !query) return { tab: 'For you', type: ['movie', 'tv', 'book', 'deep', 'rated', 'profile', 'connections'].find((t) => t === searchParams.get('type')),
    lists: searchParams.get('lists')?.slice(0, 40) || undefined };
  return { tab: tabAt[path] ?? 'Home', query, age: age >= 2 && age <= 16 && Number.isInteger(age) ? age : undefined };
}
