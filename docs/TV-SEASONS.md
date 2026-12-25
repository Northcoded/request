# TV seasons and Done watching

Request a finished season from a show's page. Request finds one safe copy of the whole season, adds it to TorBox and publishes every episode to Jellyfin.

## Set up

Movie streaming must already work, and `TMDB_READ_TOKEN` must be set. TV needs its own folder, because Jellyfin keeps movies and shows in separate libraries.

1. Create an empty folder on the host, next to the movies one.
2. In Jellyfin, add that folder to the **Shows** library as an extra folder. Keep the existing ones.
3. Set these and recreate the container. [`deploy/shows.compose.yaml`](../deploy/shows.compose.yaml) has the lines to add.

| Setting in Arcane | Container setting | Default | Meaning |
|---|---|---|---|
| `HOST_REQUEST_SHOWS` | mounted at `/streams/shows` | none | The folder on the host |
| none | `REQUEST_STREAM_SHOWS_DIR` | empty, TV off | `/streams/shows` |
| `JELLYFIN_SHOWS_PATH` | `REQUEST_JELLYFIN_SHOWS_PATH` | empty, TV off | The same folder as Jellyfin sees it |
| `TV_INDEXERS` | `REQUEST_TV_INDEXERS` | empty | Approved Prowlarr indexer IDs. Empty uses `MOVIE_INDEXERS` |

`REQUEST_TMDB_API_URL` is for tests only. It is ignored unless sign-in is off and Request listens on loopback.

## How a season is chosen

- TMDB supplies the episode list. A season that is still airing can be [asked for in advance](#get-it-when-its-finished).
- A release must name the show and the season. Another country or start year in the title means another show. Packs of several seasons count too, but a pack of just this season goes first at the same quality.
- The file list is read before anything is added. It must hold each episode as its own video, with no programs, password notes or archives. Releases without a file list are skipped. Usenet posts are checked after TorBox downloads them.
- One missing episode in eight is allowed, because TMDB sometimes splits an episode that was released as one. The page names what is missing, and a complete copy always goes first.
- After that, the order is the same as for movies.

Episodes need `S01E02` or `1x02` in their names. Anime that only counts episodes from the start of the show won't match.

## Get it when it's finished

A season that is still on the air has **Get it when it's finished** instead of a request button. Request asks TMDB twice a day whether the last episode is out. It searches nothing until then. Afterwards it looks for the full season twice a day, adds it and sends a [notification](NOTIFICATIONS.md) to the device that asked. It stops looking 30 days after the finale and says so.

Everything you're waiting for is at the top of the **TV Shows** tab, and on [Downloads](FRIDAY-NIGHT.md#downloads) with the date of the last episode.

## Done watching

The button appears on anything Request put in Jellyfin. It works at once, without asking again, and you can request the title again later.

- It removes only the files Request wrote. If one was changed, nothing is removed.
- It deletes the TorBox copy, unless another season still uses it or it was in your TorBox library before Request found it.

### Request asks when you've finished

Every ten minutes Request asks Jellyfin what each person has watched. Once a movie or season it added is finished, and nobody else is partway through, it waits 45 minutes and then offers to clear it out. The offer is a [notification](NOTIFICATIONS.md) and a card on Home with **Clear it out** and **Keep**.

- Nothing is ever removed without a tap.
- **Get season 2** clears the season out and requests the next one in the same quality. If that one is still on the air, the button says **Wait for season 2** and Request gets it after its finale.
- **Keep** ends the offer and [holds on to the title](KEEPING.md#keep). If TorBox can't keep it, the offer still ends, unless you mark the title unwatched and finish it again.
- It covers only what Request added. The rest of your Jellyfin library is never offered.
- The Jellyfin key must be able to list users, which every key made under **Dashboard → API Keys** can. `REQUEST_WATCHED_SECONDS` changes how often it asks (default 600). Under 60 it also shortens the wait, which is meant for tests.

## API

- `POST /api/v1/watching/{movie|season}/{id}/keep` declines an offer and keeps the title.
- `POST /api/v1/watching/season/{id}/next` clears a season and gets the one after it. `GET /api/v1/watching` lists it as `next` once the season is finished with.
- `POST /api/v1/shows/request` with `{"tmdb":1,"season":2}`. Add `"poll":true` to follow it, or `"next":true` for the next best copy.
- `POST /api/v1/shows/finale` with `{"tmdb":1,"season":3}` waits for a season to finish. `POST /api/v1/watching/finale/{id}/done` stops waiting.
- `GET /api/v1/watching` lists what Request published.
- `GET /api/v1/checks` tests every connection and folder, as shown in Settings.
- `POST /api/v1/watching/{movie|season}/{id}/done` clears one of them.

## Verify

After both builds, run `python3 tests/shows_smoke.py`. It uses loopback fakes. Playback through a real TorBox and Jellyfin is still a manual check.
