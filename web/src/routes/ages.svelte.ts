import { appFetch } from './session';

type Named = { kind: string; tmdb?: string; age?: number };
const at = (i: Named) => (i.kind === 'movie' || i.kind === 'tv') && /^\d+$/.test(i.tmdb ?? '') ? i.kind + '/' + i.tmdb : '';

/** Common Sense Media's ages for the posters on screen. A whole shelf is asked for at once. */
class Ages {
  // The age, and whether it is theirs. Null when nobody gave one.
  #known = $state.raw<Record<string, [number, boolean] | null>>({});
  #open = new Set<string>();
  #asked = new Set<string>();
  #soon: ReturnType<typeof setTimeout> | undefined;
  #off = false;
  /** Only what Common Sense Media said itself. An estimate shows on a title's own page, with its reason. */
  of(i: Named) {
    const known = this.#known[at(i)];
    return known?.[1] ? known[0] : undefined;
  }
  /** Shelves that were picked by age already know it. */
  learn(items: Named[]) {
    const more = items.flatMap((i): [string, [number, boolean]][] => i.age && at(i) && !this.#known[at(i)] ? [[at(i), [i.age, true]]] : []);
    if (more.length) this.#known = { ...this.#known, ...Object.fromEntries(more) };
  }
  want(items: Named[]) {
    if (this.#off) return;
    for (const key of items.map(at)) if (key && !(key in this.#known) && !this.#asked.has(key)) this.#open.add(key);
    if (this.#open.size) this.#soon ??= setTimeout(() => { this.#soon = undefined; void this.#ask(); }, 80);
  }
  async #ask() {
    const open = [...this.#open];
    this.#open.clear();
    for (const key of open) this.#asked.add(key);
    for (const kind of ['movie', 'tv']) {
      const ids = open.filter(k => k.startsWith(kind + '/')).map(k => k.slice(kind.length + 1));
      while (ids.length && !this.#off) {
        const some = ids.splice(0, 200);
        try {
          const r = await appFetch('/api/v1/cinema/ages/' + kind + '?ids=' + some.join(','), { signal: AbortSignal.timeout(30000) });
          if (r.ok) {
            const found: Record<string, [number, boolean] | null> = await r.json();
            this.#known = { ...this.#known, ...Object.fromEntries(Object.entries(found).map(([id, v]) => [kind + '/' + id, v])) };
          } else if (r.status === 503) this.#off = true;
          else throw new Error();
        } catch { for (const id of some) this.#asked.delete(kind + '/' + id); }
      }
    }
  }
}
export const ages = new Ages();
