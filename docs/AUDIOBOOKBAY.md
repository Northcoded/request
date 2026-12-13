# AudiobookBay optional search

Reference: JamesRy96/audiobookbay-automated (MIT licensed, archived November 23, 2026). Its scraper searches paged posts and offers torrent-client handoff. Request implements only search, independently in Rust.

Enable by setting `REQUEST_ENABLE_AUDIOBOOKBAY_SEARCH=true` on the Request container. The default is disabled. All sources includes a separate read-only listing section and the Catalog adds an AudiobookBay filter. The endpoint is `GET /api/v1/audiobooks/audiobookbay?q=...` and responds with title, source URL, optional cover and basic details. No download, torrent-client transfer, infohash processing or automatic acquisition occurs.

The adapter uses a fixed HTTPS source host (audiobookbay.lu), does not follow redirects, rejects off-host detail links and cover URLs, allows only one search every three seconds per process, limits HTML responses to 1.5 MB and search results to 30 cards. It does not accept a user-defined source URL. Scraped HTML is unstable; test from the deployed container because the host may be unreachable or may change structure. Rights and availability are not verified. Make no promises about copyright permissions.

Future work: user authentication; rights-aware source selection; metadata and edition matching; dedicated qBittorrent integration only after security review. Avoid directly importing Python, magnet generation and filesystem layout assumptions from the archived project.
