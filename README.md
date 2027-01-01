# Request

**Request** is a self-hosted, family-friendly media discovery, reference and acquisition platform for movies, television, books and audiobooks. Discover anything, request it, and enjoy it in Jellyfin or Audiobookshelf.

[Friday Night setup](docs/FRIDAY-NIGHT.md) covers TMDB movie and series discovery, the optional shared Jellyfin catalogue and browser watchlists.

Request has catalog discovery, a shared request queue and opt-in audiobook downloads. See [setup and limitations](docs/PIPELINE.md) before enabling transfers. See [Discovery setup](docs/DISCOVERY.md) for release comparison, author and series watches, M4B conversion and Ollama suggestions.

![Request Discover with the Dracula spotlight and Standard Ebooks covers](docs/discover.jpg)

[Arcane download setup](docs/AUDIOBOOKBAY.md) · [Cover credits](docs/COVERS.md)

## Movies through TorBox and Jellyfin

Off by default. Request finds a cached copy, adds it to TorBox and publishes it to Jellyfin, which streams it without downloading it first. See [TorBox transfers](docs/DEBRID.md) and [Jellyfin streaming](docs/JELLYFIN-STRM.md).

## Prowlarr search

[Prowlarr search](docs/PROWLARR.md) explains how movie releases are found, checked for fakes, ranked and replaced.

## Audiobooks through TorBox

[TorBox audiobooks](docs/TORBOX-AUDIOBOOKS.md) copies only audio files to the server and needs no torrent client.

[LibriVox](docs/LIBRIVOX.md) downloads free recordings of books that are out of copyright, by your own pick or when no other source has one.

## Usenet through TorBox

[Usenet](docs/USENET.md) adds movies and audiobooks that have no cached torrent, without a news server or download client.

## TV seasons and Done watching

[TV shows](docs/TV-SEASONS.md) can be requested by season or with **Get all seasons**. **Subscribe** includes earlier seasons by default, then follows new episodes. Home shows **Up next** and the TV tab has a release calendar. Choose **Get it when it’s finished** for a single season pack after the finale. **Done watching** clears a movie or season from Jellyfin and TorBox.

## Picture quality, Keep and missing titles

[Keeping titles](docs/KEEPING.md) covers choosing 4K, 1080p or 720p, holding on to a title for good, and what happens when TorBox deletes a file nobody has played for a month.

[Patience](docs/PATIENCE.md) covers copies TorBox has to download first, movies that aren't out yet, and never cutting off someone who is watching.

[Coming soon](docs/COMING-SOON.md) lists upcoming movies, shows and audiobooks, and gets them on the day. [The Internet Archive](docs/ARCHIVE.md) covers tapes, full films and saving them, and [Drive-in night](docs/DRIVE-IN.md) puts a newsreel, a cartoon and trailers in front of any film. [Commentary](docs/COMMENTARY.md) plays over the film, here or in Jellyfin. [What goes with a film](docs/ARCHIVE-FINDS.md) covers TV tapes, radio plays, reviews, games, scripts and rental previews.

## Notifications

[Notifications](docs/NOTIFICATIONS.md) tell a phone the moment a movie or season is ready, even with Request closed. They also say when something Request relies on has stopped working.

## Product vision

Request combines the information-first discovery of IMDb, TMDB and Goodreads with a fast path from curiosity to playback. Movies, television and books are equally important. It is neither a Netflix clone nor a download manager.

### Experience priorities

- **Instant search:** fast unified search with stable results, cancellation of stale requests and no unexpected layout shifts.
- **Trailer-to-playback:** watch official trailers inside Request and immediately request or open the title.
- **Automatic source selection:** select suitable authorized sources automatically, with manual selection optional.
- **Direct playback handoff:** open the correct title in Jellyfin or Audiobookshelf; prioritize ready-to-play sources and verify library registration before claiming readiness.
- **Background acquisition:** persistent progress, cancel/retry and notifications without interrupting browsing.
- **Rich discovery:** detailed movie, series, season, episode, book and audiobook pages; actor, director, author and narrator pages; editions, reading order, adaptations, franchises and editorial collections.
- **Authentic artwork only:** TMDB posters, backdrops, logos and portraits for film/TV; genuine published covers for books and audiobooks. Never generate replacement artwork. Use neutral placeholders when missing.

### Visual stability and performance

Treat unexpected layout movement, flicker and unnecessary rerendering as release-blocking defects in core browsing flows. Reserve artwork dimensions, use matching skeletons, preserve scroll and focus, update progress in place, avoid rebuilding lists during polling, cache metadata and artwork, and lazy-load offscreen media. Prefer clean, information-rich layouts over oversized promotional banners or excessive animations.

### Trailers and ratings

- Use TMDB video metadata and supported YouTube embeds for official movie, series and season trailers, teasers and featurettes. Prefer official English trailers; load players on demand, never autoplay while browsing, preserve page position, and fall back to the source link when embedding is unavailable.
- Support legitimate publisher/provider audiobook narration samples when available.
- **OMDb ratings:** title pages show IMDb, Rotten Tomatoes critic and Metacritic scores where OMDb returns them, through the optional server-side `REQUEST_OMDB_API_KEY`. With `REQUEST_MDBLIST_API_KEY` they also show Letterboxd, and Rotten Tomatoes on series.
- **Ages:** the same key brings Common Sense Media's ages. Posters and title pages show them, and Movies and TV Shows can be narrowed to what suits the youngest one watching.
- **fanart.tv pictures:** title lettering TMDB doesn't have, a movie's real disc while it downloads, a background for each season and cut-out characters, through the optional `REQUEST_FANART_API_KEY`.
- Rotten Tomatoes audience scores and Certified Fresh designations require a separate authorized source; do not infer them from OMDb or critic scores. Book ratings may come from supported book metadata providers where available.
- Preserve rating source, scale and freshness; cache results, respect quotas and provider terms, tolerate unavailable providers, and never fabricate missing scores. Support rating-based discovery and filtering when coverage permits.

### Household library and playback

Use a context-sensitive primary action: Watch now, Listen now, Stream now, Request, or acquisition progress. Existing library items open directly; eligible cached sources can be acquired and registered automatically. Keep technical provider details out of the default family workflow. Support personal favourites, independent Keep Offline and Delete When Finished policies, and shared household access with personal history and preferences.

### Delivery priorities (roadmap, not claims of shipped functionality)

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

## Read first

- [AGENTS.md](AGENTS.md) — mandatory instructions for Codex
- [docs/PRODUCT.md](docs/PRODUCT.md) — scope and acceptance criteria
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — boundaries and integration design
- [docs/DESIGN.md](docs/DESIGN.md) — editorial visual direction
- [docs/PROVIDERS.md](docs/PROVIDERS.md) — providers and metadata strategy
- [docs/SECURITY.md](docs/SECURITY.md) — trust boundaries and safe acquisition
- [docs/DATABASE.md](docs/DATABASE.md) — proposed entities and job semantics
- [docs/ROADMAP.md](docs/ROADMAP.md) — milestones and definition of done
- [docs/DEPLOYMENT.md](docs/DEPLOYMENT.md) — intended Arcane/Podman deployment

## Architecture proposal

Rust (Axum/Tokio/SQLx/SQLite) backend, Svelte 5 + SvelteKit + TypeScript frontend, typed OpenAPI contracts, SQLite WAL, server-sent events and a single production web/API container. Avoid separate Redis, PostgreSQL, Kubernetes or external AI dependencies in v0.1.

**Important:** Existing applications must not be modified or replaced during early development. Keep Jellyseerr operational until full feature parity is proven. Integrations and provider access/terms require verification before implementation.

[Offline backup setup and loan expiry](docs/OFFLINE.md)
