import type { Folder } from "./Soulseek.svelte";

type Listing = { title: string; url: string; details?: string };
type Match = {
  title: string;
  key: string;
  rank: number;
  folder?: Folder;
  listing?: Listing;
};
const words = (s: string) =>
  s
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim();

export function friendlyTitle(value: string) {
  return (
    value
      .replace(/\.(mp3|m4a|m4b|flac|ogg|opus)$/i, "")
      .replace(
        /[[([][^\])]*(?:kbps|m4b|mp3|flac|audible studios|audiobook)[^\])]*[\])]/gi,
        " ",
      )
      .replace(/_/g, " ")
      .replace(/\s+/g, " ")
      .trim() || value
  );
}

// Keep different authors, translations and abridgements distinct. Never merge their files.
export function recordings(
  query: string,
  folders: Folder[],
  listings: Listing[],
) {
  const choices = new Map<string, Match>();
  const term = words(query);
  function add(
    raw: string,
    score: number,
    source: { folder?: Folder; listing?: Listing },
  ) {
    const title = friendlyTitle(raw);
    const key = words(title);
    if (!key) return;
    const rank = score + (key === term ? 20 : key.includes(term) ? 15 : 0);
    const prev = choices.get(key);
    if (!prev || rank > prev.rank)
      choices.set(key, { title, key, rank, ...source });
  }
  for (const f of folders) {
    if (!f.likely) continue;
    const single = f.files.length === 1 && /\.m4b$/i.test(f.files[0]);
    add(
      f.title,
      (single ? 12 : 0) +
        (f.free ? 4 : 0) +
        (/unabridged/i.test(f.title) ? 2 : 0),
      { folder: f },
    );
  }
  for (const l of listings) add(l.title, 0, { listing: l });
  return [...choices.values()].sort((a, b) => b.rank - a.rank);
}
