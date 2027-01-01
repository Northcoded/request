# Product specification

## Vision
**Request** is a household's single place to discover media, check whether it already exists, and request it. It is **not** a media server, indexer, torrent client or replacement for existing specialized download services. It orchestrates them and aims to provide its own playback interface over existing media servers, with deep links as a fallback. See [Playback and Behind the Scene](PLAYBACK.md).

## Audience / roles
- Owner/admin: configure integrations, credentials, source policies, acquisition settings, quality profiles, approvals, jobs, and imports.
- Family member: search, browse, request media, see personal requests, navigate to their library.
- Restricted family member: admin-controlled catalog and request permissions, no provider credentials or direct source interaction.
- Profiles and per-user suggestions should remain independent.

## Content
- Film: search, rich detail, cast, artwork, availability in Jellyfin, request into Radarr, progress.
- Television: series/season/episode details, existing Sonarr/Jellyfin availability, season or series request with explicit quality settings.
- Audiobooks: title, author, series position, narrator, unabridged/abridged, language, duration, edition, ISBN/other identifiers, availability in Audiobookshelf, acquisition and verified import. Prefer M4B when equivalent, preserve source audio by default.
- Music: rich artist/album/release info, library links via Navidrome, optional requests and discovery through Cratedigger after adapter verification.

## Unified flows
Discovery -> details -> existing-library lookup -> select scope/edition -> request/approval -> source lookup and ranking -> acquisition -> verify -> import -> library scan -> available -> listen/watch link.

A request is durable and idempotent per user/media/scope/edition; repeated requests should attach to the existing request. Download statuses are distinct from request statuses.

## Audiobook source policy
Each source is optional. Integrate only sources and content the user is authorized to access; support LibriVox public domain and purchased/user-supplied direct files. No DRM circumvention or access-control bypass. For torrent, Usenet and slskd adapters, integrate configured clients and only submit user-authorized sources.

## Quality selection
Hard filters: wrong language, wrong title/edition, incomplete contents, abridged mismatch, missing chapters where essential, invalid audio. Soft signals: narrator match, edition match, completeness, audio format/bitrate, chapter fidelity, metadata quality, source confidence. Show reasons and confidence, allow admin override. Never pretend an unverified search hit matches.

## Product invariants
- Existing Jellyseerr stays operational during development; replacement happens only after explicit parity checklist and household acceptance.
- No fake progress or fabricated availability.
- A provider outage must not prevent browsing cached records or using healthy providers.
- AI is optional and must not make final acquisition decisions.
- No destructive library overwrites from an unverified import.
- No public-facing configuration page or credential leakage.
- Must be practical on desktop, tablet, and mobile.

## v0.1 acceptance
1. App boots in one container with persistent SQLite and served frontend.
2. Admin can securely configure and test at least Audiobookshelf and one metadata provider.
3. Household OIDC sign-in works through configured Pocket ID, with separate admin/family permissions.
4. Search books/audiobooks, show artwork, editions, narrators and existing Audiobookshelf matches with clear confidence.
5. A request can be created, tracked and deduplicated without requiring acquisition to be enabled.
6. If acquisition is enabled, implement one fully tested authorized source-to-import workflow; other adapters are clearly disabled until verified.
7. Excellent responsive loading, error, accessible focus and reduced-motion states.
8. Tests, deployment guide and backup/restore procedure exist.
