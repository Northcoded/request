# Household queue API

Set REQUEST_ENABLE_LAN_QUEUE=true in the Compose environment to enable the shared queue. Default is false. Everyone with access can read, cancel and retry household requests. Keep access restricted to trusted devices. No provider submission, transfer, or import runs here.

All routes below use /api/v1.

1. GET /queue returns enabled, cursor, counts by latest request state across all pages, and requests (100 most recent). A disabled queue returns empty data and rejects queue actions and streams with 403.
2. Connect EventSource to /events?after=CURSOR. Listen for the named queue event. Its JSON contains id, job_id, request_id, state and created_at (Unix seconds). Invalidate and refetch the snapshot and visible activity on change. Coalesce bursts. Automatic reconnect uses Last-Event-ID ahead of after. Close on unmount. Re-snapshot after extended outages.
3. POST /requests with JSON {"key":"librivox:42","title":"Example"} for a recording or use an Open Library work key like /works/OL42W. Titles are user labels. Identity uses provider and external_id. A work does not identify a recording. Duplicate submissions return the existing row unless cancelled or failed.
4. GET /requests lists latest attempts. GET /activity lists all attempts. Use ?before=JOB_ID from the last row for the next page. Each row contains id (request ID), request_id, job_id, provider, external_id, title, state, updated_at (Unix seconds), and zero-based attempt. GET /activity/{job_id}/history pages by event id instead.
5. POST /activity/{job_id}/cancel for requested jobs or /activity/{job_id}/retry for the latest failed or cancelled job. Refresh on 204 or 409 (stale or invalid action). Prefer job IDs over the legacy request-level cancellation route.

Run cargo test, cargo build and python3 tests/queue_smoke.py. The smoke test uses disposable SQLite storage and loopback only.

## Book selection and transfer management (schema 10)

GET /books/search?q=It&author=Stephen%20King returns book records. POST /books/download accepts JSON with title, author, soul and bay booleans for source choices, and authorized=true. It returns the selected request row, 404 if no confident match was found, or an error when providers are unavailable. The simple view displays progress while the server searches. A queued job survives a restart, an unresolved search does not.

POST /queue/jobs/{job_id}/remove and POST /queue/jobs/{job_id}/restart take a JSON object. A 204 can indicate a pending command. Poll the queue for the outcome. A conflict means the state changed or ownership is unverified. The removed flag hides prior activity while preserving deduplication and history. See DISCOVERY.md for cleanup limitations.
