# Audiobook discovery on Podman and Arcane

Back up the stopped data volume before upgrading to SQLite schema 12. Run one instance. Everyone who can [sign in](POCKET-ID.md) can search, manage shared watches and request approved transfers.

## My Library and shared bookmarks

With the LAN queue enabled, set `REQUEST_ABS_URL`, `REQUEST_ABS_TOKEN` and `REQUEST_ABS_LIBRARY_ID` on the server. Choose a URL accessible to browsers as well as the container. The same URL powers Listen and Resume. Request reads the configured library without changing Audiobookshelf playback state.

**Household visibility.** Anyone with access to Request can see the configured account’s listening progress, recommendations, library and shared bookmarks. Use a household account on a trusted network. Existing local saves migrate into the household list as each browser connects. With the queue disabled, new bookmarks stay in the browser.

- My Library filters all playable entries by title, author, narrator or series. It displays 48 at a time. Covers load through Request. Recent confirmed imports remain visible while the library catches up.
- Discover shows unfinished books, recently added titles and unplayed recordings by a shared author or narrator when there is a listening history. For you can also find other titles by that author. Open Library ratings appear only when both an average and a count are available.
- The server caches a complete snapshot in memory for five minutes. Refresh requests are coalesced for ten seconds. If a page fails, the previous snapshot remains marked stale until a successful sync or server restart. If progress alone is unavailable, browsing still works.
- GET `/api/v1/library/books` returns the household snapshot. Add `?refresh=true` for manual refresh. GET `/api/v1/library/books/{id}/cover` requires membership in the snapshot. GET `/api/v1/bookmarks` lists saved records. POST to the same path with a book and a boolean save flag to add or remove one.
- Run `python3 tests/collection_smoke.py` after building the server and web client to exercise pagination, covers, shared bookmarks, filtering and partial outages against a loopback fixture.

## Soulseek and AudiobookBay

Use the [two-source Request stack](../deploy/arcane-soulseek.compose.yaml) in the existing Request project. Follow the [qBittorrent and library setup](AUDIOBOOKBAY.md) first. Keep the same project and request-data volume. The separate [Audiobookshelf example](../deploy/audiobookshelf.compose.yaml) uses public DNS forwarders and a shared library label. Use a working LAN resolver instead when you need local DNS. Confirm paths and back up existing data before recreating either service.

- Set SLSKD_URL to the slskd base URL reachable from Request and SLSKD_API_KEY to the raw key with search and transfer access. These map to REQUEST_SLSKD_URL and REQUEST_SLSKD_API_KEY. Prefer HTTPS. Keep keys private.
- The example enables REQUEST_ENABLE_SLSKD_DOWNLOADS (default false) and sets REQUEST_SLSKD_INBOX (default unset) to /soulseek. The external SLSKD_VOLUME defaults to stereo_stereo-slskd and must be slskd's completed downloads volume. Mount it read-only. Check UID 10001 can read completed folders. Keep the default slskd layout of containing folder followed by file name. Custom subdirectories and renamed files can prevent import.
- Simple search uses Open Library for book records and covers where available. Enter a title, author or **It by Stephen King**. The last form sends separate title and author fields. In simple search, **Download** starts a recording search. Use it for recordings you have permission to download and, if torrents are enabled, share. qBittorrent can seed while downloading.
- The server tries enabled Soulseek searches with author, title and audiobook, then author and title. It prefers a single M4B within a matching result set. AudiobookBay is a fallback when enabled. Matching requires a distinct title and author. If these checks reject a recording, inspect **More options**. This also works when metadata lookup is unavailable. In Advanced settings you can disable a source or restore other integrations.
- New book-based imports go under the configured import directory as **Author/Title/0001.ext**, followed by additional numbered files when applicable. Existing imports and manual release selections retain their original layout. Author and title folder matching cannot distinguish every edition.
- **Downloads** offers Search again, Restart and Remove. Restart asks the client to requeue the recording and may reuse progress. Remove cancels active transfers submitted by this version of Request, hides the job on success and leaves imported books alone. Removing a finished entry clears history from view. Older jobs have no ownership evidence, so manage those transfers directly in the client. Verification and import cannot be interrupted.
- slskd partial cleanup uses the incomplete files endpoint for the specific peer and remote path. The slskd service needs SLSKD_REMOTE_FILE_MANAGEMENT=true and a key with write access. This broadens file management permissions for other authorized API clients too. Enable only on a private trusted service. If cleanup cannot be confirmed, check slskd before clearing the error. No writable inbox mount is needed.
- qBittorrent can delete a torrent payload as a unit. Request checks the hash, configured save path and stopped state, then requests file deletion only when every listed file is incomplete. Mixed payloads stay on disk with a warning. Restart keeps files. Avoid sharing download paths with other torrent clients.
- Open **Settings → Advanced settings** to check slskd login. Search by title and author. Inspect the matched files for missing chapters, other works or split discs. Each result represents one peer and directory. Ranking uses folder names, file types, sizes and peer availability. **Include other audio** reveals lower-confidence matches. Up to 100 folders are displayed. Search responses cannot prove a book is complete.
- Only confirm a selection you have permission to download. Anyone with LAN queue access can start transfers. GET /api/v1/soulseek?q=title returns grouped matches. POST /api/v1/soulseek accepts only a recent result id and authorized=true. Results expire within 30 minutes or on restart. Confirmed peer and file manifests persist in SQLite for retries. Protect backups accordingly.
- **Downloads** shows bytes, speed and the next queued file's position when reported (checked at most once per minute per job). Keep slskd transfer history until import finishes. Completed files are size checked, hashed, copied with digest verification and probed before publication. This checks local copy integrity. It does not authenticate peer content. Originals stay in slskd. Inspect duplicate filenames from different peers before retrying.

Run python3 tests/soul_smoke.py after cargo build. The loopback test covers ranking beyond 60 songs, unsafe paths, authorization, deduplication, restart, queue position, audio validation, chapter order and shelf confirmation. The browser test in tests/ui_smoke.py checks mobile layout, tab reuse and restoring providers.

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

Open [Request](http://127.0.0.1:8787) on the host. Check **Settings → Catalog providers** for configuration status. In **Browse → All sources**, submit a title and choose **Compare releases**. Use **Include Soulseek** to also send that search to slskd. Search by a ten-character ASIN to include Audnexus. Provider errors appear alongside successful results. An enabled provider may still be unreachable.

## Optional providers

Switches default to false and credentials and service URLs default to empty. Configure secrets on the server. Use service addresses reachable from inside the container. Exclude user information, query strings and fragments. Redirects are disabled. Search terms go to the selected services.

| Provider | Server variables | Behavior |
| --- | --- | --- |
| Prowlarr | `REQUEST_PROWLARR_URL`, `REQUEST_PROWLARR_API_KEY` | Base URL, audiobook category 3030. See [Prowlarr search](PROWLARR.md) |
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

## Book discovery in simple view

- Trending uses Open Library's daily list. New releases selects English works first published this calendar year. These are book discovery shelves. Audio availability and edition dates can differ. Select an author for their catalog. For you uses the current listening author, falling back to the household queue.
- GET `/api/v1/books/browse?shelf=trending`, `?shelf=new` or `?shelf=author&author=Stephen%20King` returns up to 24 works. Successful shelves are cached in memory for 30 minutes. Classics remain available during outages.
- Book details uses Open Library covers and summaries plus matching editions from enabled metadata providers. Narration, duration and series describe the displayed catalog edition. The selected recording may differ.
- The simple results check Audiobookshelf for playable matches. One-click jobs deduplicate by normalized title and author across peers and clients. The worker rechecks the configured library before starting a transfer. A missing library connection is not evidence of availability.
- Automatic selection excludes music indicators, samples, visible chapter gaps and inconsistent numbered totals. A peer can omit unnumbered or trailing chapters without any visible gap. Inspect the file list in More options if completeness matters.
- AudiobookBay caches successful searches for three minutes. Search diagnostics distinguish connectivity, upstream throttling, blocked pages and unrecognized markup in More options. Only limited same-host HTTPS redirects are followed.
- See [queue controls](QUEUE.md) for pause, resume and the opt-in automatic recovery policy.

## Household browsing and download alerts

Use a title, “It by Stephen King”, “a scary Stephen King audiobook under 10 hours” or “books narrated by Sam Reader”. Simple search recognizes genre, narrator and length phrases locally without requiring an AI service. A request with only a narrator or length searches the synced library. Genre searches use Open Library subjects, with any remaining name as an author. For narrator or duration filters, Request checks up to four external candidates against matching title and author metadata. Unknown runtimes do not qualify for duration limits. These filters describe a catalog edition. A different recording can be selected during acquisition or recovery.

- `GET /api/v1/books/browse?shelf=genre&genre=horror` accepts an optional author. Open Library availability and subject labels vary.
- `GET /api/v1/books/author?name=Stephen%20King&page=1` returns matching works by page, with a biography when a unique exact profile is available. Same-name authors can share results. Missing titles use the synced library's title and author, so alternate spellings can appear missing. Series ordering and possible gaps use numbered library entries. Checking a gap starts a search only.
- Library shelves use listening history, shared genres, authors and narrators. Weekend listens are five to twelve hours. Next in a series requires the immediately preceding library volume to be finished.
- Automatic selection favors single M4B recordings and screens compact track numbers and common music labels. Restart resets the stall clock. In simple view use Manage download for the timeline, alternate searches, restart and removal. Removal still requires confirmation.
- On HTTPS or localhost, open Settings to install Request where supported and opt into household completion and failure alerts. Alert titles include book names on this device. An open app or tab must receive the queue change. There is no background push server. On a plain HTTP LAN address use Downloads for status. The service worker only handles notifications and does not cache audiobooks, pages or API data.

## Home, Library and Downloads

Use the search field from any tab, or select its magnifying glass to browse books. Settings stays behind the gear. The Library groups recordings with matching normalized title and author, prioritizing recent listening. Select **All recordings** in a book preview to choose a different narrator. Filtering can find an alternate narrator directly. Different known authors stay separate. Grouping changes the display only and never deletes underlying files or import history.

Cover images use the synced library where possible, then matching catalog artwork and bundled classic covers. A readable title remains when artwork is missing. Refresh Library to retry previously missing art. Search and shelf reads retry once on temporary outages. Download submissions need an explicit retry.

## Soulseek connection check

Use **Settings → Advanced settings → Server connections → Test Soulseek**. Request checks the configured slskd base URL at `/api/v0/server` using the server-side API key. The check does not start a search or download. It shows the status code when access fails and omits upstream response bodies. A successful API response can still report a disconnected Soulseek account.

For HTTP 401 check that Arcane passes the slskd API key into Request. For HTTP 403 check key permissions and any reverse proxy restrictions. For HTTP 404 verify the base URL excludes the API suffix. If the server responds with HTML, check the proxy and base path. Keep the API key out of browser URLs and shared logs.

## Returning to discovery

When a feed has multiple pages, Request supplements page one with a rotating
page from pages two through eight. New at home checks both popular and
recent releases every four hours on demand and verifies home release dates.

The browser remembers up to 24 featured IDs per rotating shelf. A new page
load favours titles that have had less exposure. The newest home release
stays first. Navigation within the app keeps the same history snapshot.
Top tens, personal lists and recent library additions retain their order.
Clearing browser storage resets this history.

## Household picks

Home shows a different themed collection each UTC day. Other shelves appear
only with qualifying titles. They use the local catalogue and the current
library. Picks favour genres and authors from watched titles, listening,
and subscriptions. Hiding a title excludes it and lowers the weight of its
genres and author when its metadata is available. The outside-your-taste
row looks for unseen titles with no overlapping preferences. Adaptations
use editorial book, author and TMDB matches. The book comparisons are staff
opinions. Surprise me opens a linked title, with optional mood and runtime
limits. An unknown runtime cannot satisfy a time limit.

Cards that become at least half visible on discovery shelves are sent in
batches to `POST /api/v1/cinema/insights`. The next page load uses the
household snapshot from `GET /api/v1/cinema/insights` alongside browser
rotation. Clearing browser storage resets only the browser portion.
Impressions affect discovery order without marking anything watched.

Last month's shelf uses the previous UTC calendar month and the earliest
known digital, disc or broadcast date. It excludes seen and watched titles.
The 4K shelf tracks Request-managed 2160p copies linked in Jellyfin within
30 days. Older installations use the creation date for the initial import.
Critic comparisons need Rotten Tomatoes data from MDBList or OMDb and at
least 100 TMDB votes. A catalogue worker starts after one minute, then
checks up to six movie or series entries per pass with a two-minute time
budget and a fifteen-minute pause. It uses existing provider credentials.
