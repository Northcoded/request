# Deployment plan — Bazzite / Arcane / rootless Podman

## Observed infrastructure (from previous read-only server inventory; re-verify)
Host: Bazzite Deck Edition, Ryzen 7 7700X, AMD RX580, ~61 GiB RAM, approximately 700 GiB free on main Btrfs filesystem at last inspection. Host LAN address previously 192.168.4.25; do not hardcode. Rootless Podman through Arcane.

Observed published services (may change): Radarr :7878, Sonarr :8989, Prowlarr :9696, qBittorrent :8080, Jellyfin :8096, Audiobookshelf :13378, slskd :5030, Navidrome :4533, Cratedigger :8585 -> 8484 and :8545 -> 8443, Pocket ID :1411, SearXNG :8888, Caddy :80/:443, Ollama :11434 on host. Do not assume internal DNS names equal published names.

Observed paths: /home/admin/stacks/arr_data (/data in ARR apps); /home/admin/audiobooks (/audiobooks in ABS); /var/home/admin/music (/music in Cratedigger); Caddy config /var/home/admin/caddy/Caddyfile. These are **references, not automatically granted mounts**.

## Proposed isolated stack
```
/home/admin/stacks/request/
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

## Environment variables (draft)
REQUEST_BASE_URL, REQUEST_BIND, REQUEST_DATA_DIR, REQUEST_CACHE_DIR, REQUEST_STAGING_DIR, REQUEST_DATABASE_URL, REQUEST_OIDC_ISSUER, REQUEST_OIDC_CLIENT_ID, REQUEST_OIDC_CLIENT_SECRET, REQUEST_COOKIE_SECRET, REQUEST_TRUSTED_PROXY_CIDRS, REQUEST_LOG_LEVEL, REQUEST_AI_ENABLED, REQUEST_OLLAMA_URL, REQUEST_OLLAMA_MODEL. Provider credentials should be configured through admin-only encrypted secret storage or secrets files, not checked-in Compose.

## Never do
Replace Jellyseerr automatically; chmod media folders 777; expose unauthenticated integrations; publish default admin secrets; alter existing Cratedigger or other projects during setup; connect live acquisition before a reviewed safety policy.
