# Coming soon

Open **Coming soon** (`/coming-soon`) with **See all** on its shelf. Home, Movies, TV Shows and Audiobooks each have that shelf. The page lists what comes out in the next months, day by day.

* **Movies.** The first day at home in any country, or the day in US theatres when nobody knows one at home yet. **Get it when it's out** [waits for a good copy](PATIENCE.md#get-it-when-its-out).
* **TV shows.** New shows, and seasons that begin. **Follow** gets episodes as they air, from the coming season on. The show's own page can get the older seasons too.
* **Audiobooks.** English, unabridged ones from Audible's public catalogue. First come new books by the 16 authors with the most books in Audiobookshelf, then books by authors who have a best seller right now.

## Audiobooks that aren't out yet

**Get it when it's out** waits for Audible's release date, and reads that again at least twice a week because dates move. **Keep looking** does the same after a download found nothing.

- Until its day nobody is asked.
- From then on Request asks every source that is on, the same way as **Download**: three times a day for three days, once a day for a month, then every three days. After five months it stops and says so.
- The first good recording downloads by itself, and the device that asked gets a notification.
- Two books are never looked up within ten minutes of each other, so indexers see no burst.
- **Waiting for** on Downloads lists them, with **Stop waiting**. A book that shows up in Audiobookshelf stops waiting too.

## What it asks

Movies and shows ask TMDB for a few lists and each title's page, twice a day at most. Audiobooks ask Audible for about a hundred pages every two days, three at a time. No account is used, and nothing about this house is sent except the names of those authors.

- `GET /api/v1/coming/{movie|tv|book}`
- `GET` and `POST /api/v1/books/wait`, `DELETE /api/v1/books/wait/{id}`

Migration 0043 adds `book_waits`.

## Verify

After both builds, run `python3 tests/coming_smoke.py`. TMDB, Audible, LibriVox and Audiobookshelf are stand-ins. The list of audiobooks was also tried against the real Audible. The movie and TV lists haven't been tried against the real TMDB, and neither has a real download on a release day.
