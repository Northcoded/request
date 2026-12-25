# Picture quality, Keep and titles TorBox lets go of

## Picture quality

The right end of a title's main button shows the quality it gets: **4K**, **1080p** or **720p**. Tap it to choose another one.

- **For a new request** it is what Request looks for first. Without a good copy in it you get the next best, and the page says so.
- **For something already in Jellyfin** choosing another quality turns the button into **Get it in 4K**. The copy you have stays until the new one is ready. If there is none, nothing changes.
- Going back to the earlier copy needs no new search, because Request remembers it.
- **Bad copy?** looks for another copy in the same quality first.

**Settings → Picture quality** sets what the household usually wants. It is 1080p until someone chooses. Seasons that wait for their finale keep the quality they were asked for.

The language still counts for more than the picture. A copy with Dolby Vision alone goes last among its equals, because screens without Dolby Vision show it in odd colours.

## Why titles vanish

TorBox deletes a file [30 days after the last download](https://support.torbox.app/en/articles/10333785-why-is-my-download-inactive), by you or by anyone else. Jellyfin still lists the title, but it no longer plays. Audiobooks are not affected, because they are copied to your server.

Request reads TorBox's list every six hours and when someone presses play.

- **TorBox still has the copy in its shared cache.** Nothing happens until someone presses play. Then Request puts the same copy back while the player waits, usually within a few seconds. Jellyfin notices nothing, so watch progress stays.
- **TorBox no longer has it anywhere.** Request looks for another copy by itself, one title every half hour at most. The title shows under **On the way** on [Downloads](FRIDAY-NIGHT.md#downloads). If someone just pressed play, it goes first and everyone's devices hear when it is back.
- **There is no other copy.** It moves to **Didn't make it** with the reason, and the device that asked for it gets a [notification](NOTIFICATIONS.md).

Request leaves these for you to decide, with **Get it again** and **Clear it out**:

- Titles someone here has already watched.
- Titles that vanish a second time after Request replaced them by itself. Pressing play counts as an answer.

If five or more titles and over half of everything are missing at once, Request replaces nothing. That looks like an API key for another account, and Settings says so under TorBox.

Request never plays or re-adds a file only to reset TorBox's clock. TorBox [counts that as abuse](https://support.torbox.app/en/articles/10336778-the-torbox-abuse-system).

## Keep

**Keep** puts a title in [AirLock](https://support.torbox.app/en/articles/15417147-torbox-airlock), TorBox's permanent storage. It is on the title's page, on Downloads, and on the **Finished with…?** card. Tap **Kept** to let it go again.

- AirLock needs a paid TorBox plan, and each plan has a size limit. When it is full, the page says so and the title isn't kept.
- When a kept title gets another copy, AirLock moves along. If the new one doesn't fit, the page tells you it isn't kept any more.
- Seasons from one pack share their files, so keeping one holds on to the whole pack.
- A kept title is never offered for clearing out.
- **Done watching** deletes the files, which frees the space.

## API

- `GET /api/v1/quality` returns `{"usual":"1080p"}`. `POST` the same shape with `2160p`, `1080p` or `720p` to change it.
- `POST /api/v1/movies/request`, `/api/v1/shows/request` and `/api/v1/shows/finale` accept an optional `quality`. With `"next":true,"switch":true` a request only swaps to that quality, or changes nothing. Answers list the best known copy in each quality under `options`.
- `POST /api/v1/watching/{movie|season}/{id}/keep` and `/let-go`.
- `POST /api/v1/watching/{movie|season}/{id}/again` brings back a title TorBox let go of.
- `GET /api/v1/watching` includes `quality`, `kept` and `lost`.

`REQUEST_LOST_SECONDS` changes how often TorBox's list is read (default 21600). Under 60 it also shortens the waits, which is meant for tests.

## Verify

After both builds, run `python3 tests/keep_smoke.py`. It uses loopback fakes of TorBox, AirLock, Prowlarr, TMDB and Jellyfin. The real AirLock, a real expiry and playback after one are still manual checks.
