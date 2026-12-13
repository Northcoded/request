# Delivery roadmap and acceptance gates

## M0 — Foundation and specification
Repository layout, AGENTS.md, product/security/architecture docs, toolchain lockfiles, formatter/lint rules, CI skeleton, basic API error contract, environment documentation. No live system changes. Gate: clean build/test in CI.

## M1 — Design system and identity
Implement Svelte shell with mobile/desktop nav, visual tokens, accessibility, placeholder assets legally usable, no false live data. Pocket ID OIDC mock + integration test. Gate: login protected, navigation keyboard-accessible, screenshot checks at multiple breakpoints.

## M2 — Catalog and library awareness
Add typed catalog providers (start with one verified provider per medium); artwork cache and attribution; media identity and provider provenance. Read-only Audiobookshelf/Jellyfin integrations with permission-scoped health checks. Gate: search and availability reconciliation in fixture and optional live test without writing to libraries.

## M3 — Audiobook request MVP
Audiobook title/author/series/narrator/edition UI; persistent requests and approvals, duplicate handling, job-state UI, real SSE. Gate: household member can request a specific edition and see durable state; no fake acquisition.

## M4 — First authorized acquisition adapter
Implement one verified permitted source end-to-end; staged download, complete validation, import policy, ABS scan/reconciliation. Build error, restart and idempotency tests before enabling. Gate: authorized owned/public-domain fixture import succeeds without overwrite or path escape. Add further adapters incrementally (slskd, torrent/Prowlarr/qBit, Usenet, permitted direct) only with proof of capabilities.

## M5 — Video request parity
Direct Radarr/Sonarr/Prowlarr, existing Jellyfin and requests, approval and quality profiles; comparison against Jellyseerr household needs. Gate: controlled end-to-end film + series requests; Jellyseerr remains installed and unchanged until manual transition.

## M6 — Cratedigger/Navidrome music
Audit and document Cratedigger routes, implement scoped versioned auth API if absent in separate PR, adapt music discovery/requests/status. Gate: safe coexistence, no duplicated or conflicting downloader jobs.

## M7 — Optional Ollama and polish
Natural-language discovery, semantic search and preferences with deterministic validation; privacy toggles, accessibility and performance passes. Gate: entire app works with AI disabled.

## M8 — Production hardening
Rootless OCI multi-stage image, Arcane Compose docs, scoped storage, backup/restore, migrations and rollback plan, CI multiarch image, security and chaos tests. Gate: deployment and restore successfully verified on test storage.

## Codex first implementation task
Scaffold Rust Axum + SQLx SQLite and SvelteKit 5 + Tailwind v4 using current compatible stable releases. Add /healthz and /api/v1/health; single-origin dev proxy, typed OpenAPI test endpoint, initial migrations, safe config validation, .env.example, Containerfile, compose.yaml, CI format/lint/unit/web-build. In the web app create a premium shell with 3 responsive breakpoints and **static clearly labeled placeholder cards**; no hardcoded fake 'available' or progress. Verify cargo test/check, npm or Bun typecheck/build, and container smoke test if available. Do not wire real credentials yet.
