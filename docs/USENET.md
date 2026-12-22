# Usenet through TorBox

TorBox downloads, repairs and unpacks the files. Request finds the post, checks it and publishes the result. It needs no news server, SABnzbd or NZBGet.

## Turn it on

You need a TorBox plan that includes Usenet, and at least one Usenet indexer in Prowlarr that you may use.

1. In the private Arcane environment set `ENABLE_TORBOX_USENET=true`. It maps to `REQUEST_ENABLE_TORBOX_USENET` and is off by default. `ENABLE_TORBOX` and `TORBOX_API_KEY` must already be set.
2. Add the indexer's ID to `MOVIE_INDEXERS`, and to `AUDIOBOOK_INDEXERS` for books. Settings → Advanced settings → Prowlarr lists the IDs.
3. Recreate the container. Request saves a checked database copy before it updates.

## How it chooses

- **Movies:** better picture quality wins. At equal quality a cached torrent goes first, because it plays at once.
- **Audiobooks:** cached torrents, then Usenet, then other torrents. This part also needs [TorBox audiobooks](TORBOX-AUDIOBOOKS.md).

A Usenet movie can take several minutes. The page shows TorBox's own progress and keeps watching for about 15 minutes. You can leave and check again later.

## Checks

- Prowlarr answers a Usenet download with the indexer's address, which contains your indexer key. Request uses that address once, never stores or logs it, and never sends it to TorBox. It must use HTTPS and resolve only to public addresses, so an indexer on your own network is refused.
- The NZB must be valid, up to 40 MB, and list no program. Each fetch counts toward the indexer's daily limit, so Request fetches one only for the copy it is about to use.
- Posts often hide file names. If the release title matched, Request accepts its only full-length video. Programs, archives left packed, several videos or another year in the name are refused, and the next copy is offered.
- A password published inside the NZB is passed to TorBox for unpacking. Posts without one that stay locked are refused.

If TorBox refuses because of the plan, Request says so and leaves Usenet alone for six hours.

## Limits

- TorBox allows 60 new Usenet downloads an hour.
- If TorBox's answer to a new download is lost, Request cannot look it up the way it can for torrents. It asks before trying another copy.
- A TV season can take much longer than a movie. The page watches for about 15 minutes. Check again later.

## Verify

After `cargo build`, run `python3 tests/usenet_smoke.py` and `python3 tests/torbox_audio_smoke.py`. Both use loopback fixtures. A real download through your own TorBox plan and indexer is still a manual check.
