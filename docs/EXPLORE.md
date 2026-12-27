# Explore

Open the compass or visit `/explore`. Select multiple formats to show their union. Choose a mood to see other shelves sharing a title, or select Surprise me. Video Store shares the movie selections and staff notes.

## Data

- The 12 mood shelves combine curated TMDB IDs, the audiobook catalogue and keyword matches in the loaded library. Artwork comes from the existing title service.
- The imported category directory contains 3,638 numeric references supplied by the user. Codes are lookup labels. Local matches use metadata, keywords, dates and genres, so coverage varies. Age bands require Common Sense Media data. Actor and director queries use exact TMDB name matches and up to 240 credits. The directory makes no calls to Netflix.
- [JahsiasWhite’s catalogue](https://github.com/JahsiasWhite/mdblist-movie-tv-lists) supplies the public list references in `src/curated.json`. The existing server-side `REQUEST_MDBLIST_API_KEY` enables list contents. Only a selected list is fetched, up to 80 items with explicit TMDB IDs, cached for a day with a seven-day maximum. List owners may change or retire lists. Open the source from List credits.
- The local catalogue works without MDBList. Playback markers require Audiobookshelf progress or Jellyfin user data. Paused household playback takes precedence over a finished copy. Missing history leaves a title unmarked. The playback history lookup is time-limited and skipped during library indexing and search.

## Acceptance

1. Open Explore at phone width and select Space is a terrible workplace. Combine audiobooks with movies. Follow Alien to the connected shelf.
2. Search 7687 and verify Film Noir appears. Select an MDBList category and check that only that list is requested. Remove the key and verify local shelves remain usable.
3. Open a show with a future episode and a partially played episode. Confirm the air date, countdown and playback marker. Check a finished audiobook and a paused movie on their shelves.
4. Open Video Store and inspect the case spines, staff notes and themed shelves. Open a film and confirm the playback controls follow the genres.
