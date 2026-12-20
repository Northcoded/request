# Threat model and security requirements

## Trust boundaries
Browser/family users are untrusted. Public metadata and acquisition candidates are untrusted. Connected LAN services are trusted only per specifically configured endpoint and credentials. Ollama responses are untrusted text, not executable instructions. Media files and filenames may be malicious.

## Authentication
Use Pocket ID via OIDC authorization-code + PKCE, validate issuer, audience, nonce, state, signature, expiry and redirect URI. Establish secure HttpOnly SameSite cookies with CSRF protections where needed; TLS terminated at Caddy requires explicit configured proxy trust, not arbitrary X-Forwarded-* headers. Session logout/revocation and role checks on every mutation. No zero-password publicly reachable setup mode.

## Authorization
Admin-only: endpoints, tokens, source settings, acquisition choice if restricted, approvals, filesystem config, raw diagnostics. Family: own requests/library links, permitted catalog. Children/restricted roles cannot modify source configuration. Filter private request history per policy. Audit privileged changes.

## Secrets
Do not commit credentials; use environment/secure local config. Protect database and backups. Server-side provider auth only, redact logs and telemetry. Never serve env files, database or source media directories as static assets.

## Outbound network / SSRF
Restrict local integration HTTP to explicit administrator-configured hosts/IPs and optional service DNS names. Public URL fetching checks scheme, DNS, private/link-local/multicast ranges (IPv4 and IPv6), redirect hops, DNS rebinding, timeouts, decompression and response size. No broad bypass to resolve host.containers.internal SSRF issues. Permit Docker/Podman host aliases only as specific configured local integrations. Avoid open proxies.

## Filesystem
Read-only library mounts where possible, dedicated staging and scoped import destination. Reject symlinks, traversal and path escape; do not trust archive filenames. Validate MIME and FFprobe signatures; enforce size/duration limits, safe command argument passing, bounded concurrency. No global chmod 777, root fallback or privileged execution.

## Acquisition policy
Only authorized content/sources; no DRM circumvention or premium-account bypass. User requests are not blanket permission to download from arbitrary sites. Maintain source provenance and an admin policy per adapter.

## AI
No credentials in prompts, no automatic privileged actions from model output, bounded context and rate limits; optional local-only mode with no cloud fallback. Log privacy controls and retention.

## Verification
CI: dependency/license scan, secret scan, Rust lint/test, web typecheck, auth state/CSRF tests, path containment tests, SSRF tests including rebinding and IPv6, malformed media fixtures and integration mocks. No production credentials in test fixtures.

## Opt-in remote streaming capabilities

The experimental Jellyfin STRM flow uses randomly generated 256-bit path tokens for GET/HEAD only. Only SHA-256 token digests are stored in SQLite; the original bearer capability is kept in the Request-owned `.strm` file. The route identifies exactly one Request-owned TorBox file, and must never expose TorBox API credentials or arbitrary URLs. Deleting a Request-managed movie revokes its token. Keep Request's video output writable only by Request and readable only by Jellyfin; use TLS outside a trusted LAN and avoid logging full `/stream/<token>` paths. The underlying redirect preserves methods, but client Range forwarding, seeking and resume need testing on real Jellyfin clients. Do not claim that redirects proxy byte ranges.
