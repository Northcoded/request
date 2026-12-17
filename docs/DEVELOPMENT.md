# Current implementation

Open Library book/work search is the first live catalog adapter. Results are **not verified audiobook editions**. Covers load directly from Open Library; no API keys needed. The search endpoint has a global one-request-per-second throttle and fixed upstream host. Authentication, durable metadata caching, narrator/edition enrichment, library matching and acquisition remain pending. Keep the preview on a trusted LAN. CI must pass before GHCR stable is updated.

## Sign-in while developing
Request is locked until [Pocket ID](POCKET-ID.md) is set up. On your own computer use `REQUEST_AUTH=off` with a loopback `REQUEST_BIND`.
