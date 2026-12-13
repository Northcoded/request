# System architecture

## Boundaries
Single Rust backend: HTTP API, OIDC/session, authorization, metadata aggregation, canonical identity, adapter orchestration, durable jobs, library import, images and SSE. Single compiled Svelte frontend served as static assets by backend. SQLite holds users, catalogs, requests, jobs, provenance, integration configs, image cache index, events and audit entries. Audio/video media remain in existing libraries; Request indexes references, not binary media.

## Crates (proposed)
- server: Axum routing, middleware, SSE, static asset handling
- core: domain entities, IDs, matching/ranking
- database: SQLx migrations, repositories, WAL and transactions
- auth: OIDC PKCE state, signed sessions, roles and authorization
- metadata: provider adapters, resolution, attribution and cache
- integrations: typed adapters (Radarr, Sonarr, Prowlarr, qBittorrent, Jellyfin, ABS, Navidrome, Cratedigger, slskd, optional Usenet client)
- jobs: persistent worker, retry/backoff/idempotency, cancellation
- audiobooks: edition matching, file verification, import, shelf refresh
- ai: optional Ollama recommendations with deterministic validation
Place module boundaries pragmatically; avoid unnecessary crates until warranted.

## Contract
Prefix public API /api/v1. Generate OpenAPI and typed TypeScript clients. Version external Cratedigger adapter contracts independently. Standard structured error shape { code, message, request_id, details? }. Use cursor pagination. SSE /api/v1/events delivers event IDs; durable event stream in SQLite for reconnect where practical. Idempotency keys for mutation endpoints.

## Request lifecycle
REQUESTED -> AWAITING_APPROVAL (optional) -> APPROVED -> SEARCHING -> SELECTING -> QUEUED -> DOWNLOADING -> VERIFYING -> IMPORTING -> SCANNING -> AVAILABLE. Alternate FAILED, REJECTED, CANCELLED, UNAVAILABLE. Represent retries as attempts and maintain monotonic durable audit history. Avoid impossible state transitions with a transactional state machine.

## Provider adapters
Capabilities: discover, detail, lookup_library, submit, status, cancel, import, refresh. All are optional per provider. Use typed canonical MediaItem and Edition candidates. Parallel queries with per-provider timeouts; result provenance and freshness. Do not mix local service trust with arbitrary public URL retrieval.

## Import safety
Dedicated staging directory; inspect file list and extensions, canonicalize paths, reject symlinks/path escape, validate FFprobe output and expected duration/chapter metadata, apply read-only source semantics when possible, atomic move only within supported same filesystem; cross-device copy + checksum + fsync + rename. Retry idempotently; never overwrite unknown user content. Trigger Audiobookshelf library scan through verified API then reconcile availability.

## Deployment
Backend serves HTTP behind Caddy TLS with explicit host/origin settings. Avoid guessing container network DNS, host.containers.internal, or remote access topology. Configure endpoint connectivity tests from inside the Request container. No direct Podman socket access. Production image should support rootless non-root operation, health endpoints and graceful shutdown.

## Observability
Structured logs with request/job IDs and redacted tokens. Admin integration diagnostics show verified connectivity and capabilities. Keep acquisition attempts and provenance. Provide backup-safe SQLite consistency. Trace external provider latency, failure and timeouts.

## Out of scope initially
Rewriting Cratedigger, implementing a streaming server, custom torrent/Usenet protocols, standalone music playback, Kubernetes/Redis/PostgreSQL, unverified paid metadata plans, unrestricted agentic browsing.
