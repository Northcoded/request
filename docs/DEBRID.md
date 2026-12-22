# TorBox remote transfer foundation

This first milestone is **experimental and disabled by default**. It enables authenticated, authorized remote torrent submission, status, file-link resolution and cancellation. Audiobook import is a separate setting, described in [TorBox audiobooks](TORBOX-AUDIOBOOKS.md). It does NOT generate Jellyfin .strm files, or support Usenet.

## Configure

Set REQUEST_ENABLE_TORBOX=true and REQUEST_TORBOX_API_KEY in your private Arcane environment. Do not put the key in browser code, public repo files or signed playback URLs. Pocket ID must remain enabled. There are no separate roles yet: anyone who can sign in can manage these experimental transfers.

The default API URL is pinned to https://api.torbox.app/. REQUEST_TORBOX_API_URL accepts HTTP loopback only in development when REQUEST_AUTH=off and REQUEST_BIND is loopback; production must use the pinned service.

## Authenticated API

- GET /api/v1/debrid/capabilities: status without secrets.
- POST /api/v1/debrid/transfers: JSON title, media_type (audiobook/movie/tv), hash (40 hexadecimal), rights (nonempty permission explanation), authorized=true.
- GET /api/v1/debrid/transfers: recent Request-owned transfers.
- GET /api/v1/debrid/transfers/{id}: refresh TorBox status and file IDs.
- GET /api/v1/debrid/transfers/{id}/files/{file}: temporary browser-session-only redirect; NOT a Jellyfin .strm URL.
- POST /api/v1/debrid/transfers/{id}/delete: deletes only a Request-owned remote item; existing imported local files are not removed.

The TorBox request sets seed=3 (do not seed). No torrent search, public indexer search or local qBittorrent submission is added. An uncertain submission is never retried automatically, since TorBox might already have accepted it.

## Not included yet

TorBox Usenet, per-item Jellyfin playback tokens, STRM generation, video metadata, season verification, Jellyfin library refresh, dead-stream recovery and Keep offline are subsequent PRs. No completed media claim is made until those tests pass.

## Verify

Run cargo fmt --all -- --check; cargo clippy --locked -- -D warnings; cargo test --locked; all Python tests/*_smoke.py; and npm ci, npm run check, npm run build inside web. The fixture test will use only loopback and no real TorBox credentials.

TorBox API reference: https://api-docs.torbox.app/operations/create_torrent ; https://api-docs.torbox.app/operations/get_torrent ; https://api-docs.torbox.app/operations/control_torrent.