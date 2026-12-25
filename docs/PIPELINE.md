# Audiobook acquisition

This opt-in worker handles recordings you own or have permission to download and share. Everyone who can [sign in](POCKET-ID.md) can trigger approved transfers, including seeding by qBittorrent. Review pending requests before enabling it. Run one Request instance per database.

## Try a personal recording first

1. Back up the stopped instance's data volume, including the SQLite files. Use a test library first. Keep existing services and Jellyseerr running. Build from the feature branch. The stable image may predate this work.
2. Create a private output directory with empty sibling subdirectories named `staging` and `books`. Mount the parent once so Linux can rename across those directories. Give the rootless container's mapped UID 10001 read/write access to that dedicated output only. Mount only `books` into Audiobookshelf as a book library folder. Record the library ID. Keep the staging directory private and outside its scans.
3. Choose a separate inbox directory containing only authorized files. Request reads this mount. Use the host path of the download clients' completed output, or a parent with separate subfolders. Keep original files in place. Avoid hardlinks, symlinks and untrusted writers. On Bazzite check SELinux sharing and user namespace permissions before enabling. Never recursively relabel an existing library for this app.
4. Obtain the exact request key from the catalog or GET /api/v1/requests. For LibriVox prepend `librivox:` to external_id. Open Library work keys already include `/works/`. Mapping a work to a recording is an explicit operator decision. Generate a JSON array using Python 3 on the host, replacing the example key and paths. Use a new destination file.

```sh
python3 tools/approve_audio.py /srv/request-inbox librivox:42 "Example Book" \
  "Example/01.mp3" "Example/02.mp3" --rights "My own recording" > sources.json
```

5. Set the following in the stack's private environment. Leave the worker off until the paths, permissions and source records are correct. Both switches default to false. The overlay maps HOST_AUDIO_INBOX to REQUEST_INBOX (/inbox), HOST_SOURCE_CATALOG to REQUEST_SOURCES (/config/sources.json), and HOST_AUDIO_OUTPUT to /output. REQUEST_STAGING_DIR and REQUEST_IMPORT_DIR point to /output/staging and /output/books. These four container variables are required when running the worker without the overlay.

```dotenv
REQUEST_ENABLE_LAN_QUEUE=true
REQUEST_ENABLE_ACQUISITION=true
HOST_AUDIO_INBOX=/srv/request-inbox
HOST_AUDIO_OUTPUT=/srv/request-output
HOST_SOURCE_CATALOG=/srv/request-config/sources.json
REQUEST_ABS_URL=https://your-audiobookshelf-host
REQUEST_ABS_LIBRARY_ID=your-book-library-id
REQUEST_ABS_TOKEN=your-private-token
```

Use a URL reachable by both Request and your browser. The token needs library list-items and scan access. Store secrets outside source control. In Arcane merge the overlay with the base service and preserve your existing volume name and LAN port mapping. From the same Compose project the equivalent command is

```sh
podman compose -f compose.yaml -f deploy/acquisition.compose.yaml up -d --build
```

Base Compose binds loopback only. The overlay adds no new ports. A catalog is read at startup. Recreate the container after replacing a bind-mounted file. A matching pending request can start immediately. To pause future work set REQUEST_ENABLE_ACQUISITION=false and recreate. Transfers already accepted by clients continue there.

## Source catalog and clients

The catalog is a JSON array. Combine entries into a single array, in playback order within each entry. The helper calculates byte counts and SHA-256 hashes. For remote files use trusted publisher or owner manifests supplied ahead of time. Never guess checksums. Each entry has key, title, rights (private permission note), engine, optional priority (0–255) and tracks. Every track needs path relative to the inbox, bytes and sha256. Use lowercase m4b, mp3, m4a, flac, opus or ogg extensions. Maximum 500 tracks, 10 GB per track and 20 GB per recording.

- local reads the listed files directly.
- qbittorrent requires REQUEST_QBIT_URL, REQUEST_QBIT_USERNAME, REQUEST_QBIT_PASSWORD and a source hash containing the approved 40-digit hexadecimal v1 infohash. Use a dedicated client with its default save location mapped into the inbox. The worker submits a hash-only magnet and monitors the hash. Use torrents whose selected size equals the sum of approved tracks. No extra artwork or archives. Check client seeding policy and redistribution rights first. The external client controls download size and location.
- slskd requires REQUEST_SLSKD_URL, REQUEST_SLSKD_API_KEY, a source peer and a remote filename on each track. Use an authorized share. The remote filename is the exact path as reported by the peer, with JSON backslashes escaped. The local path must follow your completed-folder layout.

GET /api/v1/sources?q=title searches approved titles. Use ?key=librivox:42 for an exact recording. Results exclude peer details, filenames, hashes and secrets. Preview shows the highest priority match first. Ties prefer local, then all-M4B, then manifest order. Use [Compare releases](DISCOVERY.md) for optional indexer and peer searches. An unmatched request stays pending, except for a [LibriVox](LIBRIVOX.md) recording, which Request downloads itself. A selected source is pinned to that attempt. If it fails, repair the configuration or adjust ranking, restart and retry. No automatic fallback to a different edition.

## What to check

Activity shows state events plus periodically refreshed byte counts, speed and estimated seconds remaining when reported. slskd speed is an average. The worker handles up to eight due jobs per pass. File checks and M4B conversion run one at a time in their own lane, so they do not hold up progress, pause or cancel for other downloads. Cancel pending requests in Request. Manage an accepted transfer in its client. Jobs persist through restart. For uncertain submissions the worker polls before allowing a manual retry. A failed client job may require clearing the failed entry there first.

After completion the worker copies into private staging, verifies ordered files against their byte counts and SHA-256, checks for an audio stream and positive duration with FFprobe, then atomically publishes a numbered folder without replacement. This checks structure and provenance, not full audio decoding. An identical existing folder is verified again. A conflicting folder is preserved. The worker requests a scan and checks up to 10,000 items for the exact destination folder name and book ID. Keep destination folder names unique across the target library. Request keeps checking for up to six hours and asks for another scan about every ten minutes. After that, check the library folder and retry. Published files remain intact. Completion exposes an Audiobookshelf link.

## Reproducible checks

On Linux with Rust stable, Python 3, FFmpeg and FFprobe run `cargo build --locked`, `cargo test --locked`, `cargo clippy --locked -- -D warnings`, `python3 tests/queue_smoke.py` and `python3 tests/pipeline_smoke.py`. The pipeline test uses temporary folders, a generated MP3 and loopback client fixtures. It exercises both submissions, progress, restart, ranking, malformed input, conflicts, checksums and scan reconciliation. Real service compatibility needs a controlled test on your versions. For the frontend run `npm ci && npm run check && npm run build` in web, then `python3 tests/ui_smoke.py` from the repository root with Playwright Chromium installed.

## Unified search and audiobook-dl exports

All sources searches Open Library, LibriVox and the approved catalog independently. The browser displays successful results even if another provider fails. A provider ID identifies a single result. An Open Library work and a LibriVox recording of that work remain separate. Approved matches appear first. Select Approved for local catalog results only.

The optional [audiobook-dl](https://github.com/jo1gi/audiobook-dl) integration accepts completed, authorized DRM-free exports from that tool or another personal collection. Request does not launch the downloader, log in to storefronts or copy subscription and loan credentials. Separate discovery adapters can search commercial metadata. Check your permission to keep and share each recording.

1. Follow the acquisition setup above. Create a separate, operator-controlled directory for the export index, outside the inbox, staging and library. Keep the index inaccessible to download clients. Set HOST_EXPORT_INDEX to its absolute path. The exports overlay sets REQUEST_EXPORT_INDEX inside the container. Without this setting, live indexing is off. For an export-only installation use a file containing `[]` as HOST_SOURCE_CATALOG.
2. Add the overlay to the same Compose project with `podman compose -f compose.yaml -f deploy/acquisition.compose.yaml -f deploy/exports.compose.yaml up -d --build`. Keep the existing stack name, ports and data volume. The app needs read access to the index and audio. The helper creates private records by default. Grant the mapped service user read access via a dedicated group or ACL where needed.
3. Finish exporting into the inbox before approving files. Pass the exact request key and all tracks in playback order. For example, in a shell with the two host paths defined, replace the example title, key and filenames below.

```sh
python3 tools/approve_audio.py "$HOST_AUDIO_INBOX" librivox:42 "Example recording" \
  "Example/01.mp3" "Example/02.mp3" --rights "Authorized personal copy" \
  --export-index "$HOST_EXPORT_INDEX"
```

The helper hashes the files and atomically publishes one record. Repeating the identical command yields the same filename. The worker refreshes the catalog every ten seconds and rechecks unmatched jobs about every fifteen seconds. Search again to see the updated list. This can fulfill an existing request immediately. Files remain subject to checksum and audio verification before import.

Only use this directory for helper-generated JSON. An unreadable or invalid update leaves the last valid catalog active and logs an error. Fix the record and wait for a refresh. To withdraw approval, stop the worker before removing the record and confirm the catalog after restarting. Client transfers already submitted must be managed in the client.

## Library checks and automatic fallback

For one-click books, an exact normalized title and author can also identify a playable copy. See [book recovery](QUEUE.md) for those jobs. The following rules cover approved catalog sources.

Before queueing a matched source, Request checks the configured Audiobookshelf library. It looks for a unique item with audio files and either the exact Request destination folder name or a matching recording ASIN. Add the optional field `"asin": "B012345678"` to a source or pass `--asin B012345678` to the approval helper, replacing the example with the actual audiobook edition ID. Title and author similarity alone never resolves a request automatically. Missing or invalid items are ignored. Ambiguous matches, library errors and incomplete pagination above 10,000 items block the transfer and are retried. See [waiting for services](QUEUE.md).

Set `REQUEST_ENABLE_SOURCE_FALLBACK=true` in the acquisition overlay environment to try another approved source after a definitive transfer failure, size/type mismatch, checksum failure or audio probe failure. Default is false. Request keeps the previous attempt and error in Activity and tries at most three distinct catalog records per chain, including the first. A manual retry begins a new chain.

Alternatives must share the same request key and matching ASIN fields. LibriVox recording IDs can match with both ASINs absent. An Open Library work requires a matching nonempty ASIN. No automatic switch occurs on a timeout, uncertain submission, changed source, permission issue, existing destination or scan failure. Check the external client before retrying a transfer manually.

## Search preferences and library borrowing

Settings → Search preferences controls which discovery providers this browser queries. Save to persist changes on this device. Open Library and LibriVox can be switched independently. The server must enable approved sources and AudiobookBay before their controls become available. Settings cannot change server credentials, acquisition policy or another device's preferences.

Ranking favors exact and prefix title matches, then uses recording status and optional language, reader and approved-source preferences as scoring signals. Preferences affect presentation only. Approved catalog searches match title words in any order. LibriVox previews display plain-text descriptions, readers, genre, copyright year, duration, section counts and up to 100 section titles when reported.

For Libby, paste a library page such as https://libbyapp.com/library/livebrary or enter the library short name. A search link opens the title in Libby. Leave it blank for the Libby home page. No loan status or account information is synchronized. Use Libby for holds, borrowing, returns and offline listening. Request does not enforce loan expiration for files imported into Audiobookshelf.

## Numbered personal recordings

For audio you are authorized to retain and import, the approval helper can read a completed inbox subdirectory of numbered MP3 files instead of listing paths. For example, use the following to preview a local catalog entry on standard output.

```sh
python3 tools/approve_audio.py /srv/request-inbox librivox:42 "Example recording" \
  --parts "Example" --expected-parts 12 --rights "My own recording"
```

Use your actual recording identifier and permission basis. Filenames must end in a part number before the lowercase .mp3 extension, starting at 1. The helper sorts numerically, rejects gaps, duplicate numbers, duplicate bytes and symlinks, and never modifies the originals. Specify the known total with --expected-parts to catch a missing final part. Review the resulting entry before adding it to your source catalog. This generates metadata only. The worker verifies the actual audio before publication.
