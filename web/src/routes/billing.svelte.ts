import { gallery, galleryAt, pieceOf, ready, type Pictures } from './gallery.svelte';
import { follow, infoAt, scoresAt, type Info, type Scores } from './titles';

/** What a banner says about its title: who made it, when, and how good it is. Each part shows as soon as it is known. */
export class Billing {
  info = $state.raw<Info>();
  scores = $state.raw<Scores>();
  /** The scores are in, or nobody has any. */
  rated = $state(false);
  constructor(of: () => string) {
    const which = $derived(of());
    $effect(() => {
      const [kind, tmdb] = which.split('/'), stops: (() => void)[] = [], done = () => { this.rated = true; };
      this.info = undefined; this.scores = undefined; this.rated = !tmdb;
      if (!tmdb) return;
      let begun = false;
      stops.push(follow(infoAt({ kind, tmdb }), found => {
        this.info = found;
        if (begun) return;
        begun = true;
        if (!found.imdb) return done();
        stops.push(follow(scoresAt(found.imdb), scores => { this.scores = scores; done(); }, done));
      }, done));
      return () => { for (const stop of stops) stop(); };
    });
  }
}

/** A show's own pictures: one for each season, and a character who steps in front of them. */
export class Cast {
  pictures = $state.raw<Pictures>();
  /** Set once it is loaded, so it never appears in strips. */
  figure = $state('');
  constructor(of: () => string) {
    const which = $derived(gallery.on ? of() : '');
    $effect(() => {
      const show = which;
      this.pictures = undefined; this.figure = '';
      if (!show) return;
      let live = true;
      const stop = follow(galleryAt('tv', show), found => {
        this.pictures = found;
        const src = found.figure ? pieceOf('tv', show, 'figure') : '';
        if (!src) this.figure = '';
        else void ready(src).then(() => { if (live) this.figure = src; }, () => {});
      });
      return () => { live = false; stop(); };
    });
  }
}
