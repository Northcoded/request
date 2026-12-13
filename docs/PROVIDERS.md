# Provider catalog and adapter contracts

This file proposes integrations, not verified availability or permission to scrape. Before enabling a provider check current API docs, auth, quota, attribution, caching and commercial/non-commercial rights.

## Catalog metadata
- Movies/TV: TMDB primary; optional Fanart.tv artwork, TVmaze episode data, other rating APIs only with explicit allowed access.
- Books/audiobooks: Open Library works/editions/ISBN, Audnexus candidate for audiobook metadata, LibriVox catalog and public-domain downloads, Google Books optional fallback, Hardcover optional under validated terms.
- Music: MusicBrainz canonical IDs, Cover Art Archive and existing Cratedigger metadata services; optional TheAudioDB, ListenBrainz, Last.fm/Discogs according to terms.
- Person/relationship enrichment: Wikidata with canonical IDs. Never join solely on a text string if stable identifiers exist.
- AI: Ollama optional, bounded prompts, no auto-executed downloads.

## Existing local integrations
- Radarr for films, Sonarr for series, Prowlarr for permitted indexer queries, qBittorrent for configured torrents.
- Jellyfin for owned video library availability and playback deep links.
- Audiobookshelf for owned audiobook library, scan and playback links.
- Navidrome for music availability and deep links.
- Cratedigger for music Radar/discovery and possibly requests; first audit actual service routes and implement a versioned authenticated API on Cratedigger in a separate reviewed PR if needed.
- slskd for explicitly authorized file acquisition.
- Usenet requires configured indexer **and** compatible download client such as SABnzbd or NZBGet; Cratedigger has code for both but a mounted /usenet directory does not establish an installed Usenet client.
- Direct HTTP should only accept administrator-configured permitted hosts or verified owned download URLs, validate redirects, file size, path and content.

## Generic provider lifecycle
discover(query), get_details(canonical_id), check_library(id), list_candidates(edition), submit(candidate), poll(job), finalize(job), health(). Providers declare capabilities; unsupported operations return typed errors rather than placeholders.

## Reliability
Time limits, bounded concurrency, budgets, backoff with jitter, stale-cache fallback, circuit breaker where necessary, observable last-success/last-error. Resolve multiple provider IDs using crosswalk tables; retain source/raw IDs and timestamp per field. Cache metadata, images and misses according to each provider policy. Prefer responsive art variants rather than a single 250px image.

## Quality ranking (audiobooks)
Hard constraints are applied before ranking. Default soft weights proposed: edition/narrator 30%, completeness 25%, audio 20%, chapters/metadata 15%, source confidence 10%. Weights are configurable, quality metadata is uncertain until verified with FFprobe. Never guarantee a result is unabridged based on filename alone.

## Permissions
Only approved/authorized sources and user-owned media. Avoid bypassing DRM, unauthorized scraping or exposing provider tokens to browsers. Record source, policy basis, license/attribution and import evidence.
