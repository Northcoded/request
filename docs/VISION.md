# Product vision and direction

Request combines the information-first discovery of IMDb, TMDB and Goodreads with a fast path from curiosity to playback. Movies, television and books are equally important. It is neither a Netflix clone nor a download manager.

## Experience priorities

- **Instant search:** fast unified search with stable results, cancellation of stale requests and no unexpected layout shifts.
- **Trailer-to-playback:** watch official trailers inside Request and immediately request or open the title.
- **Automatic source selection:** select suitable authorized sources automatically, with manual selection optional.
- **Direct playback handoff:** open the correct title in Jellyfin or Audiobookshelf; prioritize ready-to-play sources and verify library registration before claiming readiness.
- **Background acquisition:** persistent progress, cancel/retry and notifications without interrupting browsing.
- **Rich discovery:** detailed movie, series, season, episode, book and audiobook pages; actor, director, author and narrator pages; editions, reading order, adaptations, franchises and editorial collections.
- **Authentic artwork only:** TMDB posters, backdrops, logos and portraits for film/TV; genuine published covers for books and audiobooks. Never generate replacement artwork. Use neutral placeholders when missing.

## Visual stability and performance

Treat unexpected layout movement, flicker and unnecessary rerendering as release-blocking defects in core browsing flows. Reserve artwork dimensions, use matching skeletons, preserve scroll and focus, update progress in place, avoid rebuilding lists during polling, cache metadata and artwork, and lazy-load offscreen media. Prefer clean, information-rich layouts over oversized promotional banners or excessive animations.

## Trailers and ratings

- Use TMDB video metadata and supported YouTube embeds for official movie, series and season trailers, teasers and featurettes. Prefer official English trailers; load players on demand, never autoplay while browsing, preserve page position, and fall back to the source link when embedding is unavailable.
- Support legitimate publisher/provider audiobook narration samples when available.
- **OMDb ratings:** title pages show IMDb, Rotten Tomatoes critic and Metacritic scores where OMDb returns them, through the optional server-side `REQUEST_OMDB_API_KEY`. With `REQUEST_MDBLIST_API_KEY` they also show Letterboxd, and Rotten Tomatoes on series.
- **Ages:** the same key brings Common Sense Media's ages. Posters and title pages show them, and Movies and TV Shows can be narrowed to what suits the youngest one watching.
- **fanart.tv pictures:** title lettering TMDB doesn't have, a movie's real disc while it downloads, a background for each season and cut-out characters, through the optional `REQUEST_FANART_API_KEY`.
- Rotten Tomatoes audience scores and Certified Fresh designations require a separate authorized source; do not infer them from OMDb or critic scores. Book ratings may come from supported book metadata providers where available.
- Preserve rating source, scale and freshness; cache results, respect quotas and provider terms, tolerate unavailable providers, and never fabricate missing scores. Support rating-based discovery and filtering when coverage permits.

## Household library and playback

Use a context-sensitive primary action: Watch now, Listen now, Stream now, Request, or acquisition progress. Existing library items open directly; eligible cached sources can be acquired and registered automatically. Keep technical provider details out of the default family workflow. Support personal favourites, independent Keep Offline and Delete When Finished policies, and shared household access with personal history and preferences.

## Delivery priorities (roadmap, not claims of shipped functionality)

1. Fix visual instability and enforce authentic artwork throughout.
2. Improve unified search, source selection, acquisition progress and playback handoff.
3. Add integrated trailers and optional OMDb ratings enrichment.
4. Expand consistent media detail pages, people pages and cross-media relationships.
5. Add editorial discovery, rating filters and personalized household features.

## Product direction

- Discover and request films, television, audiobooks and music in one place.
- Integrate existing Sonarr, Radarr, Prowlarr, qBittorrent, Jellyfin, Audiobookshelf, Navidrome and Cratedigger where their APIs support it.
- Offer native audiobook edition matching, acquisition orchestration and verified Audiobookshelf import.
- Use Pocket ID for family authentication, local Ollama for optional AI, and Caddy for TLS.
- Ship as a rootless-friendly OCI container for Arcane/Podman on Bazzite.
