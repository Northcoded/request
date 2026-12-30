# Jellyfin STRM proof of concept

This is an isolated, **opt-in one-movie test**. It does not auto-search indexers, pick TV seasons, import audiobooks, or guarantee seek/resume on every Jellyfin client.

## Preparation

1. Back up the Request SQLite data volume. Keep the current Request deployment on its stable image until the branch passes CI and you approve a merge.
2. Create a dedicated empty movie directory outside the existing Movies and Shows roots. For example, if Jellyfin already sees a read-only media parent at `/data/media`, create `streams/movies` under that parent on the host and add `/data/media/streams/movies` as a second folder in the existing Movies library. Keep the original folder. Set `HOST_REQUEST_MOVIES` to the host directory and `JELLYFIN_MOVIES_PATH` to the Jellyfin directory. Only Request mounts that directory read/write as `/streams/movies`. Never insert a grouping directory called Request under Shows. Jellyfin may identify it as a series. TV has its own folder. See [TV seasons](TV-SEASONS.md).
3. In Arcane's private environment configure `TORBOX_API_KEY`, `JELLYFIN_API_KEY`, `JELLYFIN_URL`, `STREAM_BASE_URL`, `HOST_REQUEST_MOVIES`, `JELLYFIN_MOVIES_PATH`. The Jellyfin API key must permit library refresh and item lookup.
4. Set `ENABLE_TORBOX=true` and `ENABLE_STREAM_POC=true` only after reviewing the experimental permissions. Start with a small self-produced or otherwise explicitly authorized movie torrent known to be cached in TorBox.
5. The `STREAM_BASE_URL` is the URL that Jellyfin's container can reach Request through. HTTPS through your Caddy reverse proxy is recommended; for an explicitly private LAN, `http://<private-server-IP>:8787/` is accepted. This is **not** necessarily the Pocket ID `REQUEST_PUBLIC_URL`.
6. `JELLYFIN_MOVIES_PATH` must be the **path inside the Jellyfin container** where the same movie directory appears. It can differ from `/streams/movies`, which is the path inside Request.

## Publish from Settings

Open **Settings → Jellyfin · Test a cached TorBox movie** after enabling both flags and configuring TorBox. Any signed-in household user with access to Request can use this experiment. Use an isolated instance if access should be narrower.

For a previous movie transfer, choose **Check files**. Otherwise enter a title, the 40-character info hash and your permission details, confirm authorization and choose **Add cached torrent to TorBox**. This submits a remote transfer. If it is still preparing, check its files again later. Select the full movie, verify the year, then choose **Add to Jellyfin**. **Check library** verifies indexing. Only use **Rescan Jellyfin** if a refresh is necessary. Reloading lists returns up to 100 recent transfers and 50 published or attempted movies without playback credentials.

## API workflow

- Submit one authorized 40-hex infohash via `POST /api/v1/debrid/transfers`: `{"title":"My test movie","media_type":"movie","hash":"<40-hex-infohash>","rights":"Authorized test media","authorized":true}`. The adapter asks TorBox for a cached-only download, with `seed=3` to avoid remote seeding.
- Poll `GET /api/v1/debrid/transfers/{id}` until it reports `ready` and shows file IDs. The POC does **not** choose ambiguous files automatically.
- Publish the approved file using `POST /api/v1/stream-poc/movies`: `{"transfer_id":1,"file_id":7,"title":"My Movie","year":2024,"authorized":true}`. Its title and year must match the selected video filename, which must be at least 10 MB.
- Request writes exactly one `.strm` file into its own new title folder, each with one unpredictable, revocable `/stream/<token>` capability. No session, API key, or TorBox CDN link is embedded in the STRM file.
- Request calls Jellyfin `POST /Library/Refresh`. `GET /api/v1/stream-poc/movies/{id}` checks Jellyfin `GET /Items` and reports `available` only when the file and its numbered folder match. Use `POST /api/v1/stream-poc/movies/{id}/refresh` if scanning has not completed.
- `DELETE /api/v1/stream-poc/movies/{id}` removes only that Request-owned STRM file and revokes its playback token. It never deletes the TorBox item or other media.

## Playback and security

Jellyfin requests `GET` or `HEAD /stream/<43-character-token>` without a Pocket ID cookie. Request hashes the token and verifies it authorizes *exactly one* stored file ID. It then streams that file from TorBox to Jellyfin itself. The token can be revoked by removing the movie.

TorBox puts the account's API key inside every download link. Request therefore never redirects to a link, returns it or logs it. The link stays on the server and is reused for up to two hours, so seeking doesn't use up TorBox's request limit.

- `Range` requests are passed on, so seeking works without the player following redirects.
- If TorBox drops the connection, Request reconnects and carries on from the same byte.
- Links must use HTTPS and resolve only to public addresses. Every redirect is checked the same way.
- All video traffic passes through the machine that runs Request: once down from TorBox and once out to Jellyfin.

The raw token is a bearer capability; protect `.strm` files and access logs. Prefer HTTPS when playback crosses a trusted LAN boundary.

## When a movie doesn't become playable

A movie stays "Waiting for Jellyfin" while the scan runs. After that, Request names the step that failed:

| Message | What to check |
| --- | --- |
| Jellyfin hasn't added this movie | The Movies library must include the folder in `REQUEST_JELLYFIN_MOVIES_PATH` |
| Jellyfin didn't answer Request | Jellyfin's address and API key |
| Request's file for Jellyfin is missing | The streams folder and its permissions |
| TorBox isn't sending this file | Check again, or try another copy |

Request offers another copy only when the copy itself is at fault.

## Check the byte ranges

Request uses [TorBox's single-item lookup](https://api-docs.torbox.app/docs/torrents) with `mylist?id=…` and passes the key only on the server-side download request as a query parameter. Keep outbound URL logging off. Do not paste signed links into support tickets.

After publishing one movie, run this on a trusted host with access to its file. Use the same base address as the private Arcane setting.

```sh
python3 deploy/check_stream.py "$STREAM_BASE_URL" "/path/to/published/movie.strm"
```

The check requests the first and last KiB through Request. It requires HTTP 206 and matching byte offsets and size, and never prints the playback token. It cannot verify a particular player or saved progress.

## Actual Jellyfin acceptance test (manual, not completed by CI)

Using one authorized movie, first verify the file appears as a Movie in Jellyfin after the refresh; open it from the actual household device, play for a minute, seek forward and backward, stop, reopen, resume, and check duration. Repeat with one direct-play client and one client needing transcoding. Examine Request and Jellyfin logs for range behavior without printing tokens or secrets. Confirm removing the movie removes only that STRM entry after a Jellyfin scan.

## Status / known gaps

- This branch only proves single-file STRM publication and the *server-side* streaming contract in fake tests. Real Jellyfin playback, seeking and resume are **unverified**.
- Status values are `preparing`, `available`, `repairing`, `failed` and `removed`. `repairing` flags a missing or unavailable stream; automatic alternative-release search is not implemented.
- Torrent cache-only acquisition is implemented. NZB/Usenet, complete seasons, richer movie matching, scheduled health repair, automatic offline downloads and full video catalog browsing are not implemented.
- Removing a `.strm` never removes the TorBox remote file. Remote transfer deletion remains an explicit separate operation.
- Existing audiobook pipeline, Pocket ID routes and primary Jellyfin libraries are not modified.

## Verification gates

Run `cargo fmt --all -- --check`, `cargo clippy --locked -- -D warnings`, `cargo test --locked`, `cargo build --locked`, all `tests/*_smoke.py`, and `cd web && npm ci && npm run check && npm run build`. The fixture tests require only loopback mock services. CI success does not prove live TorBox or Jellyfin compatibility.
## Playback checks and replacement

Before Request publishes an available state, it checks the local STRM token, the matching Jellyfin path and a ranged read of the first 1,024 bytes of every distinct source file. Each read has a 15-second deadline. A short response, wrong range or text error page fails the check. A successful range confirms delivery at the start of the file. Codec support, the rest of the file and client playback still depend on the player and server.

On playback, Request tries a fresh signed link before treating a refusal as a source failure. A fresh file URL returning 403, 404, 410 or a successful text error page can trigger the existing replacement queue, including when resuming a dropped connection. Rate limits and general service errors do not request another release. Automatic replacements share the existing limit of six playback requests per hour. When a different release is needed, restart playback after the new copy is ready. Byte positions cannot be transferred between encodes.

The watch-history worker checks up to four older ready links per pass once they are at least an hour old. It can update Jellyfin IDs after a rescan, reject conflicting metadata and flag missing or changed STRM files. These checks do not play the media. An unavailable Jellyfin server or an inconclusive page scan leaves ready links unchanged.

## Verification and lookup

Season preflight checks up to three files concurrently across all seasons.
A failed check cancels outstanding work for that season. Request remembers
Jellyfin page locations for up to 50,000 STRM filenames in memory. A page
hint still requires live validation and a miss falls back to paging. Clients
can share provider ID pages for 30 seconds. Playback progress and text
searches bypass that cache.
