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
