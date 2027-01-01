# Data model proposal (SQLite)

Design transactions and migrations before feature code. Use UTC epoch timestamps or ISO consistently, foreign keys ON, WAL mode and busy timeout. Define unique and foreign-key constraints and indexes; schema below is a conceptual contract, **not** migration SQL.

## Identity
users(id, oidc_sub UNIQUE, display_name, created_at, last_seen_at)
profiles(id, user_id, name, role, content_policy, settings_json)
sessions(id_hash, user_id, expires_at, revoked_at)
integration_connections(id, kind, label, base_url, encrypted_secret_ref, enabled, last_test_at, health_json)
integration_capabilities(connection_id, capability, verified_at)

## Media
media_items(id, media_kind, canonical_title, original_language, release_year, metadata_json, updated_at)
external_ids(media_id, provider, provider_id, UNIQUE(provider,provider_id))
media_edition(id, media_id, edition_type, language, narrator_json, abridged, duration_seconds, isbn, series_position, metadata_json)
media_relationships(from_media_id, to_media_id, relation, source)
metadata_fields(media_id, field_name, source, source_id, value_json, fetched_at, expires_at)
artwork(id, media_id, role, source, remote_id, cache_key, width, height, attribution_json, policy_json)

## Why there is a second file
Everything above lives in `request.db`. What other services say about titles lives beside it in `known.db`: details from TMDB, scores, ages, awards, shelves, and the first pages of Jellyfin's library. It is one table of answers with a time after which each is asked for again and a time after which it is gone.

It is a separate file on purpose. Its contents can all be asked for again, so it needs no backup and no migrations, and it would make every copy of `request.db` many times larger. When its layout changes, or when the file is damaged, Request starts it over. It may be deleted whenever Request is stopped. It never holds a key, and it isn't the place for anything that people chose or requested.

- An answer past its time is still shown. Request asks again behind it, marks it with the header `x-old`, and the page asks once more with `x-newest` to pick up what changed.
- Old films and finished series last a month. Films still in the cinema and series on the air last six hours. An answer kept by an older version of Request counts as past its time.
- Providers set the limits: TMDB six months, MDBList a week, the Guardian a day.

## Request and orchestration
requests(id, profile_id, media_id, edition_id NULL, requested_scope_json, state, created_at, updated_at, UNIQUE / dedupe key determined by policy)
request_approvals(request_id, reviewer_id, state, note, created_at)
jobs(id, request_id, provider_id, kind, state, idempotency_key UNIQUE, attempt, next_run_at, created_at, updated_at)
job_events(id, job_id, sequence, timestamp, stage, details_json)
acquisition_candidates(id, job_id, source_kind, title, source_ref, confidence, evaluation_json, discovered_at)
transfers(id, job_id, remote_transfer_id, status, bytes_total, bytes_done, updated_at)
import_records(id, job_id UNIQUE, source_path, destination_path, sha256, verified_at, library_scan_id)
library_items(id, integration_id, media_id, edition_id, provider_item_id, library_path, last_seen_at, UNIQUE(integration_id,provider_item_id))
audit_events(id, actor_user_id, action, target, details_redacted_json, created_at)
outbox_events(id, topic, payload_json, created_at, delivered_at)

## Invariants
- Canonical media may have many external IDs; edition identity distinct from work identity.
- Never store user file bytes or API credentials in metadata JSON.
- Requests deduplicate across a configured scope; a family member requesting an already queued same edition does not duplicate download.
- State changes and corresponding job_events/outbox_events commit in one transaction.
- Orphaned/running jobs recover after process restart with leases and retries.
- Cache records retain source, confidence, freshness and licensing restrictions.
- Define data retention and foreign-key ON DELETE behavior before shipping.

## Local catalogue and recovery

Request stores public movie, TV and Open Library cards in the rebuildable
`known.db`. The `media` table uses provider and media type identifiers.
Triggers maintain a SQLite FTS5 index on title, author and available cast and
crew names, original movie titles and the first credited production studio. On startup a background task reads cached details and shelves
in batches of 64. Discovery and background-enriched cards have a 180-day lifetime. A detail
refresh keeps the later of the existing card expiry and its source expiry. Periodic cleanup retains at most 50,000 current rows.

`GET /api/v1/cinema/search?q=...` matches accent-insensitive word prefixes.
It treats input as words, with no user-supplied FTS syntax. Search combines
local hits with live matches. A catalogue hit alone never establishes that
a title is ready to play.

The catalogue worker uses the enrichment table in `known.db` to remember
attempts across restarts. Each pass tries up to 12 titles in 120 seconds,
including up to three recently rated movies. Failed lookups for incomplete
cards wait a day. Detailed cards are eligible again after 30 days. Updates
use canonical TMDB movie IDs, preserve populated fields when incoming
metadata is empty and allow full detail records to correct the search index.
Movies sharing a title retain distinct provider IDs.

At startup the video poller revisits existing follows and recovers interrupted
working requests with an existing title or used choice. Recovery only polls.
It leaves failed requests and the separate lost-source queue alone and
does not replay a quality change or request another release.

## Migration 0033

The household database stores up to 10,000 recent discovery keys shared
across devices. Impressions expire after 90 days and refresh at most once
an hour. The first known linked 4K date is keyed by media kind and TMDB ID.
The separate rebuildable catalogue retains the earliest observed home date
for movie cards. Playback samples store the transfer, file, indexer name,
result and check time for up to 90 days. No stream links are stored here.

Settings shows linked titles, failed checks, repairs, lost sources and
outstanding episode gaps from `GET /api/v1/cinema/playback-health`.
Refresh reads the latest records. The catalogue worker probes up to three
available files per pass, oldest first, skipping files checked within a
day. A failed check alone cannot trigger deletion or a new request.
Ranking groups files by transfer and requires at least two releases per
source. It uses two successful checks and one failure as a prior. Results
break ties after language, completeness and quality in automatic selection.

Migration 0041 adds viewers, opinions and screenings. Viewer 1 is the existing Household. Its film scores and verdicts remain in movie_ratings and taste to preserve existing API clients. Other scores, profile verdicts and recommendation feedback are stored by viewer, canonical media key and action. Movie and TV keys include their TMDB identity and kind. Books use the same normalized title and author key as discovery. Screenings have individual IDs so repeat viewings can share a date. The profile selector is a preference. Access control remains at the household level.

### Story connections

The rebuildable catalogue in known.db stores optional story_style rows keyed by media ID, with model tag and validated JSON labels. Overview and keyword changes invalidate both labels and plot vectors. Deleting a media row removes both caches. GET /api/v1/cinema/connections joins current model results to at most 1,200 live cards with posters per format, with separate quotas for movies, TV and Open Library works. Full descriptions stay on the server. Ranking joins these cards to the active profile in the browser. No household migration is required.
