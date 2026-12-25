import type { At } from './titles';

/** What fanart.tv has for a title. Request fetches the pictures, the page never asks anyone else. */
export type Pictures = { disc: boolean; figure: boolean; seasons: number[] };
class Gallery {
  /** There is a key, so asking makes sense. */
  on = $state(false);
}
export const gallery = new Gallery();
export const galleryAt = (kind: string, tmdb: string): At<Pictures> => 'cinema/gallery/' + kind + '/' + tmdb;
export const pieceOf = (kind: string, tmdb: string, piece: string) => '/api/v1/' + galleryAt(kind, tmdb) + '/' + piece;
/** Loads a picture before it is shown, so it never appears in strips. */
export async function ready(src: string) {
  const img = new Image();
  img.referrerPolicy = 'no-referrer';
  img.src = src;
  await img.decode();
  return img;
}
