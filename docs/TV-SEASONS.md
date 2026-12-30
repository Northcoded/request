# TV seasons and Done watching

Open a show and choose how to watch it. **Subscribe** includes earlier seasons by default, catches up with the airing season and follows the show into future seasons. **Get it when it’s finished** waits for one season pack. Seasons that are already complete still have **Request season**. Existing finale requests keep their original behaviour.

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

## Choose how much to get

- **Request season** gets one finished season. Use the numbered season picker to switch seasons.
- **Get all seasons** is a one-time order for regular seasons that have started. Request waits for an airing season to finish. It leaves future seasons alone.
- **Subscribe** includes earlier seasons unless you uncheck **Include earlier seasons when subscribing**. Existing subscriptions stay as they were. Choose **Get all seasons** to add the back catalogue to an existing subscription.
- **Get it when it’s finished** waits for just one season.

Earlier seasons are queued separately, a minute apart. Request skips active season packs and checks Jellyfin before searching. For a partially owned season it queues individual gaps, including when one Jellyfin file covers two episodes. Check **Downloads → Waiting for** to stop an individual season. Unsubscribing leaves those separate orders in place. The limit is 100 queued seasons across the household. A request that would exceed it adds nothing.

## Watch progress and release calendar

**Home → Up next** shows one episode per tracked show, preferring a partially watched episode. It uses the available seasons added through Request and the season currently followed by each subscription. **Resume** opens that episode’s page in Jellyfin. Jellyfin uses the progress of the profile signed in there. Request shows aggregate household progress. If one viewer is partway through, that takes precedence over another viewer having finished. Otherwise a play by any viewer marks it watched. No profile names or user IDs go to the browser.

Open a show and select a season to see episode images, dates, expandable descriptions and status. Open a listed episode, request a missing one, or retry a stopped search. **Try another copy** uses the existing release checks when a failed request has an alternative. Unavailable watch history is distinct from an unwatched episode. These actions never clear a whole season automatically.

**TV Shows → Release calendar** groups confirmed episode dates, finales and home movie releases by local day. This week covers the next six days after tonight. Later premieres appear under Returning soon. Dates come from the configured providers and do not guarantee a copy is available.

## Subscribe

On the airing season, choose the picture quality and tap **Subscribe**. Between seasons the live episode checks start with the next season. The household shares one subscription per show.

- Request checks TMDB about every two hours. It starts with missing episodes of the season on air and only searches for regular episodes whose air date has arrived in UTC. A date doesn't guarantee a release is online yet.
- Request checks the episode number in Jellyfin first, including multi-episode files. It searches the approved TV sources for an individual release and checks the video file against the episode number before writing a playback link. A season pack never replaces individual episodes automatically.
- Subscription searches run one at a time, at least a minute apart. If no good copy turns up, Request tries again every six hours for two days, then daily for four weeks. Each episode has its own timer. A missing one doesn't delay next week's episode.
- **TV Shows → Subscriptions** and **Downloads → Waiting for** show the subscription and the next date when known. Transfers and [notifications](NOTIFICATIONS.md) identify the season and episode. Expand the episode count on a show's page to play or clear an episode. Clearing it leaves the subscription active and won't request it again.
- **Unsubscribe** stops future searches. Episodes already requested or in Jellyfin stay. To change a finale wait into a subscription, stop waiting on the show's page and subscribe. Request won't start a pack while individual episodes are in its folder or on the way.

## Get it when it's finished

Choose **Get it when it’s finished** to wait for just the selected season. Request asks TMDB twice a day whether the last episode is out. It searches nothing until then. Afterwards it looks for the full season twice a day, adds it and sends a [notification](NOTIFICATIONS.md) to the device that asked. It stops looking 30 days after the finale and says so.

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
- `POST /api/v1/shows/all` accepts a numeric `tmdb` and optional `quality`. Pass a `season` to fill just that season. It returns the number of newly queued seasons.
- `GET /api/v1/shows/guide/{tmdb}/{season}` returns episode status by number and an `incomplete` flag for missing Jellyfin data. Use the regular shows request endpoint with an additional numeric `episode` for an individual episode.
- `POST /api/v1/shows/subscribe` with `{"tmdb":1,"quality":"1080p"}` follows a show. Quality is optional. Send `include_previous: false` to skip earlier seasons on a new subscription. Repeating a subscription leaves the earlier orders unchanged. The title response includes `subscribe_from`. `GET /api/v1/watching` returns the subscription with `kind` set to `subscription`, the initial and current seasons, the next date in `last`, and the count of pending episode searches. A published single has `kind` set to `season` and a positive `episode` number.
- `POST /api/v1/watching/subscription/{id}/done` unsubscribes without removing transfers or files.
- `POST /api/v1/shows/finale` with `{"tmdb":1,"season":3}` waits for a season to finish. `POST /api/v1/watching/finale/{id}/done` stops waiting.
- `GET /api/v1/watching` lists what Request published.
- `GET /api/v1/checks` tests every connection and folder, as shown in Settings.
- `POST /api/v1/watching/{movie|season}/{id}/done` clears one of them.

## Verify

After both builds, run `python3 tests/shows_smoke.py`. It uses loopback fakes to exercise both buttons, existing episodes, delayed releases, restarts, the next season, playback, cleanup and unsubscribing. Playback through a real TorBox and Jellyfin is still a manual check.

## Late schedule changes

Migration 0032 gives each subscription an independent cursor for older seasons, starting at its first subscribed season. The worker checks one earlier season at a time, including the last season of an ended series. It advances hourly and waits a day after each complete sweep. A failed lookup retries the same season. This leaves normal new-episode scheduling in place.

The audit compares aired episode numbers against Jellyfin, Request files including multi-episode ranges, previous subscription handoffs and pending requests. Newly discovered gaps use the existing episode queue and its search limits. Previously handled episodes stay recorded so an intentional removal does not start another download.
