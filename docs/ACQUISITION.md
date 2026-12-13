# Acquisition engine
> For the current opt-in audiobook worker, see [Pipeline setup](PIPELINE.md). The broader provider roadmap below remains proposed.

Approved roadmap; not implemented by this document.

## Provider families
- Public-domain and openly licensed: LibriVox, Internet Archive, Loyal Books, Project Gutenberg, Lit2Go, Storynory, author/publisher direct releases, audiobook podcast RSS.
- Purchased and personal imports: Libro.fm, Humble Bundle, local folders, SMB, WebDAV, SFTP, OPDS where downloads are authorized.
- Configurable authorized indexers and clients: Prowlarr, Torznab, Newznab, Jackett, qBittorrent, slskd, SABnzbd, NZBGet.
- Optional transfer adapters: native HTTP, aria2, JDownloader 2.
- Music: Cratedigger integration.
- Community declarative JSON providers and RSS monitoring. No arbitrary executable plugins by default.

Validate API availability, licensing, authentication and provider terms before enabling each adapter. No DRM bypass.

## Shared contract
Provider capabilities: search, resolve, acquire, progress, cancel, health check. Separate metadata identity from downloadable edition and transfer job. Support manual selection and deterministic automatic ranking by narrator, language, edition, completeness, duration, format, quality and source reliability. Missing data must not be fabricated.

## Durable lifecycle
Requested -> searching -> awaiting selection -> queued -> transferring -> verifying -> importing -> completed. Explicit failed, cancelled and retry states. SQLite persistence, idempotency, bounded concurrency, retry backoff, SSE progress, restart recovery and audit history.

## Security and import
Authenticate users and enforce roles before enabling acquisition. Restrict network targets, validate redirects and credentials, enforce download size limits and safe archive extraction, isolate staging, reject traversal and symlinks, verify media using FFprobe, atomically import into configured library roots. Refresh Audiobookshelf and reconcile library identity. Never expose provider credentials to browser clients.

## Implementation order
1. Provider contracts, persistent job schema, integration settings and authentication.
2. LibriVox authorized public-domain download, verification and Audiobookshelf import.
3. Local/purchased imports and native HTTP.
4. Additional open catalogs, RSS and OPDS.
5. Configured indexer and external transfer adapters.
6. Declarative community providers, source ranking and activity centre.
7. Cratedigger, Radarr and Sonarr integration.

Each adapter requires fixtures, failure tests and a live integration check before being advertised as working.
