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

## Transfer controls and recovery (schema 11)

POST `/api/v1/queue/jobs/{job_id}/pause` or `/api/v1/queue/jobs/{job_id}/resume` with an empty JSON object. Both require a transferring job managed by Request. A 204 means the command was accepted. Check the row's `command`, `paused` and `error` fields for the outcome. A conflicting command returns 409. Paused jobs stay in the active queue across restarts. Resume resets the stall timer.

qBittorrent uses stop/start with pause/resume compatibility for older clients. slskd cancels unfinished transfers without requesting file deletion. Resume requeues unfinished tracks. Reuse of partial data depends on the client. Restart and Remove remain separate actions.

With `REQUEST_ENABLE_SOURCE_FALLBACK=true`, one-click book selection records up to two other matching Soulseek peers or one other matching AudiobookBay listing from the same search. After a client reports transfer failure or 15 minutes without new bytes, Request attempts to stop its own transfer before switching. A switch keeps partial data, records the previous error and creates a new attempt. It can change the narrator or edition. Select a specific release manually to pin it. Without a suitable alternative a stalled job keeps polling with a warning. A failure to stop the old transfer requires review. No automatic switch on an uncertain client response.

## Download feedback and history (schema 13)

Downloads sorts attempts into On the way, Didn't make it and Ready. **Earlier attempts** shows the ones a newer attempt replaced. When a client has no total size yet, the progress indicator shows that Request is waiting. Queue rows include optional client_state, seed_count and progress_at. Seed counts reflect connected seeds reported by qBittorrent.

POST /queue/history/clear accepts a JSON object with an ids array of 1 to 1000 positive job IDs. It returns the IDs actually hidden from household history. Only completed, failed or cancelled attempts without pending commands qualify. Active transfers, client files and imported books stay in place. Use Remove on an active download to request cancellation and cleanup.

## Recovery and import checks (schema 14)

With source fallback enabled, an original, managed one-click AudiobookBay transfer with no saved alternatives gets one more lookup after 15 minutes without progress. This also covers existing active jobs upgraded from schema 12. The search uses the title and still requires a matching author and title. It checks at most three candidate listings within 45 seconds and skips torrents already seen in the queue. A fresh progress check protects transfers that resumed during the lookup. Checking, allocating, moving and stopped client states are excluded from stall detection.

The queue exposes one_click, alternatives (number saved) and recovery_lookup (null before the lookup, Unix start time during the lookup, zero after it finishes). Interrupted lookups are not repeated. If no usable match is saved, the original transfer keeps polling. Manual release selections never trigger this search.

To check an import, open Downloads, tap **Manage** under the finished book, then **Manage download** and **Verify in Audiobookshelf**. Request checks the item ID in a refreshed library snapshot and the verification and import events in the attempt history. A stale or older snapshot cannot confirm a match. This check reads metadata and does not test playback, rescan folders or modify files.

Run python3 tests/bay_smoke.py after cargo build to exercise a simulated stall, automatic switch, byte comparison of generated audio and Audiobookshelf item confirmation using local fixtures.

## Looking for a different recording

With Soulseek enabled in search preferences, choose Search Soulseek on a book result or a transferring, failed or cancelled AudiobookBay download. An empty book search also offers a direct search. The drawer tries the title and author with “audiobook” when it fits, then broadens the search if no likely recordings are found. Edit the words or try the title alone. M4B only and Available now filter the returned folders locally. A free upload slot can change after the search.

Opening the drawer never changes a transfer. Choosing a folder asks for confirmation. Request checks the active torrent again and waits for a managed transfer to pause before submitting the selected folder. A stopped torrent stays stopped. If the pause cannot be confirmed, the folder is not queued. A failed Soulseek submission can leave the torrent paused. Resume it from Downloads if needed. Manual folder selections use the selected folder's metadata and remain separate from the torrent. No files are deleted by switching.

## Waiting for services (schema 15)

An unreachable service is not a failed download. Connection errors and rejected requests keep the job in its current state for up to 24 hours. Audiobookshelf indexing gets six hours. A transfer that its client no longer lists gets ten minutes. Request retries after 5 seconds at first, then settles at once a minute, and the row's `error` shows the reason. Waiting does not count toward the stalled transfer limit. Other errors still fail after four tries, and definite failures such as a bad checksum fail at once.

GET /queue includes `problem` when a setting has turned downloads off. It names the setting and never its value.

## Requesting a deleted book again

A completed request normally returns the existing job. On a new request, or POST /activity/{job_id}/retry, Request asks Audiobookshelf about the imported item. Only a clear answer that the item is missing or removed allows a new attempt. The old entry leaves Downloads and its history stays in the database. If the library is unreachable or still lists the item, retry returns 409. Use **Manage download → Download again** in Downloads.

Title and author matching ignores case, punctuation and spacing between initials. J.R.R. Tolkien, J. R. R. Tolkien and JRR Tolkien are one author. A different list of authors remains a different identity.

Run python3 tests/resilience_smoke.py after cargo build to check these behaviors with local fixtures.
