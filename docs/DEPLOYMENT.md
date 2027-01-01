# Deployment plan — Bazzite / Arcane / rootless Podman

## Server details
Keep the server's address, hardware, published ports and folder layout out of this public repository. Record them in the private Arcane environment. Check the real values on the host before deploying. Do not assume internal DNS names equal published names. Paths in these docs are examples, not granted mounts.

## Proposed isolated stack
```
/srv/stacks/request/
  compose.yaml
  .env
  data/
  cache/
  staging/
  backups/
```
- Image: ghcr.io/nickmackenzie1/request:<pinned-version> once published; local dev builds use explicit tag.
- Data /data as read-write persistent rootless volume, plus dedicated cache and staging.
- Import destination mount to audiobook folder only when enabled; preferably scoped subfolder and non-root UID/GID. Read-only library mounts for detection where feasible.
- Avoid mounting Podman socket, host root, Caddy secrets, or all ARR data as read-write.
- Attach only necessary named networks or use explicitly configured host endpoints. Verify container-to-container connectivity with integration test and guard allowlists.
- Caddy manages HTTPS. Remote access strategy is **undecided**; start LAN-only or authenticated reverse proxy on a trusted network, not blindly publish.
- Pocket ID OIDC redirect URI must match eventual external origin; no wildcard callbacks.
- Set OLLAMA_BASE_URL to a verified configured host endpoint when enabled; localhost inside container is not host. Previous SSRF failures with host.containers.internal are precisely why endpoint trust must be configured per integration.

## Required operational features
Readiness /readyz, liveness /healthz, graceful shutdown, migration backup before irreversible upgrades, export/restore with documented integrity checks, per-integration test buttons, bounded worker concurrency and logging. Image contains only needed runtime dependencies (FFprobe/FFmpeg if enabled). Health endpoint does not imply providers are healthy.

### Database updates
Before a new version changes the database, Request saves a checked copy as `backups/request-schema<version>-<time>.db` in the data folder. If the copy fails, Request stops without changing anything. The copy holds the same private data as the database. To go back, stop Request, replace `request.db` with the copy, delete `request.db-wal` and `request.db-shm`, then start the earlier image. Old copies are never deleted automatically.

`known.db` in the same folder only remembers what TMDB and other services said, so titles open at once after an update. It isn't part of the copies and can be deleted while Request is stopped. See [Data model](DATABASE.md). The same goes for `finds.db`, which holds the [finds from the Internet Archive](ARCHIVE-FINDS.md).

### Startup and shutdown
A wrong or missing download setting turns downloads off and leaves browsing, the queue and the library available. The app and the container log name the setting to fix, without its value. Request checks again every 30 seconds, so a folder mounted late needs no restart. A changed environment variable still needs the container recreated. The web port, data folder and database remain required.

On SIGTERM Request stops scheduling new passes. It allows up to two seconds for HTTP requests, five seconds for the download pipeline and periodic jobs together, and one second for database shutdown. An unfinished file check or conversion starts over from private staging on the next start.

### Health checks

Use `/healthz` for liveness. `/readyz` returns 503 if SQLite fails to respond within two seconds, a periodic job runs longer than ten minutes or three consecutive passes panic. A successful pass clears the worker failure count. Panicked jobs retry with delays from two to sixty seconds.

`/api/v1/health` reports download setup, worker states, restart counts and the services that failed the most recent integration check. `servicesCheckedSecondsAgo` is null before the first check. Reading this endpoint makes no external calls. A provider outage alone leaves browsing ready.

Up to three independent stream transfers can recover together. Background request checks also run up to three at a time. Idle repair and subscription checks normally sleep for 30 seconds and wake early on new work.

## Environment variables (draft)
REQUEST_BASE_URL, REQUEST_BIND, REQUEST_DATA_DIR, REQUEST_CACHE_DIR, REQUEST_STAGING_DIR, REQUEST_DATABASE_URL, REQUEST_OIDC_ISSUER, REQUEST_OIDC_CLIENT_ID, REQUEST_OIDC_CLIENT_SECRET, REQUEST_COOKIE_SECRET, REQUEST_TRUSTED_PROXY_CIDRS, REQUEST_LOG_LEVEL, REQUEST_AI_ENABLED, REQUEST_OLLAMA_URL, REQUEST_OLLAMA_MODEL. Provider credentials should be configured through admin-only encrypted secret storage or secrets files, not checked-in Compose.

## Never do
Replace Jellyseerr automatically; chmod media folders 777; expose unauthenticated integrations; publish default admin secrets; alter existing Cratedigger or other projects during setup; connect live acquisition before a reviewed safety policy.
