# AudiobookBay to qBittorrent on Arcane

To use TorBox instead of qBittorrent, follow [TorBox audiobooks](TORBOX-AUDIOBOOKS.md).

## Choose a recording in Request

The [standalone Arcane stack](../deploy/arcane-bay.compose.yaml) opts into confirmed transfers without a prewritten source catalog. It requires [Pocket ID sign-in](POCKET-ID.md). Everyone who can sign in can authorize transfers and seeding. Only choose recordings you have permission to download and share. Keep server credentials in Arcane.

1. Keep the existing Compose project and data volume. Back up the stopped database before upgrading. The example assumes qBittorrent already mounts `/srv/downloads` as `/data` and Audiobookshelf mounts `/srv/audiobooks` as `/audiobooks`. Create the dedicated folders on the host first.

```bash
mkdir -p /srv/downloads/request-audio
mkdir -p /srv/audiobooks/Request/{.staging,books}
podman unshare setfacl -m u:10001:rwx /srv/audiobooks/Request/{.staging,books}
```

2. Check that qBittorrent can write to `/data/request-audio` and Request's mapped UID 10001 can read the completed files. If the client runs as a different mapped UID, grant it write access on the dedicated download folder only. The shared SELinux label applies to these two dedicated mounts. Keep hidden staging out of Audiobookshelf scans. The output mount contains both staging and books so the final move is atomic. Check that Audiobookshelf can read the published files and scans the parent library. Avoid changing ownership of the rest of the library.
3. In Arcane set `QBIT_URL` (Web UI base URL), `QBIT_USERNAME`, `QBIT_PASSWORD`, `ABS_URL`, `ABS_TOKEN` and `ABS_LIBRARY_ID`. The library ID is the ID of the audiobook library, not a folder path. Use base URLs reachable from the Request container. Use an Audiobookshelf URL also reachable in your browser for item links. Replace the previous example YAML with the standalone file. It omits the optional source catalog and export index mounts. Preserve any existing custom mounts or settings you actually use. Pull the new image and recreate Request.
4. Open search and choose **More options → AudiobookBay**, search again and click **Download via qBittorrent** on the recording. Confirm the permission prompt. Only a result seen by this server in the past 30 minutes qualifies. Earlier work or title requests remain separate. An accepted selection uses a pinned torrent identity and repeated submissions reuse the same active job. The listing must expose one unambiguous 40-character v1 info hash. Redirects, login-only listings and unsupported layouts can prevent resolution. The client uses a hash-only magnet, so metadata discovery depends on available peers and client settings.
5. Check **Downloads**. The worker checks library access and the exact destination, submits the selected torrent with manual save path, and reads progress from qBittorrent. It leaves the original in the client for seeding. qBittorrent controls disk use and seeding. The 20 GB import limit does not limit client downloads. Request skips sidecar files, rejects archives without playable audio, and requires all audio files to finish. It takes a SHA-256 baseline from completed local files and checks it again while copying. This detects copy changes and does not establish publisher authenticity. FFprobe checks the staged audio. Request publishes under `/audiobooks/Request/books`, asks Audiobookshelf to scan, and waits for an indexed item before reporting completion. Existing copies in other folders or other editions may not be recognized. Manage accepted transfers in qBittorrent.

`REQUEST_ENABLE_BAY_DOWNLOADS` defaults to false. It requires LAN queue, acquisition and search enabled plus qBittorrent credentials and `REQUEST_QBIT_SAVE_PATH` (the absolute path in qBittorrent that maps to Request's inbox). Set your own host paths with `HOST_QBIT_AUDIO` and `HOST_REQUEST_OUTPUT`. The manual approval mode below remains available independently. Disable the direct mode only after outstanding transfers finish or restore a valid source catalog before disabling it.

Run `cargo test`, `cargo build --locked`, `python3 tests/bay_smoke.py` and `python3 tests/ui_smoke.py` after building the frontend. These checks use local fixtures and synthetic audio.


Set REQUEST_ENABLE_AUDIOBOOKBAY_SEARCH=true to include external listings in All sources and unlock the AudiobookBay filter. Search is off by default. Enable it under Settings → Search preferences as well. The adapter queries audiobookbay.lu over HTTPS, rejects off-host detail links and redirects, and allows one search every three seconds. An upstream layout or domain change can interrupt discovery.

## Download an approved recording

1. Follow [the acquisition setup](PIPELINE.md) with the LAN queue and acquisition switches enabled, read-only completed download inbox, separate import volume, Audiobookshelf library and qBittorrent connection. Check permissions for both downloading and seeding. Every device with access to the queue can start approved transfers.
2. In the server source catalog, add the optional field `"audiobookbay": "https://audiobookbay.lu/example-listing/"` to an authorized qbittorrent entry. Replace the example with the exact listing link. Keep the approved recording key, rights, v1 hash, ordered file paths, byte counts and SHA-256 checksums. Use the publisher's or owner's trusted manifest. Only one entry may claim a URL. The URL must be HTTPS, on the configured host, with no query. Fragments and trailing slashes are ignored.
3. Recreate Request with the updated catalog. Search for that listing and select **Download via qBittorrent**. Check Activity for progress, verification, import and the final library link. Existing library matches skip download. Identical repeated submissions share the job. A different active request for the same key produces a conflict. Manual retries retain the original selection. The separate opt-in same-recording fallback policy still applies.

In catalog-only mode the app matches listings to the approved catalog. It does not extract arbitrary magnets from listing pages. The approval endpoint accepts only a listing URL and never fetches it. The server supplies the complete source record. Without an approved entry the listing remains an external link.

## Verification

Run cargo build --locked, then python3 tests/pipeline_smoke.py and the browser smoke test documented in [Pipeline setup](PIPELINE.md). Fixtures verify rejection of unapproved URLs and extra fields, selection over a higher-ranked alternate, deduplication, progress across restart, verification and import. These checks use simulated services and do not establish availability of live listings.

## Test qBittorrent without starting a download

Open **Settings → Advanced settings → Server connections → qBittorrent → Test login**. The test uses the same Web UI address, credentials and session as the worker. It reads the application version only. It requires the LAN queue to be enabled. Only the result message reaches the browser.

- If login is rejected, check the Web UI username and password saved in Arcane as `QBIT_USERNAME` and `QBIT_PASSWORD`. Recreate Request after changing its environment.
- If login is blocked, stop retrying and check the Web UI lockout and reverse proxy access settings. A failed login pauses further attempts for one minute in Request. A server lockout may last longer.
- For a missing session, verify `QBIT_URL` points to the Web UI base address, including any path prefix. Keep Web UI authentication and origin checks enabled.
- Check a failed transfer in Downloads after correcting the issue. The worker can refresh an expired session during a read without repeating a transfer submission.

Request reuses successful AudiobookBay searches for three minutes and spaces upstream searches by at least three seconds. A temporary network failure or gateway outage gets one retry. A blocked page, verification challenge, rate limit or retry directive ends the search. Manual selection remains available through the search field and More options. The fixture tests cover parser and client behavior. Live site access depends on upstream availability and the network on the host.
