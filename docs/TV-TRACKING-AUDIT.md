# Request code review · TV tracking

Review baseline is main after #61. The review followed TV choices from the Svelte pages through Axum, SQLite, release selection, Jellyfin, notifications and playback. It also checked how the shared request queue, other media and database upgrades behave in automated tests. It did not inspect a live household library.

## Findings addressed in this change

| Finding | Change | Regression check |
| --- | --- | --- |
| A new subscription started at the current or next season. A returning series could leave every older season missing. | Queue earlier seasons once by default. Keep existing subscriptions unchanged. Use a separate one-time order for ended shows. | Repeat the same request and verify no new jobs. Opt out and verify no older seasons are queued. |
| A full pack could overlap episodes supplied by another library. | A bulk order checks actual episode numbers and ranges. The gaps use the normal episode worker and survive restarts. | Supply a double episode covering 1 and 2. Only 3 should be searched. |
| The episode rail hid future dates. The cleanup worker intentionally excluded single episodes. | Show all listed episodes and read household progress independently of cleanup. | Pause one profile at 25% and finish the same item on another. The episode still has a resume link. |
| A count of pending episodes could hide which search failed. | Match individual searches, scheduled retries and lost copies by show, season and episode. | Withhold a release and check for a retry time, then restore it and verify playback. |
| A recovery test could crash between removal of a stale copy and publication of its replacement. | Wait for the replacement row to exist and reach available. | Run the keep smoke test with the recovery worker active. |

## Remaining priorities

1. **Batch progress reads for large libraries.** Home limits concurrent guide calls, but each distinct tracked season can still require a series search, episode list, user list and per-user history reads. Measure cold and warm loads with a 20-season fixture and three profiles. Share a bounded series lookup and user list across seasons and verify partial outages stay visible.
2. **Paginate activity.** The watching endpoint takes 1,000 titles after loading them, and Downloads lists 200 recent requests. Older entries can fall out of those views. The episode guide queries its own matching requests separately. Test navigation past both boundaries before adding larger queues.
3. **Unify refresh ownership.** The main page, cinema view and Downloads each run poll timers. Share the household snapshot and refresh it on changes, visibility and reconnect. Check that switching tabs during a transfer does not start a second poll loop.
4. **Check the real player.** With an authorized sample, follow a show with a partially watched episode. Verify the right Jellyfin profile resumes, a completed episode advances the row, and clearing one item leaves sibling links playable. Loopback playback tests cannot verify a particular Jellyfin client.
