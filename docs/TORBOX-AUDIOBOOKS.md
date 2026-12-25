# Audiobooks through TorBox

TorBox downloads the torrent. Request then copies only the audio files to the server, checks them and imports the book into Audiobookshelf. Your server does not join the torrent or seed.

## Turn it on

Off by default. In the private Arcane environment set:

```dotenv
ENABLE_TORBOX=true
TORBOX_API_KEY=
ENABLE_TORBOX_AUDIOBOOKS=true
# Optional. Prowlarr indexer IDs approved for audiobooks.
AUDIOBOOK_INDEXERS=
```

They map to `REQUEST_ENABLE_TORBOX`, `REQUEST_TORBOX_API_KEY`, `REQUEST_ENABLE_TORBOX_AUDIOBOOKS` and `REQUEST_AUDIOBOOK_INDEXERS`. The rest of the [audiobook setup](AUDIOBOOKBAY.md) still applies, including acquisition, AudiobookBay search and downloads, the staging, import and inbox folders, and Audiobookshelf. The inbox can stay empty. qBittorrent settings are optional while this is on.

Back up the stopped data volume first. New books use TorBox. A download that already started in qBittorrent finishes there, so keep its settings until those are done. Turn the setting off to go back.

## Order of sources

1. AudiobookBay.
2. Prowlarr, limited to `AUDIOBOOK_INDEXERS`. Copies TorBox already holds come first.
3. Soulseek, when nothing above matches.
4. [LibriVox](LIBRIVOX.md), a free reading by volunteers, when nobody else has it.

With `REQUEST_ENABLE_SOURCE_FALLBACK=true`, Request also saves a second torrent and up to two Soulseek folders as backups. It moves to the next one if the torrent fails, holds no usable audio, or makes no progress for 15 minutes.

## What reaches the server

- Only `m4b`, `mp3`, `m4a`, `flac`, `ogg` and `opus` files. Programs, archives and everything else stay at TorBox.
- Files are saved under Request's own numbers. Names inside the torrent never become paths.
- Copies go to the private staging folder. Each must match its listed size, pass FFprobe and keep its SHA-256 while being imported. This shows a file is intact audio, not who published it.
- At most 20 GB, 10 GB a file and 500 files. Importing briefly needs about twice the book's size.
- Links must use HTTPS and resolve only to public addresses. Every redirect is checked the same way.

Copying continues where it stopped after a pause, a dropped connection or a restart. If TorBox's answer to a new torrent is lost, Request looks for it and never sends it twice.

## Your TorBox account

Request asks TorBox not to seed. Finished items stay in TorBox. **Remove** and a switch to a backup delete only what Request added. Items you added yourself are used and never deleted. Pause stops the copy, while TorBox carries on.

## Verify

After `cargo build`, run `python3 tests/torbox_audio_smoke.py`. It needs FFmpeg and uses a fake TorBox and Audiobookshelf on loopback. Live TorBox downloads and AudiobookBay search are manual checks.
