# Friday Night discovery

Request opens on Home. Movies, TV Shows, Audiobooks and Video Store share a search box. Open Audiobooks → Browse audiobooks for the full book workflow, or bookmark `/?view=books`. Downloads and Settings are still available from the top bar.

## Enable online discovery

Set `TMDB_READ_TOKEN` in the private Arcane project environment to the **API Read Access Token** from [TMDB settings](https://www.themoviedb.org/settings/api). Add the following entries to the existing Request service, retaining its other settings and mounts.

```yaml
environment:
  REQUEST_TMDB_TOKEN: "${TMDB_READ_TOKEN:-}"
  REQUEST_ENABLE_CINEMA: "true"
  REQUEST_JELLYFIN_URL: "${JELLYFIN_URL:-}"
  REQUEST_JELLYFIN_API_KEY: "${JELLYFIN_API_KEY:-}"
```

Redeploy an image built from this change. Both integrations are optional.

* An absent or empty `REQUEST_TMDB_TOKEN` disables online movie and series discovery. The server uses the token as a bearer credential for fixed TMDB endpoints. TMDB receives title searches of two or more characters, including book queries typed into universal search. The browser requests artwork directly from TMDB. Results use en-CA. Consult [TMDB's terms](https://www.themoviedb.org/api-terms-of-use) before use. This product uses the TMDB API but is not endorsed or certified by TMDB.
* `REQUEST_ENABLE_CINEMA` defaults off. Setting it to `true` enables **household-wide** Jellyfin catalogue access with the existing server key. Every Request user can see returned titles and images irrespective of individual Jellyfin viewing restrictions. Leave off for restricted libraries. Use a trusted private deployment if sign-in is disabled. The Jellyfin base URL must work for the server and browser. Use HTTPS or a private IPv4 HTTP address at the site root. Opening an item uses the browser's own Jellyfin session.
* Matching uses provider IDs from loaded pages and search results. Load more at the bottom for additional Jellyfin pages. My list is stored on this browser, shared across people using this browser profile. It does not lock items against expiry, download files or sync across devices. Clearing site data clears the list.
* Discovery itself makes no transfers. If the existing cached movie experiment is enabled, Set up cached movie fills in the title and year. The user must still supply a permitted cached source, select the file and publish it. Series acquisition and per-user video resume are outside this change.

## Optional offline shortlist

Skip this section for API-only use. For personal use subject to the [IMDb dataset terms](https://developer.imdb.com/non-commercial-datasets/), place title.basics.tsv.gz and title.ratings.tsv.gz in a private working directory. Run `python3 deploy/build_catalog.py /path/to/work --limit 10000` and copy only titles.json into a dedicated directory mounted read-only at `/catalog` in Request. Ensure the container user can read that file. The browser downloads the whole shortlist at startup. It contains no artwork. Never include these datasets in a published image.

## Verification

Run `python3 tests/catalog_smoke.py`. Build the server and web application, install Playwright and Chromium, then run `python3 tests/cinema_smoke.py` and `python3 tests/ui_smoke.py`. The cinema smoke uses a temporary data directory, a loopback Jellyfin server and browser fixtures for TMDB.

## Book discovery

Home and Audiobooks use the existing Open Library daily trending and current-year feeds. They include works with covers, authors and publication years from 2015 onward, with duplicates removed across rows. These are book suggestions. Request checks for recordings separately when you use Find audiobook. Six handpicked modern favourites remain available if discovery fails. Cover artwork is requested directly from Open Library and may be unavailable. No additional keys are required.
