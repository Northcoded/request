# Sign in with Pocket ID

By default, nothing in Request opens without signing in: pages, API, covers and unknown addresses. Sign-in is built in, so reaching port 8787 directly does not get around it. Until the settings below are complete, Request stays locked and names what is missing. Downloads already in progress continue.

The ordinary exceptions are `/healthz` and `/readyz`, which report only that the app is running, and the app name and icon files that phones load when adding Request to the home screen.

**Experimental streaming exception (opt-in):** When `REQUEST_ENABLE_STREAM_POC=true`, Jellyfin may access `GET` or `HEAD /stream/<43-character-random-token>` without a Pocket ID cookie. Each randomly generated token grants access to **one** recorded Request-managed remote file only. The route hashes and verifies the token against SQLite, is read-only, and does not open any other page, API or media item. Removing the movie revokes the token. Treat STRM files and proxy access logs containing tokens as secrets. See [Jellyfin STRM](JELLYFIN-STRM.md).

## Set up

1. **Address.** In Caddy, point an HTTPS name such as `request.example.com` at Request's port, like your other apps. Pass the Host header unchanged, which is Caddy's default.
2. **Pocket ID.** Open **Administration → OIDC Clients → Add**. Use the name Request and the callback `https://YOUR-REQUEST-HOST/auth/callback`. Leave it a confidential client, not public, and turn PKCE on. Choose which user groups may use it. Copy the client ID and secret.
3. **Arcane.** Add these to the stack's private environment:

```dotenv
REQUEST_HOST=request.example.com
POCKET_ID_HOST=id.example.com
OIDC_CLIENT_ID=
OIDC_CLIENT_SECRET=
# Optional, comma-separated
OIDC_ALLOWED_EMAILS=
```

4. Use the updated [torrent](../deploy/arcane-bay.compose.yaml) or [torrent and Soulseek](../deploy/arcane-soulseek.compose.yaml) stack. Keep the existing project name and `request-data` volume. For another setup, pass `REQUEST_PUBLIC_URL`, `REQUEST_OIDC_ISSUER`, `REQUEST_OIDC_CLIENT_ID` and `REQUEST_OIDC_CLIENT_SECRET` to the container. The two addresses start with `https://`.
5. Redeploy and open `https://YOUR-REQUEST-HOST`.

The container must reach Pocket ID itself. The stacks map `POCKET_ID_HOST` to the machine running the container, where Caddy listens. If Pocket ID runs elsewhere, replace `host-gateway` in `extra_hosts` with that machine's address. "Can't reach Pocket ID" means this step failed, and the container log has the reason.

## Who gets in

Anyone Pocket ID allows to use the client. Everyone who signs in shares the queue and settings. There are no separate roles yet. `OIDC_ALLOWED_EMAILS` narrows the list and applies to existing sessions after a restart. Prefer Pocket ID groups if people can edit their own email there.

A session lasts 30 days on that device. **Settings → Sign out** ends it. Removing someone in Pocket ID stops new sign-ins but does not end a session already open. To end every session, change the client ID, or stop Request and delete the rows in the `sessions` table.

## How it works

OpenID Connect authorization code flow with PKCE. Request checks the ID token's signature, issuer, audience, expiry and nonce. Only a hash of the session token is stored. Cookies are HttpOnly, SameSite and, over HTTPS, Secure and tied to this exact host. Changes need an Origin header matching `REQUEST_PUBLIC_URL`, so other sites and other apps on the same domain cannot act for a signed-in person. Forwarded headers are never trusted.

This replaces the earlier oauth2-proxy stack. Its `request-auth` service and `REQUEST_COOKIE_SECRET` are no longer used.

## Temporary shared LAN access

For a trusted home network only, keep the OIDC settings in place. Set `REQUEST_AUTH=lan` and `REQUEST_LAN_HOST=192.168.1.2:8787` using your own private IPv4 address and published port. Bind the published port to that address, for example `192.168.1.2:8787:8787`. Use the direct HTTP URL with that exact host and port. Recreate the container after changes.

Everyone who reaches this port can use all household controls, including transfer management. Allow only trusted clients at the host firewall. Never forward this port from the internet. Container forwarding may rewrite the source IP. Request checks the socket peer, Host and Origin, rejects proxy headers and requires matching Origin for changes. Health checks, public icons and individually authorized playback URLs retain their existing exceptions. Invalid LAN configuration locks the app. The loopback-only off setting is unchanged.

With the Pocket ID settings complete, `https://YOUR-REQUEST-HOST` works at the same time and asks people to sign in. Only direct requests to the LAN address skip sign-in. Anything that arrives through a proxy has to sign in, whatever address it claims.

To skip sign-in at the HTTPS address too, add `REQUEST_LAN_PUBLIC_URL_OPEN=true`. It applies when your proxy reports only private addresses in `X-Forwarded-For`, as Caddy does. Anyone else is sent to Pocket ID. A proxy in a rootless container can report every visitor as private, so use this only when the proxy's ports are not forwarded from the internet.

Remove these LAN settings and recreate the container to restore Pocket ID. No data migration or credential deletion is required.

## Development

`REQUEST_AUTH=off` turns sign-in off only when `REQUEST_BIND` is a loopback address. A container listens on every address, so the setting has no effect there. Do not put a proxy in front of an instance running this way.

Run `python3 tests/auth_smoke.py` after both builds. It uses a fake Pocket ID and checks that every route is locked.
