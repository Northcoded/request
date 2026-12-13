# Codex instructions — Request

Read README.md and every relevant document in docs/ before modifying implementation.

## Mission
Build Request, an artwork-first, family-friendly universal media requester for a Bazzite Deck Edition homelab with rootless Podman and Arcane. Preserve the premium hybrid visual direction. This product was previously discussed as "Nexus"; **Request** is its product and repository name. Do not use Nexus in code, UI, packages, service names or docs unless explicitly referring to the former working name.

## Stack
- Rust stable, Tokio, Axum, serde, reqwest, SQLx with SQLite WAL, tracing; keep a modular monolith.
- Svelte 5 + SvelteKit + TypeScript, Tailwind CSS v4, accessible headless component primitives, generated API contracts.
- Server-sent events for progress; OpenAPI for versioned API; no websocket by default.
- Static frontend served by same backend in a single hardened OCI image.
- Podman/Arcane as production target. No privileged container, host-network requirement, or Podman socket mount.
- Local Ollama optional; application must function fully without AI.
- Do not introduce separate databases, Redis, Kafka, microservices, or third-party cloud infrastructure without a written rationale.

## Product
Four domains: movies, TV, audiobooks, music. The first useful vertical slice is an audiobook search-to-request experience plus rich media details; follow docs/ROADMAP.md. Never claim acquisition, playback, download status, availability, compatibility or tests that were not actually verified. Preserve Jellyseerr until parity is tested.

## Data and integrations
- Cratedigger remains an independent JavaScript application: https://github.com/nickmackenzie1/cratedigger . Study actual endpoints/source before integrating. Do not rewrite it or assume a public API exists.
- Existing services: Radarr, Sonarr, Prowlarr, qBittorrent, Jellyfin, Audiobookshelf, Navidrome, slskd, Cratedigger, Pocket ID, Caddy, SearXNG, Ollama.
- Audiobook sources desired: torrent, slskd, direct download, LibriVox and Usenet; design each as optional authorized provider, never assume a Usenet client is configured.
- Canonical IDs for titles, editions and providers are required. Store provenance and correct matching confidence.
- User media directories are outside the app's writable data folder. Scoped mounts, configurable import paths and staging are mandatory. Never delete/overwrite library files without validation and explicit job policy.
- All credentials server-side and encrypted at rest where feasible; never put in client JS or logs.

## Engineering rules
- Write an actionable acceptance test with every feature. Rust unit/integration tests and frontend component/e2e tests where useful.
- Design APIs and database migrations before integrating providers.
- Use accessible semantic HTML, keyboard navigation, reduced-motion support, contrast tests and responsive behavior.
- Provide explicit loading, empty, stale, offline and error states; avoid invented metadata or fake progress.
- Respect upstream API authentication, licensing, attribution, rate limits and cache policies.
- Inbound OIDC via Pocket ID (authorization code + PKCE); don't trust unauthenticated headers. Roles: admin, adult/family, child or restricted if implemented. Validate per-request authorization.
- Outbound URLs: distinguish fixed service endpoints from public third-party discovery. Reject SSRF through URLs, redirects, DNS rebinding and private addresses except explicitly authorized configured LAN integrations.
- Feature flags gate incomplete acquisition integrations and AI.
- Document all environment variables, including safe defaults. No secrets in git.
- CI must check formatting, linting, tests, web build, migrations and basic container build.
- Don't deploy or touch live ARR/Cratedigger/Audiobookshelf services during dev.

## Working method
1. Read docs/PRODUCT.md, ARCHITECTURE.md, SECURITY.md, DESIGN.md, PROVIDERS.md, DATABASE.md, ROADMAP.md, DEPLOYMENT.md.
2. For a task, propose bounded changes and measurable acceptance criteria.
3. Implement only the current milestone, keep working tree focused.
4. Run available tests; if blocked, state why and provide reproducible instructions.
5. Submit reviewable commits/PRs, noting assumptions and unresolved API behavior.

## Visual rule
Discovery feels cinematic like Apple TV, technical controls feel precise like Linear, music browsing feels thoughtful like Roon. Avoid generic ARR control panels, oversized glass effects, excessive blur, and intrusive animation. A premium interface must remain fast on mobile.
