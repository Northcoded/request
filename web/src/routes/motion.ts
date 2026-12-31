
import { cachedArt } from './shelfWindow';
import { tick } from 'svelte';

/** How a change of screen should feel: into a title, back out of it, or along the menu. */
export type Move = 'in' | 'out' | 'next' | 'prev' | 'rise';
type Target = () => HTMLElement | null | undefined;
type Transition = { ready: Promise<void>; finished: Promise<void>; updateCallbackDone: Promise<void>; skipTransition: () => void };

const tabs = ['Home', 'Movies', 'TV Shows', 'Audiobooks', 'Video Store', 'For you', 'Explore'];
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
  const words = el.matches('.fnstage') ? el.parentElement?.querySelector<HTMLElement>('.fncopy') : null;
  if (words) {
    words.style.viewTransitionName = 'words';
    named.push(words);
  }
}

/**
 * Browsers ignore taps on anything that is still moving, and report them on the page itself.
 * So a tap ends the movement at once and is passed on to what the person meant.
 */
let moving: Transition | undefined, caught = false, listening = false;
function catchTaps() {
  if (listening) return;
  listening = true;
  const page = document.documentElement;
  addEventListener('pointerdown', (e) => {
    caught = !!moving && e.target === page;
    if (caught) moving?.skipTransition();
  }, true);
  addEventListener('click', (e) => {
    if (!e.isTrusted || e.target !== page || !(caught || moving)) return;
    caught = false;
    moving?.skipTransition();
    const { clientX, clientY } = e;
    requestAnimationFrame(() => {
      const meant = document.elementFromPoint(clientX, clientY)?.closest<HTMLElement>('button,a,input,select,textarea,label,summary');
      if (meant?.matches('input,select,textarea')) meant.focus();
      meant?.click();
    });
  }, true);
}

/** Changes the screen, animated where the browser can and the person hasn't asked for less motion. */
export async function scene(move: Move, change: () => void, from?: Target, to?: Target, plain = false) {
  const doc = document as Document & { startViewTransition?: (update: () => Promise<void>) => Transition };
  if (plain || innerWidth <= 680 || move === 'out' || !doc.startViewTransition || document.hidden || matchMedia('(prefers-reduced-motion:reduce)').matches) {
    change();
    await tick();
    if(move==='out')to?.();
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
  moving = going;
  catchTaps();
  // A newer change cuts this one short. That is not an error.
  going.ready.catch(() => {});
  void going.finished.catch(() => {}).then(() => {
    if (mine !== turn) return;
    moving = undefined;
    unname();
    delete root.dataset.move;
  });
  await going.updateCallbackDone;
}

/** Waits a moment for a picture, so it is there when the screen changes. */
const decoded = new Map<string, Promise<HTMLImageElement | undefined>>();
export async function picture(src: string | undefined, anonymous: boolean, wait = 180) {
  if (!src) return undefined;
  const key = anonymous + ':' + src;
  let loaded = decoded.get(key);
  if (!loaded) {
    const img = new Image();
    if (anonymous) img.crossOrigin = 'anonymous';
    img.referrerPolicy = 'no-referrer';
    if (!wait) img.fetchPriority = 'low';
    img.src = src;
    loaded = img.decode().then(() => img, () => {
      if (decoded.get(key) === loaded) decoded.delete(key);
      return undefined;
    });
    if (decoded.size >= 5) decoded.delete(decoded.keys().next().value!);
    decoded.set(key, loaded);
  }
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

/** TMDB's 1280-pixel picture shows first. Where the screen has room for more, the full one replaces it once loaded. */
export function sharpen(img: HTMLImageElement, src: string | undefined) {
  let current = 0;
  const improve = async (from: string | undefined) => {
    const mine = ++current;
    if (!from?.startsWith('https://image.tmdb.org/t/p/w1280/')) return;
    const saving = (navigator as Navigator & { connection?: { saveData?: boolean } }).connection?.saveData;
    const box = img.getBoundingClientRect();
    // The picture fills the box, so its height can ask for more pixels than its width does.
    const wide = Math.max(box.width, box.height * 16 / 9) * devicePixelRatio;
    if (saving || innerWidth < 700 || wide < 1350) return;
    const full = new Image();
    if (img.crossOrigin) full.crossOrigin = img.crossOrigin;
    full.referrerPolicy = 'no-referrer';
    full.src = (cachedArt(from)??from).replace('/w1280/', '/original/');
    try {
      await full.decode();
    } catch {
      return;
    }
    if (mine === current && img.isConnected) img.src = full.src;
  };
  void improve(src);
  return { update: (next: string | undefined) => { if (next !== src) void improve(src = next); }, destroy: () => void current++ };
}

/**
 * Loads a row's pictures two screens ahead in both directions, so sliding it never shows empty tiles.
 * Browsers only look ahead down the page, not along a row.
 */
export function ahead(row: HTMLElement) {
  const near = new IntersectionObserver((seen) => {
    for (const { isIntersecting, target } of seen) {
      if (!isIntersecting) continue;
      near.unobserve(target);
      for (const img of target.querySelectorAll('img')) img.loading = 'eager';
    }
  }, { root: row, rootMargin: '0px 200%' });
  // A row that shows everything it has needs no arrows.
  const fit = () => row.parentElement?.classList.toggle('still', row.scrollWidth <= row.clientWidth + 4);
  const sized = new ResizeObserver(fit);
  sized.observe(row);
  const watchTiles = () => { fit(); for (const tile of row.children) near.observe(tile); };
  const added = new MutationObserver(watchTiles);
  // Nothing is fetched for a row until it is close to the screen itself.
  const page = new IntersectionObserver(([seen]) => {
    if (!seen.isIntersecting) return;
    page.disconnect();
    watchTiles();
    added.observe(row, { childList: true });
  }, { rootMargin: '400px 0px' });
  page.observe(row);
  return { destroy: () => { page.disconnect(); near.disconnect(); added.disconnect(); sized.disconnect(); } };
}
