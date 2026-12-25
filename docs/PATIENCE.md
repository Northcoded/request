# Copies that take a while, and movies that aren't out yet

## TorBox downloads what it doesn't have

Request looks for a copy TorBox already has first, because that plays right away. When there is none in any quality, or none in the quality you picked, it has TorBox download one.

- The button fills as the download goes. You can close the page. The device that asked gets a [notification](NOTIFICATIONS.md) when it's ready, and [Downloads](FRIDAY-NIGHT.md#downloads) shows how far it is and how long it needs.
- **Before anything is added,** TorBox is asked what is inside each torrent and how many people share it. A program, a missing episode or a torrent nobody shares rules it out.
- **At least two people** must share it according to the indexer. Copies that five or more people share go first, even before a better picture, because they finish the same day.
- **If a download stands still for 45 minutes,** Request deletes it from TorBox and starts the next best copy. It does that twice at most.
- **If every download slot of your TorBox plan is taken,** Request waits and tries again about once a minute.
- **Stop** on Downloads ends it at TorBox too. A copy already in Jellyfin stays.
- An existing copy stays in Jellyfin until the new one is ready, for example when you switch to 4K.

Request never does this for something nobody asked for, such as a [title TorBox deleted](KEEPING.md#why-titles-vanish). Private trackers are left out, because TorBox has no account there. Only the info hash and public tracker addresses go to TorBox. A tracker address that could hold a personal key stays on the server.

`REQUEST_TORBOX_DOWNLOADS=false` turns this off, so only copies TorBox already has are used. `REQUEST_STUCK_SECONDS` changes the 45 minutes (default 2700) and is meant for tests.

## Get it when it's out

A movie that can't be watched at home yet shows **Get it when it's out** instead of **Request movie**. The day comes from TMDB: the first digital, disc or TV release in any country.

- Until then Request doesn't search at all. Whatever carries the title before that day is a cinema recording or a fake.
- When TMDB has no day, Request starts looking 30 days after the movie reached theatres. **Look now** tries right away.
- From then on it looks three times a day at first, once a day for a month, then every three days. It stops after five months and says so.
- The first good copy is requested like any other, in the quality you picked or the next best.
- Two movies are never looked up within ten minutes of each other, so indexers see no burst.

When a request finds nothing, **Keep looking** does the same for a movie. For a season it uses the [wait for the finale](TV-SEASONS.md). **Waiting for** on Downloads lists them all, with **Stop waiting**.

## Somebody is watching

Request asks Jellyfin what is on before it takes a copy away.

- A new copy waits until nobody has the old one on, paused or not.
- **Done watching** and **Clear it out** refuse while someone is watching.
- If Jellyfin doesn't answer, Request carries on.

## API

- `POST /api/v1/movies/wait` with `{"title":"Dune","year":2021,"tmdb":438631}` and an optional `quality`. `POST /api/v1/watching/premiere/{id}/done` stops waiting.
- `POST /api/v1/asks/{id}/stop` ends a request that is on its way.
- Request answers with `"state":"waiting"` add `message`, `progress`, `eta` in seconds and `phase`. The phase is `metadata`, `cloud`, `stalled`, `checking` or `queued` at TorBox, `line` when its slots are taken, or `watching`. `choice.wait` is true for a copy TorBox downloads first.
- Refusals with `"later":true` can be waited for.
- `GET /api/v1/cinema/title/movie/{id}` has `home` with the day (`on`) and whether it has come (`out`).

## Verify

After both builds, run `python3 tests/patience_smoke.py`. It uses loopback fakes of TorBox, Prowlarr, TMDB, Jellyfin and a push service. A real TorBox download and a real Jellyfin session are manual checks.
