import { tick } from 'svelte';

/** How a change of screen should feel: into a title, back out of it, or along the menu. */
export type Move = 'in' | 'out' | 'next' | 'prev' | 'rise';
type Target = () => HTMLElement | null | undefined;
type Transition = { ready: Promise<void>; finished: Promise<void>; updateCallbackDone: Promise<void> };

const tabs = ['Home', 'Movies', 'TV Shows', 'Audiobooks', 'Video Store'];
export function along(from: string, to: string): Move {
  const a = tabs.indexOf(from), b = tabs.indexOf(to);
  return a < 0 || b < 0 || a === b ? 'rise' : b > a ? 'next' : 'prev';
}

let turn = 0;
let named: HTMLElement[] = [];
function unname() {
  for (const el of named) el.style.viewTransitionName = '';
  named = [];
}
/** The picture that travels between two screens. In a title's banner, the words stay in front of it. */
function name(el: HTMLElement | null | undefined) {
  if (!el) return;
  const box = el.getBoundingClientRect();
  if (!box.width || box.bottom < 0 || box.top > innerHeight || box.right < 0 || box.left > innerWidth) return;
  el.style.viewTransitionName = 'feature';
  named.push(el);
  const words = el.matches('.fnscene') ? el.parentElement?.querySelector<HTMLElement>('.fncopy') : null;
  if (words) {
    words.style.viewTransitionName = 'words';
    named.push(words);
  }
}

/** Changes the screen, animated where the browser can and the person hasn't asked for less motion. */
export async function scene(move: Move, change: () => void, from?: Target, to?: Target, plain = false) {
  const doc = document as Document & { startViewTransition?: (update: () => Promise<void>) => Transition };
  if (plain || !doc.startViewTransition || document.hidden || matchMedia('(prefers-reduced-motion:reduce)').matches) {
    change();
    await tick();
    return;
  }
  const mine = ++turn, root = document.documentElement;
  unname();
  root.dataset.move = move;
  name(from?.());
  const going = doc.startViewTransition(async () => {
    unname();
    change();
    await tick();
    name(to?.());
  });
  // A newer change cuts this one short. That is not an error.
  going.ready.catch(() => {});
  void going.finished.catch(() => {}).then(() => {
    if (mine !== turn) return;
    unname();
    delete root.dataset.move;
  });
  await going.updateCallbackDone;
}

/** Waits a moment for a picture, so it is there when the screen changes. */
export async function picture(src: string | undefined, anonymous: boolean, wait = 180) {
  if (!src) return undefined;
  const img = new Image();
  if (anonymous) img.crossOrigin = 'anonymous';
  img.referrerPolicy = 'no-referrer';
  img.src = src;
  const loaded = img.decode().then(() => img, () => undefined);
  return Promise.race([loaded, new Promise<undefined>((r) => setTimeout(() => r(undefined), wait))]);
}

/** A picture that isn't loaded yet fades in when it is. */
export function arrive(img: HTMLImageElement) {
  if (img.complete) return;
  img.classList.add('coming');
  const show = () => img.classList.remove('coming');
  img.addEventListener('load', show, { once: true });
  img.addEventListener('error', show, { once: true });
}
