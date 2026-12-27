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

## Household preferences

Choose **Don’t show again** on a movie, show or book to hide it from discovery across devices. Settings → Hidden titles restores it. Other devices refresh when the page opens or becomes visible. Deliberate searches, saved lists and download management remain accessible. Hiding leaves files, requests and subscriptions untouched.

The hidden list shares the household database. Migration 0031 stores a display label and a media-specific key. Video prefers TMDB IDs, then IMDb or the local ID. Books use normalized title and author. Different identifiers, alternate titles or inconsistent author credits can require another hide. A provider outage does not prevent browsing.

## Mixes and connections

Build a mix intersects up to four genres with release year or decade, runtime and an optional TMDB rating and vote window. One page per supported video format supplements loaded local matches. TV genres differ from movie genres. Local items must have the selected metadata. The time limit applies to a movie, an episode or a complete audiobook. Connected surprises sample other moods sharing a visible title.

Open a title and follow a crew credit, a credited novelist, a decade or a TMDB keyword. Only the selected path loads results. Keyword coverage varies by title. A novel credit can lead to books by that author even when the screen title has changed.

## Reliability checks

The detail transition waits up to 180 ms for metadata and artwork in parallel. The browser shares five recent image decode jobs. The primary episode action and tracked movie action check recognizable Jellyfin IDs with a small range request. Positive results last 90 seconds. An inconclusive answer leaves a direct handoff and a retry. A successful range check cannot guarantee full playback. Existing stream recovery and scheduled repair handle lost copies. A failed UI check alone never triggers replacement.

5. On a phone, combine Horror and Comedy in the 1980s under 100 minutes. Open a match, follow a connection, then hide it. Reload and verify it is absent from discovery. Restore it in Settings.
6. Repeat for a show and a book, including one with a movie of the same name. Verify that direct search still works and no subscription changes.
7. Simulate a failed range request and retry after restoring the provider. Verify that the verified episode action returns.
