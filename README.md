# Request

**Request** is a self-hosted, family-friendly media discovery and request platform with a cover-led editorial interface.

[Friday Night setup](docs/FRIDAY-NIGHT.md) covers TMDB movie and series discovery, the optional shared Jellyfin catalogue and browser watchlists.

This development branch supports catalog discovery, a shared request queue and opt-in audiobook acquisition. See [setup and limitations](docs/PIPELINE.md) before enabling transfers. See [Discovery setup](docs/DISCOVERY.md) for release comparison, author and series watches, M4B conversion and Ollama suggestions.

![Request Discover with the Dracula spotlight and Standard Ebooks covers](docs/discover.jpg)

[Arcane download setup](docs/AUDIOBOOKBAY.md) · [Cover credits](docs/COVERS.md)

## TorBox experiment

The disabled-by-default TorBox transfer API is an experimental building block, not yet a Jellyfin or Audiobookshelf integration. See [docs/DEBRID.md](docs/DEBRID.md).

## Jellyfin streaming experiment

A disabled-by-default, one-movie TorBox/Jellyfin STRM proof of concept is on the feature branch. This is not complete movie/TV support; see [docs/JELLYFIN-STRM.md](docs/JELLYFIN-STRM.md) for environment, test procedures and known playback limitations.

## Product direction

- Discover and request films, television, audiobooks and music in one place.
- Integrate existing Sonarr, Radarr, Prowlarr, qBittorrent, Jellyfin, Audiobookshelf, Navidrome and Cratedigger where their APIs support it.
- Offer native audiobook edition matching, acquisition orchestration and verified Audiobookshelf import.
- Use Pocket ID for family authentication, local Ollama for optional AI, and Caddy for TLS.
- Ship as a rootless-friendly OCI container for Arcane/Podman on Bazzite.

## Read first

- [AGENTS.md](AGENTS.md) — mandatory instructions for Codex
- [docs/PRODUCT.md](docs/PRODUCT.md) — scope and acceptance criteria
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — boundaries and integration design
- [docs/DESIGN.md](docs/DESIGN.md) — editorial visual direction
- [docs/PROVIDERS.md](docs/PROVIDERS.md) — providers and metadata strategy
- [docs/SECURITY.md](docs/SECURITY.md) — trust boundaries and safe acquisition
- [docs/DATABASE.md](docs/DATABASE.md) — proposed entities and job semantics
- [docs/ROADMAP.md](docs/ROADMAP.md) — milestones and definition of done
- [docs/DEPLOYMENT.md](docs/DEPLOYMENT.md) — intended Arcane/Podman deployment

## Architecture proposal

Rust (Axum/Tokio/SQLx/SQLite) backend, Svelte 5 + SvelteKit + TypeScript frontend, typed OpenAPI contracts, SQLite WAL, server-sent events and a single production web/API container. Avoid separate Redis, PostgreSQL, Kubernetes or external AI dependencies in v0.1.

**Important:** Existing applications must not be modified or replaced during early development. Keep Jellyseerr operational until full feature parity is proven. Integrations and provider access/terms require verification before implementation.

[Offline backup setup and loan expiry](docs/OFFLINE.md)
