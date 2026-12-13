# AudiobookBay search and approved downloads

Set REQUEST_ENABLE_AUDIOBOOKBAY_SEARCH=true to include external listings in All sources and unlock the AudiobookBay filter. Search is off by default. Enable it under Settings → Search preferences as well. The adapter queries audiobookbay.lu over HTTPS, rejects off-host detail links and redirects, and allows one search every three seconds. An upstream layout or domain change can interrupt discovery.

## Download an approved recording

1. Follow [the acquisition setup](PIPELINE.md) with the LAN queue and acquisition switches enabled, read-only completed download inbox, separate import volume, Audiobookshelf library and qBittorrent connection. Check permissions for both downloading and seeding. Every device with access to the queue can start approved transfers.
2. In the server source catalog, add the optional field `"audiobookbay": "https://audiobookbay.lu/example-listing/"` to an authorized qbittorrent entry. Replace the example with the exact listing link. Keep the approved recording key, rights, v1 hash, ordered file paths, byte counts and SHA-256 checksums. Use the publisher's or owner's trusted manifest. Only one entry may claim a URL. The URL must be HTTPS, on the configured host, with no query. Fragments and trailing slashes are ignored.
3. Recreate Request with the updated catalog. Search for that listing and select **Download via qBittorrent**. Check Activity for progress, verification, import and the final library link. Existing library matches skip download. Identical repeated submissions share the job. A different active request for the same key produces a conflict. Manual retries retain the original selection. The separate opt-in same-recording fallback policy still applies.

The app matches listings to the approved catalog. It does not extract arbitrary magnets from listing pages. The approval endpoint accepts only a listing URL and never fetches it. The server supplies the complete source record. Without an approved entry the listing remains an external link.

## Verification

Run cargo build --locked, then python3 tests/pipeline_smoke.py and the browser smoke test documented in [Pipeline setup](PIPELINE.md). Fixtures verify rejection of unapproved URLs and extra fields, selection over a higher-ranked alternate, deduplication, progress across restart, verification and import. These checks use simulated services and do not establish availability of live listings.
