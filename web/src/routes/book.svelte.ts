import { untrack } from 'svelte';
import { loadSound, loadReaders, loadWorld, loadBookReview, type Mark, type Review, type Sound, type World, type Written } from './titles';

/** Everything known about the book on screen. Each part appears as soon as its source answers. */
export class Known {
  sound = $state.raw<Sound | null>(null);
  readers = $state.raw<Mark | null>(null);
  world = $state.raw<World>();
  review = $state.raw<Review | null>(null);
  loading = $state(false);
  constructor(of: () => (Written & { readers?: Mark | null }) | undefined) {
    const which = $derived.by(() => { const b = of(); return b?.title && b.author ? JSON.stringify([b.title, b.author, b.work ?? '']) : ''; });
    $effect(() => {
      const [title, author, work] = which ? JSON.parse(which) as string[] : [];
      this.sound = null; this.readers = untrack(of)?.readers ?? null; this.world = undefined; this.review = null; this.loading = !!title;
      if (!title) return;
      let current = true;
      const b = { title, author, work };
      const take = <T>(job: Promise<T>, put: (v: T) => void) => job.then(v => { if (current) put(v); }, () => {});
      // Turning quickly through the slides asks for nothing.
      const later = setTimeout(() => {
        void Promise.all([take(loadSound(b), v => this.sound = v), take(loadReaders(b), v => { if (v) this.readers = v; })])
          .then(() => { if (current) this.loading = false; });
        void take(loadWorld(b), v => this.world = v);
        void take(loadBookReview(b), v => this.review = v);
      }, 200);
      return () => { current = false; clearTimeout(later); };
    });
  }
  facts(author: string, year?: number | null, reader = '', minutes = 0) {
    const read = reader || (this.sound?.readers ?? []).slice(0, 2).join(' & ');
    const long = minutes || this.sound?.minutes || 0, hours = Math.floor(long / 60);
    return [author, read ? (read === author ? 'Read by the author' : 'Read by ' + read) : '', year ?? '',
      long ? (hours ? hours + (hours === 1 ? ' hour ' : ' hours ') : '') + (long % 60 && hours < 20 ? long % 60 + ' min' : '') : ''].map(x => String(x).trim());
  }
}
