# Cover credits

The featured books use the actual Standard Ebooks editions, exported from each source SVG to WebP at 560 × 840 pixels. These illustrate the books and do not identify a specific narrator or audio release. The links below include the original artwork credits and project license for each edition.

| Cover | Artwork | Source |
| --- | --- | --- |
| [moby-dick](../web/static/covers/moby-dick.webp) | Albert Pinkham Ryder | [Standard Ebooks](https://github.com/standardebooks/herman-melville_moby-dick) |
| [pride-and-prejudice](../web/static/covers/pride-and-prejudice.webp) | Edmund Blair Leighton | [Standard Ebooks](https://github.com/standardebooks/jane-austen_pride-and-prejudice) |
| [frankenstein](../web/static/covers/frankenstein.webp) | Giuseppe Arcimboldo | [Standard Ebooks](https://github.com/standardebooks/mary-shelley_frankenstein) |
| [alice](../web/static/covers/alice.webp) | Ivan Ivanovich Shishkin | [Standard Ebooks](https://github.com/standardebooks/lewis-carroll_alices-adventures-in-wonderland_john-tenniel) |
| [treasure-island](../web/static/covers/treasure-island.webp) | N. C. Wyeth | [Standard Ebooks](https://github.com/standardebooks/robert-louis-stevenson_treasure-island) |
| [dracula](../web/static/covers/dracula.webp) | Joseph Magnus Stäck | [Standard Ebooks](https://github.com/standardebooks/bram-stoker_dracula) |
| [time-machine](../web/static/covers/time-machine.webp) | Paul Cézanne | [Standard Ebooks](https://github.com/standardebooks/h-g-wells_the-time-machine) |

Search results use provider cover IDs when available. A missing image falls back to typography.

## Open Library covers

`GET /api/v1/books/cover/{id|isbn}/{number}` returns an Open Library cover. Request fetches each one once, five at a time, and keeps it under `covers/` in the data folder. It follows redirects only to `covers.openlibrary.org` and `archive.org`. When a shelf is renewed, its covers are fetched ahead. The folder can be deleted at any time.

The shelves themselves are kept in `shelves.json`. An old shelf is shown at once and renewed behind the scenes.

## My Library and Downloads

For a completed, visible job, Request loads the Audiobookshelf item cover through `GET /api/v1/activity/{job_id}/cover`. The queue must be enabled. The server resolves the item from the job, uses the configured Audiobookshelf token, rejects redirects and serves JPEG, WebP or PNG images up to 4 MB. The browser can cache that response privately for 15 minutes. The server keeps its own copy and checks it again after a day.

The next choices are a previously selected Open Library cover ID in this browser and a matching bundled classic. Request saves up to 300 cover IDs under `request.coverIds.v1`. It does not send the household download history to a public search service. When no artwork matches, the title remains visible.

My Library shows one tile per confirmed Audiobookshelf item ID. Downloads keeps the separate attempts. Run `python3 tests/ui_smoke.py` after the web build to check the fallback chain and `python3 tests/pipeline_smoke.py` after a Rust build for the authenticated image route.

![My Library with sample confirmed imports](library.jpg)

## Persistent TMDB artwork

Responsive shelf images and hero artwork use the Request data directory's shared covers cache. Each size has a separate key. The server accepts only supported TMDB sizes and plain image filenames. It checks image signatures and limits each stored download to 4 MB. After 30 days it refreshes on demand, keeping the previous image available on a failed refresh. When no cached copy is available, the browser can fall back to the original TMDB image.

The shared disk cache grows on demand up to 5 GiB or 120,000 images. One background task checks usage at startup and when write counters indicate a limit may have been crossed. When over budget it removes the oldest files until the exceeded limit is back to 90% (4.5 GiB or 108,000 images). Writes can briefly exceed the budget during cleanup. Preserve the existing data volume to keep artwork across upgrades.

After `cargo build --locked`, run `python3 tests/artwork_bench.py` to compare warm local reads at 4,000 and 52,000 images and verify that 55,000 sparse 100 KiB files are trimmed to 4.5 GiB. This uses a temporary data directory.
