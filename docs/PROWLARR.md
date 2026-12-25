# Prowlarr search

Usenet indexers join in once [Usenet through TorBox](USENET.md) is on.

Request searches Prowlarr for movies, [TV seasons](TV-SEASONS.md) and, as an extra source, audiobooks. Checked against Prowlarr's source from 19 December 2026.

## Set up

| Setting in Arcane | Container setting | Default | Meaning |
|---|---|---|---|
| `PROWLARR_URL` | `REQUEST_PROWLARR_URL` | empty, off | Base address, with a URL base such as `/prowlarr` if you use one. A private host name over HTTP is accepted |
| `PROWLARR_API_KEY` | `REQUEST_PROWLARR_API_KEY` | empty, off | Prowlarr → Settings → General |
| `MOVIE_INDEXERS` | `REQUEST_MOVIE_INDEXERS` | empty | Approved indexer IDs for movies, up to 20. Empty keeps movies inside your TorBox library |
| `TV_INDEXERS` | `REQUEST_TV_INDEXERS` | empty | Approved indexer IDs for TV seasons. Empty uses `MOVIE_INDEXERS` |
| `AUDIOBOOK_INDEXERS` | `REQUEST_AUDIOBOOK_INDEXERS` | empty | Approved indexer IDs for one-click audiobooks through [TorBox](TORBOX-AUDIOBOOKS.md) |

**Settings → Advanced settings → Prowlarr** shows the connection, each indexer with its ID, and a test search with fixed public-domain titles. Anyone who can sign in can see indexer names and run the test. Keys, addresses and indexer logins stay on the server.

## How a movie is chosen

1. Your TorBox library first. A matching file there adds nothing new.
2. Each approved indexer gets its own request, because Prowlarr's combined search waits for the slowest one. It uses the TMDB or IMDb ID when the indexer lists support for it, then title and year if that finds nothing suitable.
3. Releases are refused for another title, year or ID, cinema recordings, samples, trailers, 3D, multi-movie packs, impossible sizes for the runtime, and names ending in a program or archive type.
4. The rest are ranked: English or unmarked language, then the [quality you chose](KEEPING.md#picture-quality), then 1080p, 2160p, 720p, then a picture every screen shows properly, a sensible size, seeders, and the smaller file.
5. Duplicates merge by info hash. TorBox is asked which are cached, up to 100 at a time.
6. A cached release's file list must hold exactly one plausible video of that movie. A program, shortcut, password note or archive-only release is refused before anything is added. If TorBox gives no file list, the release goes last and its files are checked before publishing.
7. When TorBox has no usable copy, or none in the quality you picked, the best ones go to TorBox as a [download](PATIENCE.md).

The page shows the quality, size and reason. If a copy fails, **Try next best** moves on. **Bad copy?** replaces one that plays badly, keeps the old one in Jellyfin until another is ready, and does not pick it again. Nothing switches by itself, except when [TorBox deletes a file](KEEPING.md#why-titles-vanish).

File names and sizes cannot prove that a video is genuine or harmless. Approve only indexers you trust and keep Jellyfin updated.

## Missing hashes

A result without a hash or magnet is looked up through Prowlarr's own download link. Request rebuilds the link against the configured address, sends the key as a header and drops the one in the link. A redirect to a magnet is read. Any other redirect is refused, so an indexer with **Redirect** on in Prowlarr cannot supply missing hashes. Each `.torrent` can count toward an indexer's grab limit, so at most five are fetched for a request, and only when they could beat a cached release. Request never fetches torrent files from private or semi-private trackers. Their releases rarely match TorBox's cache, and each fetch counts against your account there. Results that already carry a hash are still checked.

## Limits

- 20 seconds for one request and 45 seconds for a movie search. Audiobook search allows 11 seconds, in step with its other sources. Finished indexers are used and the rest are named.
- One retry after a failed connection. None after a timeout, since Prowlarr is still searching, and none after a rate limit. A limited indexer rests for the time it asks, or five minutes.
- One request at a time for each indexer. Indexers that Prowlarr has paused are skipped.
- Results stay in memory for ten minutes. A test search counts as a normal search.
- Prowlarr reports some indexer errors as an empty list. Request asks which indexers were paused afterwards, so a first, brief failure can still look like no results.

## API

- `GET /api/v1/prowlarr` returns the connection and indexer states.
- `POST /api/v1/prowlarr/test` with `{"kind":"movies"}`, `"tv"` or `"audiobooks"`. One test every ten seconds.

## Verify

After `cargo build`, run `python3 tests/prowlarr_smoke.py`. It uses a fake Prowlarr, TorBox and Jellyfin on loopback. A live search against your own indexers is still a manual check.
