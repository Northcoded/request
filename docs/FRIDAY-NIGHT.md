# Friday Night discovery

Request opens on Home. Movies, TV Shows, Audiobooks and Video Store share a search box. On a phone or a small tablet their menu sits at the bottom, and search, My list, [Downloads](#downloads) and Settings are at the top. Open Audiobooks → Browse for the full book workflow, or bookmark `/?view=books`.

Every tab opens with five titles to slide through. The app takes its colour from the one in front, and nothing moves by itself. They are picked once per visit.

**Home** starts with what is going on in the house: what is on its way, what Request got that nobody has watched yet, the audiobook someone is in the middle of, and My list. Its five titles are one of everything: something ready to watch, something new at home, something new in Jellyfin, a show and an audiobook. The other tabs are there to look around. Movies and TV Shows each have a top ten, TMDB's trending list of the week in its own order. It appears once that list has ten titles.

## Enable online discovery

Set `TMDB_READ_TOKEN` in the private Arcane project environment to the **API Read Access Token** from [TMDB settings](https://www.themoviedb.org/settings/api). Add the following entries to the existing Request service, retaining its other settings and mounts.

```yaml
environment:
  REQUEST_TMDB_TOKEN: "${TMDB_READ_TOKEN:-}"
  REQUEST_ENABLE_CINEMA: "true"
  REQUEST_JELLYFIN_URL: "${JELLYFIN_URL:-}"
  REQUEST_JELLYFIN_API_KEY: "${JELLYFIN_API_KEY:-}"
  # Optional authenticated direct-play preview; see PLAYBACK.md.
  REQUEST_ENABLE_IN_APP_PLAYBACK: "${REQUEST_ENABLE_IN_APP_PLAYBACK:-false}"
```

Redeploy an image built from this change. Both integrations are optional.

* An absent or empty `REQUEST_TMDB_TOKEN` disables online movie and series discovery. The server uses the token as a bearer credential for fixed TMDB endpoints. TMDB receives title searches of two or more characters, including book queries typed into universal search. The browser requests artwork directly from TMDB. Results use en-CA. Consult [TMDB's terms](https://www.themoviedb.org/api-terms-of-use) before use. This product uses the TMDB API but is not endorsed or certified by TMDB.
* `REQUEST_ENABLE_CINEMA` defaults off. Setting it to `true` enables **household-wide** Jellyfin catalogue access with the existing server key. Every Request user can see returned titles and images irrespective of individual Jellyfin viewing restrictions. Leave off for restricted libraries. Use a trusted private deployment if sign-in is disabled. The Jellyfin base URL must work for the server and browser. Use HTTPS or a private IPv4 HTTP address at the site root. Opening an item uses the browser's own Jellyfin session.
* Matching uses provider IDs and media type. Beyond the first library page, Request checks lightweight ID-only pages in the background and adds confirmed Jellyfin links without downloading full item details. Use Load more to browse additional full library pages. **My list** is kept on the server, so everyone who opens Request sees the same one. What a browser had saved by itself before moves in once. The list doesn't download anything or hold on to files. `GET /api/v1/my-list` returns it, and `POST` with `{"title":{…},"save":true}` or `false` changes it. Only what a card shows is stored, with pictures from TMDB or Request itself.
* Opening a title makes no transfers. The optional movie request flow below replaces the manual setup button for dated movies. The manual panel remains available in Settings.

## Title pages

Opening a movie or series with a TMDB ID adds its cast, director or creators, runtime, Canadian or US certificate, trailer and related titles from TMDB. Choosing a person shows what they are known for. The page opens first and the rest fills in. Hovering over a title starts loading it early.

Set `OMDB_API_KEY` in Arcane and pass it to the container as `REQUEST_OMDB_API_KEY: "${OMDB_API_KEY:-}"` to add IMDb, Rotten Tomatoes critic and Metacritic scores. Without it, only the TMDB score appears. A free key allows 1,000 lookups a day. Request remembers the scores of a new title for a day and of an older one for a month, and waits 15 minutes after a refused key or a used-up allowance. OMDb accepts its key only in the address, so keep outbound URL logging off.

OMDb often has nothing but IMDb's score, above all for series. A free MDBList key brings Rotten Tomatoes, Metacritic and Letterboxd in one lookup, along with [ages](#ages) and the days a movie comes home. Make one under Preferences → API on [mdblist.com](https://mdblist.com/preferences/#api), set `MDBLIST_API_KEY` in Arcane and pass it on as `REQUEST_MDBLIST_API_KEY: "${MDBLIST_API_KEY:-}"`. Where both have a score, MDBList's counts. Awards and box office still come from OMDb, and either key works alone. A free account allows 1,000 lookups a day. Request remembers each title for a week at most, as MDBList asks of households, and when the allowance is used up it leaves MDBList alone for as long as that asks. MDBList takes its key in the address too.

TMDB lacks the title lettering of some titles. A free key from [fanart.tv](https://fanart.tv/get-an-api-key/) fills those in: set `FANART_API_KEY` and pass it on as `REQUEST_FANART_API_KEY: "${FANART_API_KEY:-}"`. Personal and project keys both work. fanart.tv is asked only when TMDB has none, English lettering comes first, and series are found by their TheTVDB number. The server fetches the picture once from assets.fanart.tv, cuts away the empty space, and keeps it in the `covers` folder of the data folder. The page never contacts fanart.tv.

The same key brings three more kinds of pictures, where fanart.tv has them:

- **The real disc.** While a movie is on its way, its disc spins over the picture on its page and on its case under Downloads, with a ring for how far it is. Shows, and movies fanart.tv has no disc for, get one printed with their poster. That works without a key too.
- **A picture for each season.** Choosing a season on a show's page fades its own background in.
- **A character** from the show, cut out, standing in front of the banner. On a phone only on the tabs, because a title's page has no room for it.

One question to fanart.tv covers all of a title's pictures and is remembered for a week. Discs and characters are cut to their outline and made smaller before they are kept. With reduced motion switched on, discs lie still and pictures change at once.

Settings has a check for each key.

Set `GUARDIAN_API_KEY` the same way, with `REQUEST_GUARDIAN_API_KEY: "${GUARDIAN_API_KEY:-}"`, to show the Guardian's or Observer's review: its stars, its own one-line summary, the critic and a link. A developer key from open-platform.theguardian.com is free for non-commercial use. A review appears only when it is certain to be about that title, by IMDb number, or by exact name together with the year. Many older and smaller films have none. Each title is looked up once a day at most, and Settings has a check for the key.

A trailer contacts YouTube's privacy-enhanced player only after someone presses Trailer.

What all of these said is kept on disk, so a title someone opened before opens at once, also after an update or while a service is down. News is fetched behind it and appears on the page by itself. See [Data model](DATABASE.md).

## Ages

With an MDBList key, posters carry the age Common Sense Media gives a title, and a title's page has it as a stamp beside the certificate. Choosing the stamp shows the reasons, as far as MDBList has them: violence and scares, kissing and nudity, language, drinking and drugs, and what other parents say. A link opens the search at commonsensemedia.org, where the full review is.

Common Sense Media has no public API, so MDBList is the source. Where it has no Common Sense age, it works one out from IMDb's parents guide or with AI. Request shows such an age only on the title's own page, as About 12+, and says there that it is an estimate.

**Youngest on the couch** on Movies and TV Shows narrows the page to titles that suit an age, by Common Sense Media's own word. Estimates and titles without an age stay out. It fills the page with family titles from TMDB and filters what is in Jellyfin. The choice is part of the address, such as `/movies?age=5`. It is a filter for whoever holds the phone and doesn't lock anything.

Ages for a whole page cost one lookup per 200 titles and are kept for a week.

## Shelves

- **New at home** holds movies whose first digital or disc release was in the last three months, by TMDB's dates, newest first.
- **Letterboxd's best** takes the best known films of a decade in the order Letterboxd's members rate them. The decade changes every day. It needs the MDBList key.

## Optional offline shortlist

Skip this section for API-only use. For personal use subject to the [IMDb dataset terms](https://developer.imdb.com/non-commercial-datasets/), place title.basics.tsv.gz and title.ratings.tsv.gz in a private working directory. Run `python3 deploy/build_catalog.py /path/to/work --limit 10000` and copy only titles.json into a dedicated directory mounted read-only at `/catalog` in Request. Ensure the container user can read that file. The browser downloads the whole shortlist at startup. It contains no artwork. Never include these datasets in a published image.

## Verification

Run `python3 tests/catalog_smoke.py`. Build the server and web application, install Playwright and Chromium, then run `python3 tests/cinema_smoke.py`, `python3 tests/home_smoke.py` and `python3 tests/ui_smoke.py`. The cinema smoke uses a temporary data directory, a loopback Jellyfin server and browser fixtures for TMDB.

## Book discovery

Home and Audiobooks use the existing Open Library daily trending and current-year feeds. They include works with covers, authors and publication years from 2015 onward, with duplicates removed across rows. These are book suggestions. Request checks for recordings separately when you use Find audiobook. Six handpicked modern favourites remain available if discovery fails. Cover artwork is requested directly from Open Library and may be unavailable. No additional keys are required.

## Request movie

Enable this only for a trusted household with permission to stream the selected sources. With the flag on, each person who can use Request can publish matching cloud movies to the shared Jellyfin library. Keep existing authentication and API keys private.

Add to the existing service environment alongside the discovery and Jellyfin settings above.

```yaml
REQUEST_ENABLE_MOVIE_REQUESTS: "true"
REQUEST_ENABLE_TORBOX: "true"
REQUEST_TORBOX_API_KEY: "${TORBOX_API_KEY}"
REQUEST_ENABLE_STREAM_POC: "true"
REQUEST_STREAM_BASE_URL: "${STREAM_BASE_URL}"
REQUEST_STREAM_MOVIES_DIR: /streams/movies
REQUEST_JELLYFIN_MOVIES_PATH: /data/media/streams/movies
```

The new switch defaults off. STREAM_BASE_URL is the root Request URL reachable by Jellyfin. Both movie directories must refer to the same host folder. Mount it writable in Request and add the Jellyfin-side path to the Movies library. Jellyfin can mount it read-only. A Movies library containing only /data/media/movies will miss its sibling /data/media/streams/movies.

The default source is the first 250 TorBox account torrents. Request can reuse completed files without adding a transfer. Existing cloud imports are protected from remote deletion through Request. To also let Request add new ones, set the following **optional** environment entries with explicitly authorized indexers. An empty list disables wider search.

```yaml
REQUEST_MOVIE_INDEXERS: "${MOVIE_INDEXERS:-}"
REQUEST_PROWLARR_URL: "${PROWLARR_URL:-}"
REQUEST_PROWLARR_API_KEY: "${PROWLARR_API_KEY:-}"
```

MOVIE_INDEXERS is a comma-separated list of up to 20 positive Prowlarr indexer IDs. Settings → Advanced settings → Prowlarr lists the IDs. Use only sources approved for this account. See [Prowlarr search](PROWLARR.md) for how releases are found, checked and ranked. The server submits a single transfer, for a copy TorBox already has or else one it [downloads first](PATIENCE.md). No direct download URLs or indexer credentials go to the browser.

POST /api/v1/movies/request accepts title, year, optional numeric tmdb, optional poll, optional next and an optional [quality](KEEPING.md#picture-quality). Follow-ups with poll=true start a new transfer only when a [download got stuck](PATIENCE.md). next=true rejects the current copy and moves to the next one. Answers include the chosen release, and refusals carry a message and the next option. The server checks existing imports and Jellyfin first, ranks 1080p, 2160p and 720p in that order unless another quality was chosen, requires one matching video and skips samples. It expects the filename to start with the title and year. Short titles with fewer than three ASCII letters or digits require review. A conflicting or ambiguous match stops automation.

Request writes a scoped STRM, refreshes Jellyfin and checks the exact indexed path. The page follows progress for up to eight additional checks. Return to the movie and check again if scanning takes longer. The server asks TorBox for a fresh link and requests a short range through Jellyfin. Only a successful nonempty media response gets verified=true. Redirects are never followed with the server key. A player may still work when this check is inconclusive. This check does not test a specific TV or codec.

Run python3 tests/movie_request_smoke.py after cargo build. Fixtures use loopback services and temporary directories. Browser coverage lives in tests/cinema_smoke.py.

## Title pages

A title's page is built from one TMDB answer and one OMDb answer, plus the film series or the season's episodes when there is one. MDBList adds more scores and the [age](#ages), and fanart.tv lettering where TMDB has none. No other key is needed.

- **One block, one screen.** The film's logo, who made it, the story, the buttons and the ratings sit together on the first screen. Without a logo, the title is set in type. The space stays empty until it is clear which of the two it will be, three seconds at most. Dark logos are turned white.
- **Colour** comes from the strongest hue in the picture, kept light enough to read. A picture without colour gets warm white.
- **Genres** have their own lettering, drawn from open fonts into `web/static/genres.svg`. A genre it doesn't know is set in plain type.
- **Awards** appear between laurels with who gave them and for what: filled for a win, outlined for a nomination. The names come from www.wikidata.org, which needs no key, and are looked up when an OMDb or MDBList key is set. The award OMDb leads with always comes first. If the film's own Wikidata page lacks it, its category is taken from the pages of the people who were up for it. Small awards only show when there is no famous one. Settings has a check for it under Award names.
- Ratings, awards and box office share one dark, see-through box beside the story.
- **Box office** is one stamp with the verdict, earnings and cost. Cinemas keep roughly half of each ticket, so green starts at twice the budget (Hit) and five times is a Smash hit. Red is Fell short below twice, and Flop below the budget itself. In its first 60 days a film that isn't a hit yet says In theatres instead. Neither figure includes marketing, streaming or discs.
- **The cast** comes first below the banner, with TMDB's portraits, followed by the people who made it. Choose someone to see what they are known for.
- **The whole saga** is one shelf whose names are tabs: the film series from TMDB, the worlds a title belongs to such as a shared universe, and a family tree with its originals, sequels, prequels and spin-offs, shows included. Worlds and the family tree come from MDBList and need its key. A world opens around the title on screen and then fills in completely.
- **The trailer** loads from YouTube only after someone presses Trailer.
- **Crew, money and awards** are left out when the source has none.
- **Ratings** name their source and keep its own scale: IMDb out of 10, Letterboxd out of 5, the others out of 100. Up to four fit in one row on a phone. TMDB's score appears only when the others have none. The source marks come from the Simple Icons package and belong to their owners.

## Addresses

The address bar follows what is on screen, so a refresh, a bookmark or a link sent to someone at home opens the same page.

- Titles: `/movie/578/jaws` and `/tv/77/garden-show?season=2`. Only the number matters. The name is there to read.
- Tabs: `/movies`, `/tv-shows`, `/audiobooks`, `/video-store`, `/my-list` and `/settings`. A search adds `?q=`.
- Audiobook side: `/library` and `/downloads`. An open book has no address of its own.

Signing in returns to the address that was asked for.

## How Request looks

The rules live in `web/src/routes/title.css`, with `room.css` applying them to the audiobook side.

- One typeface, Archivo, in bold capitals for headings and names of films.
- Square corners, two-pixel buttons, and thick lines instead of boxes.
- Facts sit between two lines. A state, such as an age rating, the box office or a connection in Settings, is a stamp.
- The colour comes from the picture on screen. Screens without a picture use Request's orange on near-black.

## Downloads

The arrow in the top bar opens one page for movies, seasons and audiobooks, grouped by what is happening to them.

- **On the way:** what Request is working on, with a share of the whole when TorBox, Jellyfin or a download client reports one. **Stop** ends it.
- **Didn't make it:** the reason in plain words. **Try another copy** appears when the copy was the problem, and **Try again** otherwise. Trying carries on when the page closes. Titles [TorBox let go of](KEEPING.md#why-titles-vanish) are marked **Gone**, with **Get it again** and **Clear it out**.
- **Ready:** a wall of posters. Tapping one opens Jellyfin or Audiobookshelf. **Keep** holds on to a movie or season [for good](KEEPING.md#keep). **Manage** under a book has its checks, timeline and history.
- **Waiting for:** movies set to **Get it when it's out**, [TV subscriptions](TV-SEASONS.md#subscribe) and seasons set to **Get it when it's finished**, with the day when TMDB lists it. See [Patience](PATIENCE.md).

Movies and seasons are kept in the `asks` table (schema 25) from the first tap until they are ready or removed from the list. `GET /api/v1/asks` lists them from that table only, so an open page never costs a request to TorBox or an indexer. `POST /api/v1/asks/{id}/again` tries a stopped one once more, and `POST /api/v1/asks/{id}/dismiss` takes it off the list. A request that was cut off, by a restart for example, shows as interrupted after four minutes.

## Books, shows and the other screens

Every screen opens with the same block (`Banner.svelte`, or the title page's own markup): lettering, facts between two lines, words and buttons, and the dark box with a stamp at its foot (`Stamp.svelte`).

- **Shows** chart one season episode by episode from TMDB's scores, with an outline for each episode still to come. They also have a stamp for where they stand: On the air, Between seasons, Coming back, Complete or Cancelled, from TMDB.
- **Books** (`src/books.rs`) are looked up in four parts, so a slow source never holds up the rest. Audible gives the overall and narration scores, the reader and the length. Open Library gives readers' scores. Wikidata gives prizes and the films and shows made from the book, which TMDB then describes. The Guardian gives a review if its key is set. Audible, Open Library and Wikidata need no key. Answers are kept for a day.
- Without a film, a book's stamp is its listening time.
- **Book details** in Settings looks up one filmed book to check all of this.
