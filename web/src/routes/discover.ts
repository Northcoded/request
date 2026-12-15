export const genres = ["Horror", "Fantasy", "Science fiction", "Mystery", "Romance", "History", "Biography", "Thriller"];
export const collections = ["Under five hours", "Weekend listens", "Long journeys", "Next in a series"];

const spelling = (s: string) => s.toLowerCase().replace(/\bsci[ -]?fi\b/g, "science fiction")
  .replace(/\b(scary|spooky)\b/g, "horror").replace(/\bmysteries\b/g, "mystery")
  .replace(/\bthrillers\b/g, "thriller").replace(/\bbiographies\b/g, "biography");

export function intent(input: string) {
  const text = spelling(input.trim());
  const length = text.match(/\b(under|less than|over|more than)\s+(\d+(?:\.\d+)?)\s*(hours?|hrs?|h|minutes?|mins?)\b/);
  const narrator = text.match(/\b(?:read|narrated) by (.+?)(?= (?:under|over|less than|more than) |$)/);
  const genre = genres.map(g=>g.toLowerCase()).find(g=>new RegExp("\\b"+g+"\\b").test(text));
  // Leave literal titles such as "A Brief History of Time" to ordinary search.
  if (!length && !narrator && !(genre && (/\b(?:audiobooks?|books?|novels?|recommend|suggest|find)\b/.test(text) || text === genre))) return;
  const remainder = text.replace(length?.[0] ?? "", "").replace(narrator?.[0] ?? "", "")
    .replace(genre ?? "", "").replace(/^(?:recommend|suggest|find|show|give)\s+(?:me\s+)?/, "")
    .replace(/\b(?:audiobooks?|books?|novels?)\b/g," ").replace(/\s+/g," ").trim()
    .replace(/^(?:a|an|some|by|from)(?: |$)/,"").trim();
  const seconds = length ? Number(length[2]) * (length[3].startsWith("m") ? 60 : 3600) : 0;
  return {genre, term: remainder, narrator: narrator?.[1]?.trim(), seconds,
    under: length?.[1] === "under" || length?.[1] === "less than"};
}

export function inDuration(seconds: number, filter: NonNullable<ReturnType<typeof intent>>) {
  return !filter.seconds || (seconds > 0 && (filter.under ? seconds < filter.seconds : seconds > filter.seconds));
}

export function matchesGenre(tags: string, genre: string) {
  return spelling(tags).includes(genre.toLowerCase());
}

export function seriesInfo(label: string) {
  const match = label.match(/^(.+?)\s*(?:·\s*Book\s+|#|,?\s+Book\s+)(\d+(?:\.\d+)?)$/i);
  return {name:match?.[1]?.trim() ?? label, position:match ? Number(match[2]) : undefined};
}
