# Audiobook discovery on Podman and Arcane

Back up the stopped data volume before upgrading to SQLite schema 8. Run one instance on a trusted LAN. Anyone with queue access can search, manage shared watches and request approved transfers. Keep the unauthenticated service private.

## Start with metadata

Add [the discovery overlay](../deploy/discovery.compose.yaml) to your existing stack. Keep any acquisition and export overlays you already use. In Arcane you can also merge the environment block into the Request service. Set these variables in the private stack environment and recreate the container.

```dotenv
REQUEST_ENABLE_LAN_QUEUE=true
REQUEST_ENABLE_AUDIBLE=true
REQUEST_ENABLE_WATCHES=true
```

For a checkout using the base stack with discovery alone, run the following from the repository root.

```sh
podman compose -f compose.yaml -f deploy/discovery.compose.yaml up -d --build
```

Open [Request](http://127.0.0.1:8787) on the host. Check **Settings → Catalog providers** for configuration status. In **Catalog → All sources**, submit a title and choose **Compare releases**. Use **Include Soulseek** to also send that search to slskd. Search by a ten-character ASIN to include Audnexus. Provider errors appear alongside successful results. An enabled provider may still be unreachable.

## Optional providers

Switches default to false and credentials and service URLs default to empty. Configure secrets on the server. Use service addresses reachable from inside the container. Exclude user information, query strings and fragments. Redirects are disabled. Search terms go to the selected services.

| Provider | Server variables | Behavior |
| --- | --- | --- |
| Prowlarr | `REQUEST_PROWLARR_URL`, `REQUEST_PROWLARR_API_KEY` | Base URL, audiobook category 3030 |
| Torznab | `REQUEST_TORZNAB_URL`, `REQUEST_TORZNAB_API_KEY` | Complete API endpoint, category 3030 |
| Newznab | `REQUEST_NEWZNAB_URL`, `REQUEST_NEWZNAB_API_KEY` | Complete API endpoint, discovery only |
| Soulseek | `REQUEST_SLSKD_URL`, `REQUEST_SLSKD_API_KEY` | slskd base URL, interactive searches only |
| Audible Canada and Audnexus | `REQUEST_ENABLE_AUDIBLE=true` | Catalog and ASIN metadata only |
| Google Books | `REQUEST_GOOGLE_API_KEY` | Book metadata |
| Hardcover | `REQUEST_HARDCOVER_TOKEN` | GraphQL book and series metadata |

The built-in bases for `REQUEST_AUDIBLE_URL`, `REQUEST_AUDNEXUS_URL`, `REQUEST_GOOGLE_URL` and `REQUEST_HARDCOVER_URL` are https://api.audible.ca, https://api.audnex.us, https://www.googleapis.com and https://api.hardcover.app respectively. Only override for trusted test services. Overrides receive search data and any corresponding credentials. Keep indexer access logs private because RSS APIs use query parameters for keys.

## Choose a release

Scores reflect title, author or series match, M4B in the title, reported seeds, approved availability and browser language and narrator preferences. Points are ranking hints. Audio checks happen after transfer.

**Request title** queues a provider key. Keys include `asin:B123456789`, `google:volumeId` and `hardcover:123`. For an ASIN source, set the matching `asin` field too. A request waits until a matching source is available. Configure the [acquisition worker](PIPELINE.md) separately for downloads and Audiobookshelf import.

**Select release** pins a catalog record. Matches require a provider key, ASIN, torrent infohash or slskd peer plus exact filename and size. Ambiguous matches across keys stay unselected. Manual retry retains the selected fingerprint. The existing opt-in fallback policy still applies to eligible failures. Results without a usable key or approval show **Discovery only**. No Usenet client is included.

## Follow authors and series

Enable `REQUEST_ENABLE_WATCHES=true`. Under **Discover → Following**, add an author, series or title. Author and series watches query metadata providers. Title watches also query configured indexers. One due watch runs at a time, with a 30-second pause after each run and a six-hour interval per watch. Request stores up to 100 watches and 100 matches per watch. Discover shows the latest 60 matches and 12 fulfilled Audiobookshelf requests. Click a match to search again. Watches never enqueue transfers. Unfollowing removes that watch's saved matches.

To enable **Suggest with Ollama**, set the following and use a reachable Ollama base URL and installed model. If your stack already maps Ollama through host.docker.internal, this example uses that address.

```dotenv
REQUEST_ENABLE_DISCOVERY_AI=true
REQUEST_OLLAMA_URL=http://host.docker.internal:11434
REQUEST_OLLAMA_MODEL=qwen3:8b
```

When clicked, Request sends up to 25 recent household request titles and up to 20 distinct watch candidates with authors to that endpoint. Only up to five valid, unique choices from the supplied list can appear. Suggestions require saved watch matches. All other features work without Ollama.

## Produce chaptered M4B files

For an approved recording with two or more compatible MP3 tracks in playback order, add `"merge_m4b": true`, `"author": "Author name"` and `"narrator": "Reader name"` to the source object. The two names are optional. Leave conversion off for original M4Bs or to retain separate files. Use only permanent recordings eligible for library import.

Request verifies the inputs, then FFmpeg creates `recording.m4b` with 96 kbps AAC, title and album tags, author as artist and narrator as composer. Embedded chapter starts and names are carried forward. Tracks without markers get a numbered chapter. FFprobe checks audio, chapter count and total duration. Request stores the output size and SHA-256 for rechecking existing output. The inbox remains unchanged. Allow space for both staged tracks and the output. A long conversion can delay the serial worker and times out after four hours.

## Verify locally

Run `cargo build --locked`, then `python3 tests/discovery_smoke.py` and `python3 tests/pipeline_smoke.py`. The tests use local fixtures, FFmpeg and FFprobe. Build the web app and run `python3 tests/ui_smoke.py` with Python Playwright and Chromium for the browser flow. Live provider accounts and a real Audiobookshelf library require separate operator verification.
