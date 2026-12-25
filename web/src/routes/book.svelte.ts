import { untrack } from 'svelte';
import { bookReviewAt, follow, readersAt, soundAt, worldAt, type Mark, type Review, type Sound, type World, type Written } from './titles';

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
      const b = { title, author, work }, stops: (() => void)[] = [];
      // Turning quickly through the slides asks for nothing.
      const later = setTimeout(() => {
        const open = new Set(['sound', 'readers']);
        const done = (part: string) => { open.delete(part); if (!open.size) this.loading = false; };
        stops.push(
          follow(soundAt(b), v => { this.sound = v; done('sound'); }, () => done('sound')),
          follow(readersAt(b), v => { if (v) this.readers = v; done('readers'); }, () => done('readers')),
          follow(worldAt(b), v => this.world = v),
          follow(bookReviewAt(b), v => this.review = v));
      }, 200);
      return () => { clearTimeout(later); for (const stop of stops) stop(); };
    });
  }
  facts(author: string, year?: number | null, reader = '', minutes = 0) {
    const read = reader || (this.sound?.readers ?? []).slice(0, 2).join(' & ');
    const long = minutes || this.sound?.minutes || 0, hours = Math.floor(long / 60);
    return [author, read ? (read === author ? 'Read by the author' : 'Read by ' + read) : '', year ?? '',
      long ? (hours ? hours + (hours === 1 ? ' hour ' : ' hours ') : '') + (long % 60 && hours < 20 ? long % 60 + ' min' : '') : ''].map(x => String(x).trim());
  }
}
