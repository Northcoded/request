# Pocket ID deployment

Use deploy/pocket-id.compose.yaml in the existing Arcane project to retain its named database volume. Remove the direct Request host port. Only oauth2-proxy is published. Do not attach untrusted containers to the project network. This is an authentication gateway, not per-user authorization: all admitted users share the queue and integration access.

Create a confidential OIDC client in Pocket ID with callback https://YOUR-REQUEST-HOST/oauth2/callback. Restrict the client to intended family users or groups in Pocket ID. Configure Caddy with HTTPS and reverse_proxy to the gateway host port. The issuer must be the actual HTTPS Pocket ID issuer, reachable by both browsers and the gateway. Keep TLS verification enabled.

Set REQUEST_PORT=8787, REQUEST_PUBLIC_URL=https://YOUR-REQUEST-HOST, REQUEST_OIDC_ISSUER=https://YOUR-POCKET-ID-HOST, REQUEST_OIDC_CLIENT_ID, REQUEST_OIDC_CLIENT_SECRET, REQUEST_COOKIE_SECRET (32 random bytes encoded as base64), REQUEST_ABS_URL, REQUEST_ABS_TOKEN, REQUEST_OLLAMA_URL.

Verify unauthenticated /api/v1/activity cannot return queue data, login works, logout at /oauth2/sign_out clears the gateway session, and the old backend port is no longer independently accessible. Pocket ID SSO may still be active after gateway logout. Do not expose the deployment publicly until verified. Native account roles and acquisition workers remain pending.
