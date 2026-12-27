/** What the address bar says about where someone is, both ways. */
export type Place = { tab?: string; query?: string; kind?: 'movie' | 'tv'; tmdb?: string; season?: number; age?: number; away?: string };

const tabs: Record<string, string> = {
  Home: '/', Movies: '/movies', 'TV Shows': '/tv-shows', Audiobooks: '/audiobooks',
  Explore:'/explore', 'Video Store': '/video-store', 'My list': '/my-list', Settings: '/settings',
};
// The audiobook side's own pages.
const away: Record<string, string> = {
  Library: '/library', Downloads: '/downloads', Settings: '/audiobooks/settings', Home: '/audiobooks/find',
};
const flip = (o: Record<string, string>) => Object.fromEntries(Object.entries(o).map(([a, b]) => [b, a]));
const tabAt = flip(tabs), awayAt = flip(away);

const slug = (s: string) => s.normalize('NFD').replace(/[\u0300-\u036f'’]/g, '').toLowerCase()
  .replace(/[^a-z0-9]+/g, '-').slice(0, 60).replace(/^-|-$/g, '');

/** The name is only there to read. The number finds the title. */
export function titleAddress(kind: string, tmdb: string, title: string, season?: number) {
  const name = slug(title);
  return `/${kind}/${tmdb}${name ? '/' + name : ''}${season ? '?season=' + season : ''}`;
}
export const tabAddress = (tab: string, query = '', age = 0) =>
  (tabs[tab] ?? '/') + (query ? '?q=' + encodeURIComponent(query) : age ? '?age=' + age : '');
export const awayAddress = (page: string) => away[page] ?? away.Home;

export function readAddress(href: string): Place {
  const { pathname, searchParams } = new URL(href);
  const path = pathname.replace(/(.)\/$/, '$1');
  const [, kind, tmdb] = /^\/(movie|tv)\/(\d{1,9})(?:\/|$)/.exec(path) ?? [];
  if (kind) return { kind: kind as 'movie' | 'tv', tmdb, season: Number(searchParams.get('season')) || undefined };
  // The older addresses still work.
  const view = searchParams.get('view');
  if (view === 'downloads') return { away: 'Downloads' };
  if (view === 'books') return { away: 'Home' };
  if (awayAt[path]) return { away: awayAt[path] };
  const age = Number(searchParams.get('age'));
  return { tab: tabAt[path] ?? 'Home', query: searchParams.get('q')?.slice(0, 120) || undefined, age: age >= 2 && age <= 16 && Number.isInteger(age) ? age : undefined };
}
