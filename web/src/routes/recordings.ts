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

export function bookQuery(input: string) {
  const text = input.trim().replace(/^find\s+(?:me\s+)?/i, "");
  const by = text.match(/^(.+?)\s+by\s+(.+)$/i);
  return { title: by?.[1] ?? text, author: by?.[2] ?? "" };
}
export function rankBooks<
  T extends { title: string; author_name: string[]; cover_i?: number | null },
>(input: string, items: T[]) {
  const { title, author } = bookQuery(input);
  const score = (b: T) =>
    Number(words(title) === words(b.title)) * 10 + Number(!!b.cover_i);
  const seen = new Set<string>();
  return items
    .filter(
      (b) => !author || b.author_name.some((a) => words(a) === words(author)),
    )
    .sort((a, b) => score(b) - score(a))
    .filter((b) => {
      const key = words(b.title) + "|" + words(b.author_name.join(" "));
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    });
}
