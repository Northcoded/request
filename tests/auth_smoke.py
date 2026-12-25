"""Run after cargo build and web build. Needs openssl. Uses a fake Pocket ID on loopback.

With Playwright Chromium installed it also signs in and out through the browser.
"""
import base64
import hashlib
import http.client
import json
import os
import re
import socket
import sqlite3
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlencode, urlparse

CLIENT, SECRET = "request-client", "client-secret-value"
logins, forge = {}, {}
discovery_up = True


def b64(data):
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode()


def make_key(name):
    path = keys / (name + ".pem")
    subprocess.run(["openssl", "genrsa", "-out", str(path), "2048"], check=True, capture_output=True)
    modulus = subprocess.run(["openssl", "rsa", "-in", str(path), "-noout", "-modulus"],
                             check=True, capture_output=True, text=True).stdout.strip().split("=")[1]
    return path, dict(kty="RSA", use="sig", alg="RS256", kid=name, e="AQAB", n=b64(bytes.fromhex(modulus)))


def token(nonce):
    claims = dict(iss=issuer, aud=CLIENT, sub="person-1", email="Parent@Example.com", name="Test Parent",
                  nonce=nonce, iat=int(time.time()), exp=int(time.time()) + 600)
    claims.update(forge.get("claims", {}))
    head = dict(alg=forge.get("alg", "RS256"), kid=forge.get("kid", "good"), typ="JWT")
    body = b64(json.dumps(head).encode()) + "." + b64(json.dumps(claims).encode())
    if head["alg"] == "none":
        return body + "."
    if head["alg"] == "HS256":
        import hmac
        return body + "." + b64(hmac.new(jwks[0]["n"].encode(), body.encode(), "sha256").digest())
    signed = subprocess.run(["openssl", "dgst", "-sha256", "-sign", str(keys / (forge.get("key", "good") + ".pem"))],
                            input=body.encode(), check=True, capture_output=True).stdout
    return body + "." + b64(signed)


class PocketID(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def answer(self, value, code=200):
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps(value).encode())

    def do_GET(self):
        url = urlparse(self.path)
        if url.path == "/.well-known/openid-configuration":
            if not discovery_up:
                return self.answer({}, 503)
            return self.answer(dict(issuer=issuer, authorization_endpoint=issuer + "/authorize",
                                    token_endpoint=issuer + "/token", jwks_uri=issuer + "/keys",
                                    token_endpoint_auth_methods_supported=["client_secret_basic", "client_secret_post"]))
        if url.path == "/keys":
            return self.answer(dict(keys=jwks))
        assert url.path == "/authorize", self.path
        q = {k: v[0] for k, v in parse_qs(url.query).items()}
        assert q["client_id"] == CLIENT and q["code_challenge_method"] == "S256" and "openid" in q["scope"]
        code = b64(os.urandom(12))
        logins[code] = q
        self.send_response(302)
        self.send_header("Location", q["redirect_uri"] + "?" + urlencode(dict(code=code, state=q["state"], iss=issuer)))
        self.end_headers()

    def do_POST(self):
        q = {k: v[0] for k, v in parse_qs(self.rfile.read(int(self.headers["Content-Length"])).decode()).items()}
        login = logins.pop(q.get("code"), None)
        good = (login and q["client_id"] == CLIENT and q["client_secret"] == SECRET
                and q["redirect_uri"] == login["redirect_uri"]
                and b64(hashlib.sha256(q["code_verifier"].encode()).digest()) == login["code_challenge"])
        if not good:
            return self.answer(dict(error="invalid_grant"), 400)
        self.answer(dict(id_token=token(login["nonce"])))


def call(path, method="GET", cookies=None, page=False, origin=None, body=None):
    conn = http.client.HTTPConnection(address, timeout=10)
    headers = {}
    if cookies:
        headers["Cookie"] = "; ".join(f"{k}={v}" for k, v in cookies.items() if v)
    if page:
        headers["Sec-Fetch-Mode"] = "navigate"
    if origin:
        headers["Origin"] = origin
    if body is not None:
        headers["Content-Type"] = "application/json"
        body = json.dumps(body)
    conn.request(method, path, body=body, headers=headers)
    r = conn.getresponse()
    text = r.read().decode(errors="replace")
    for line in r.headers.get_all("Set-Cookie") or []:
        assert "HttpOnly" in line and "SameSite=Lax" in line and "Path=/" in line, line
        name, value = line.split(";")[0].split("=", 1)
        if cookies is not None:
            cookies[name] = value
    return r.status, r.getheader("Location"), text, r.headers


def begin(jar, next_path="/"):
    status, where, _, _ = call("/auth/login?" + urlencode(dict(next=next_path)), cookies=jar, page=True)
    assert status == 303 and where.startswith(issuer + "/authorize?"), (status, where)
    conn = http.client.HTTPConnection(urlparse(issuer).netloc)
    conn.request("GET", where[len(issuer):])
    back = conn.getresponse().getheader("Location")
    assert back.startswith(base + "/auth/callback?")
    return back[len(base):]


def sign_in(next_path="/"):
    jar = {}
    status, where, text, _ = call(begin(jar, next_path), cookies=jar, page=True)
    assert status == 303, (status, text)
    assert jar["request_session"] and not jar["request_signin"]
    return jar, where


def launch(**changes):
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_BIND=address, REQUEST_DATA_DIR=str(data), REQUEST_ENABLE_LAN_QUEUE="true",
               REQUEST_OIDC_ISSUER=issuer, REQUEST_OIDC_CLIENT_ID=CLIENT, REQUEST_OIDC_CLIENT_SECRET=SECRET,
               REQUEST_PUBLIC_URL=base)
    env.update(changes)
    log = open(root / "log", "a")
    process = subprocess.Popen(["target/debug/request"], env=env, stdout=log, stderr=log)
    for _ in range(100):
        try:
            if call("/readyz")[0] == 200:
                return process
        except OSError:
            time.sleep(.1)
    raise AssertionError((root / "log").read_text())


def stop():
    process.terminate()
    process.wait(timeout=9)


with tempfile.TemporaryDirectory() as directory:
    root = Path(directory)
    keys, data = root / "keys", root / "data"
    keys.mkdir()
    good, jwk = make_key("good")
    make_key("evil")
    jwks = [jwk]
    provider = ThreadingHTTPServer(("127.0.0.1", 0), PocketID)
    threading.Thread(target=provider.serve_forever, daemon=True).start()
    issuer = f"http://127.0.0.1:{provider.server_port}"
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    base = "http://" + address

    # Every route in the source must refuse a visitor, including ones added later.
    source = Path("src/main.rs").read_text()
    routes = sorted({re.sub(r"\{\w+\}", "1", r) for r in re.findall(r'"(/[a-z][^"]*)"', source)} - {"/healthz", "/readyz", "/api"})
    assert len(routes) > 35, routes
    built = sorted("/" + str(p.relative_to("web/build")) for p in Path("web/build").rglob("*") if p.is_file())
    public = {"/request.webmanifest", "/request-192.png", "/request-512.png", "/request-icon.svg", "/request-badge.png", "/request-worker.js"}
    assert public < set(built), "Build the web app first"
    others = ["/", "/index.html", "/nothing", "/api/nothing", "//api/v1/queue", "/healthz/", "/healthz/../api/v1/queue",
              "/%61pi/v1/queue", "/auth/other", "/request-icon.svg/../index.html"]

    def locked(expected=401):
        for path in routes + others + sorted(set(built) - public):
            got = call(path)
            assert got[0] in (401, expected), (path, got[0])
            for method in ("POST", "DELETE", "PUT"):
                assert call(path, method)[0] in (401, 403, expected), (method, path)

    # Settings missing: locked for everyone, and "off" cannot open a container.
    process = launch(REQUEST_OIDC_CLIENT_SECRET="")
    try:
        locked(503)
        status, _, text, _ = call("/", page=True)
        assert status == 503 and "REQUEST_OIDC_CLIENT_SECRET" in text and SECRET not in text
        stop()
        process = launch(REQUEST_AUTH="off", REQUEST_BIND="0.0.0.0:" + address.split(":")[1], REQUEST_PUBLIC_URL="")
        locked(503)
        stop()

        # Home-network mode: open at that one address, and everywhere else by signing in.
        lan = "192.168.1.2:8787"
        def at_home(path="/", **more):
            conn = http.client.HTTPConnection(address, timeout=10)
            conn.request("GET", path, headers=dict({"Host": lan, "Sec-Fetch-Mode": "navigate"}, **more))
            r = conn.getresponse()
            return r.status, r.read().decode(errors="replace")
        process = launch(REQUEST_AUTH="lan", REQUEST_LAN_HOST=lan)
        assert at_home()[0] == 200 and at_home("/api/v1/me") == (200, "null")
        # Anything that came through a proxy signs in, whatever address it claims.
        assert at_home(**{"X-Forwarded-For": "192.168.1.9"})[0] == 303
        assert at_home("/api/v1/queue", **{"X-Forwarded-For": "192.168.1.9", "Sec-Fetch-Mode": "cors"})[0] == 401
        # Firefox marks a page load that came through a service worker like this. It still goes to sign-in.
        assert at_home(Host="request.example", Accept="text/html,*/*;q=0.8", **{"Sec-Fetch-Mode": "same-origin"})[0] == 303
        assert at_home(Host="request.example", Accept="*/*", **{"Sec-Fetch-Mode": "same-origin"})[0] == 401
        assert "addEventListener(\"fetch\"" not in call("/request-worker.js")[2]
        locked()
        jar, _ = sign_in()
        assert "parent@example.com" in call("/api/v1/me", cookies=jar)[2].lower()
        stop()
        # The public name can be opened to people at home. Visitors from elsewhere still sign in.
        home = dict(Host="request.example", **{"X-Forwarded-For": "192.168.1.9", "X-Forwarded-Proto": "https"})
        process = launch(REQUEST_AUTH="lan", REQUEST_LAN_HOST=lan, REQUEST_PUBLIC_URL="https://request.example",
                         REQUEST_LAN_PUBLIC_URL_OPEN="true")
        assert at_home(**home)[0] == 200 and at_home("/api/v1/me", **home) == (200, "null")
        assert at_home(**dict(home, **{"X-Forwarded-For": "203.0.113.5"}))[0] == 303
        assert at_home(Host="request.example")[0] == 303 and at_home()[0] == 200
        stop()
        process = launch(REQUEST_AUTH="lan", REQUEST_LAN_HOST=lan, REQUEST_PUBLIC_URL="https://request.example")
        assert at_home(**home)[0] == 303
        stop()
        process = launch(REQUEST_AUTH="lan", REQUEST_LAN_HOST=lan, REQUEST_OIDC_CLIENT_SECRET="")
        locked(403)
        status, _, text, _ = call("/", page=True)
        assert status == 403 and "needs sign-in" in text and "REQUEST_OIDC_CLIENT_SECRET" in text and lan not in text
        assert at_home()[0] == 200
        stop()

        process = launch()
        locked()
        for path in public | {"/healthz", "/readyz"}:
            assert call(path)[0] == 200, path
        # A visit goes to sign-in and remembers the page. An API call does not.
        status, where, _, _ = call("/?view=downloads", page=True)
        assert (status, where) == (303, base + "/auth/login?next=%2F%3Fview%3Ddownloads"), where

        jar, where = sign_in("/?view=downloads")
        assert where == "/?view=downloads"
        assert sign_in("//evil.example")[1] == "/" and sign_in("https://evil.example")[1] == "/"
        status, _, text, headers = call("/api/v1/me", cookies=jar)
        assert status == 200 and json.loads(text) == dict(email="Parent@Example.com", name="Test Parent")
        assert headers["Cache-Control"] == "no-store" and headers["X-Frame-Options"] == "DENY"
        assert call("/api/v1/queue", cookies=jar)[0] == 200 and call("/", cookies=jar)[0] == 200
        with sqlite3.connect(data / "request.db") as db:
            assert jar["request_session"] not in str(db.execute("SELECT * FROM sessions").fetchall())

        # Changes must come from Request itself, even with a valid session.
        book = dict(key="librivox:42", title="Example")
        for origin in (None, "null", "https://evil.example", "http://127.0.0.1:1", base + ".evil.example"):
            assert call("/api/v1/requests", "POST", jar, origin=origin, body=book)[0] == 403, origin
        assert call("/api/v1/requests", "POST", jar, origin=base, body=book)[0] == 200
        assert call("/api/v1/requests", "POST", {}, origin=base, body=book)[0] == 401

        # A callback only works once, in the browser that started it.
        assert call(begin({}), cookies={}, page=True)[0] == 400
        one, two = {}, {}
        begin(one)
        assert call(begin(two), cookies=one, page=True)[0] == 400
        fresh = {}
        back = begin(fresh)
        saved = dict(fresh)
        assert call(back, cookies=fresh, page=True)[0] == 303
        assert call(back, cookies=saved, page=True)[0] == 502
        refused = {}
        begin(refused)
        assert call("/auth/callback?error=access_denied&state=x", cookies=refused, page=True)[0] == 400

        # Forged or misdirected tokens.
        now = int(time.time())
        for bad in (dict(key="evil"), dict(alg="none"), dict(alg="HS256"), dict(kid="other"),
                    dict(claims=dict(nonce="x")), dict(claims=dict(nonce=None)), dict(claims=dict(aud="other")),
                    dict(claims=dict(aud=[CLIENT, "other"])), dict(claims=dict(iss="https://evil.example")),
                    dict(claims=dict(exp=now - 120)), dict(claims=dict(nbf=now + 600)), dict(claims=dict(sub=""))):
            forge.clear()
            forge.update(bad)
            attempt = {}
            assert call(begin(attempt), cookies=attempt, page=True)[0] == 502, bad
            assert not attempt.get("request_session"), bad
        forge.clear()
        assert call("/", cookies=dict(request_session="guess"), page=True)[0] == 303

        # Signing out ends that session and its live stream, not the other one.
        other, _ = sign_in()
        stream = http.client.HTTPConnection(address, timeout=30)
        stream.request("GET", "/api/v1/events", headers={"Cookie": "request_session=" + other["request_session"]})
        live = stream.getresponse()
        assert live.status == 200
        old = dict(other)
        assert call("/auth/logout", "POST", dict(other))[0] == 403
        status, _, text, _ = call("/auth/logout", "POST", other, origin=base)
        assert status == 200 and "Signed out" in text and not other["request_session"]
        assert call("/api/v1/queue", cookies=old)[0] == 401
        live.read()
        assert call("/api/v1/queue", cookies=jar)[0] == 200

        # Sessions survive a restart. Expiry, a new client and the email list end them.
        stop()
        process = launch()
        assert call("/api/v1/queue", cookies=jar)[0] == 200
        stop()
        process = launch(REQUEST_OIDC_ALLOWED_EMAILS="someone@example.com")
        assert call("/api/v1/queue", cookies=jar)[0] == 401
        attempt = {}
        status, _, text, _ = call(begin(attempt), cookies=attempt, page=True)
        assert status == 403 and "Parent@Example.com" in text and not attempt.get("request_session")
        stop()
        process = launch(REQUEST_OIDC_ALLOWED_EMAILS="x@example.com, parent@example.com")
        assert call("/api/v1/queue", cookies=jar)[0] == 200
        stop()
        process = launch(REQUEST_OIDC_CLIENT_ID="different")
        assert call("/api/v1/queue", cookies=jar)[0] == 401
        stop()
        process = launch()
        with sqlite3.connect(data / "request.db", timeout=10) as db:
            db.execute("UPDATE sessions SET expires_at=unixepoch()-1")
        assert call("/api/v1/queue", cookies=jar)[0] == 401

        # HTTPS deployments use locked-down cookies, and an outage explains itself.
        stop()
        discovery_up = False
        process = launch(REQUEST_PUBLIC_URL="https://request.example")
        assert call("/", page=True)[1] == "https://request.example/auth/login?next=%2F"
        assert call("/auth/login", page=True)[0] == 503
        discovery_up = True
        cookie = call("/auth/login", page=True)[3]["Set-Cookie"]
        assert cookie.startswith("__Host-request_signin=") and cookie.endswith("; Secure")
        stop()
        assert SECRET not in (root / "log").read_text()

        process = launch()
        try:
            from playwright.sync_api import sync_playwright
        except ImportError:
            print("Playwright is not installed. Skipped the browser check.")
        else:
            with sync_playwright() as tool:
                browser = tool.chromium.launch(executable_path=os.getenv("CHROMIUM"))
                page = browser.new_context(viewport=dict(width=360, height=800)).new_page()
                page.goto(base + "/")
                page.get_by_role("button", name="Settings", exact=True).click()
                page.locator(".fn:not(.desktop, dialog .fn)").get_by_text("Signed in with Pocket ID as Parent@Example.com.").wait_for()
                assert page.evaluate("document.documentElement.scrollWidth") <= 360
                # An expired session goes back through sign-in by itself.
                with sqlite3.connect(data / "request.db", timeout=10) as db:
                    db.execute("UPDATE sessions SET expires_at=unixepoch()-1")
                with page.expect_response(lambda r: "/auth/callback" in r.url, timeout=45000):
                    pass
                # It comes back to the page that was open, not to the start.
                page.wait_for_url(base + "/settings")
                page.locator(".fn:not(.desktop, dialog .fn)").get_by_text("Signed in with Pocket ID as Parent@Example.com.").wait_for()
                page.get_by_role("button", name="Sign out").click()
                page.get_by_role("heading", name="Signed out").wait_for()
                assert page.evaluate("fetch('/api/v1/queue').then(r => r.status)") == 401
                page.get_by_role("link", name="Sign in").click()
                page.get_by_role("button", name="Settings", exact=True).wait_for()
                browser.close()
        print("Sign-in, lock, forgery, cross-site, sign-out and expiry checks passed")
    finally:
        process.kill()
        process.wait()
        provider.shutdown()
