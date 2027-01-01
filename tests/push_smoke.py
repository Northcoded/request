"""Notifications, from a closed page to a decrypted message on the phone. Loopback services only.
Run from the repository root after both builds. Needs playwright and cryptography."""
import json
import os
import socket
import sqlite3
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import parse_qs, urlsplit
from urllib.request import Request, urlopen

import fake_cdn
import ready
from phone import Phone, b64, signed, unb64
from playwright.sync_api import sync_playwright

got, scanned, gone, down = [], [], [], []


class Fake(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def reply(self, value, status=200, kind="application/json"):
        body = value if isinstance(value, bytes) else json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        url = urlsplit(self.path)
        q = {k: v[0] for k, v in parse_qs(url.query).items()}
        if fake_cdn.serve(self):
            return
        if url.path.startswith(("/3/trending/", "/3/discover/")):
            return self.reply(dict(results=[]))
        if url.path.startswith("/Items/") and "/Images/" in url.path:
            return self.reply({}, 404)
        if url.path.startswith("/3/movie/"):
            n = url.path.split("/")[-1]
            return self.reply(dict(title={"1": "Garden Film", "2": "River Film", "3": "Harbour Film"}[n], release_date="2024-05-01",
                                   overview="A quiet film.", poster_path="/poster.jpg", backdrop_path="/back.jpg"))
        if url.path == "/Items":
            if down:
                return self.reply({}, 503)
            files = sorted(movies.glob("*/*.strm")) if scanned and "SearchTerm" not in q else []
            return self.reply(dict(Items=[dict(Id="%032x" % (i + 1), Type="Movie", Path=str(f)) for i, f in enumerate(files)], TotalRecordCount=len(files)))
        if url.path.startswith("/Videos/"):
            return self.reply(b"video", 206, "video/mp4")
        if url.path.endswith("/requestdl"):
            return self.reply(dict(success=True, data=fake_cdn.link(self.server.server_port, "torbox-key")))
        if url.path in ("/3/configuration", "/Library/VirtualFolders"):
            return self.reply([])
        assert url.path.endswith("/mylist"), url.path
        rows = [dict(id=n, hash=str(n) * 40, name=t, download_present=True, files=[dict(id=0, name=t + ".2024.1080p.mkv", size=5 * 10**9)])
                for n, t in ((1, "Garden.Film"), (2, "River.Film"), (3, "Harbour.Film"))]
        self.reply(dict(success=True, data=rows[int(q["id"]) - 1] if "id" in q else rows))

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if self.path == "/Library/Refresh":
            return self.reply({})
        name = self.path.removeprefix("/push/")
        if name in gone:
            return self.reply(b"", 410)
        assert self.headers["Content-Encoding"] == "aes128gcm" and self.headers["TTL"] and len(self.headers["Topic"]) == 32
        signed(self.headers["Authorization"], host)
        phones[name].receive(body)
        got.append(name)
        self.reply(b"", 201)


phones = {n: Phone(n) for n in ("mine", "house", "browser")}
mine, house = phones["mine"], phones["house"]
with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1", 0), Fake) as fake, sync_playwright() as pw:
    threading.Thread(target=fake.serve_forever, daemon=True).start()
    data = Path(tmp).resolve()
    movies = data / "movies"
    movies.mkdir()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    base, host = "http://" + address, "http://127.0.0.1:%d" % fake.server_port
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=str(data), REQUEST_PUSH_FIXTURE="true",
               REQUEST_TMDB_API_URL=host + "/", REQUEST_TMDB_TOKEN="tmdb-token",
               REQUEST_TORBOX_API_URL=host + "/", REQUEST_TORBOX_API_KEY="torbox-key",
               REQUEST_STREAM_MOVIES_DIR=str(movies), REQUEST_JELLYFIN_MOVIES_PATH=str(movies),
               REQUEST_STREAM_BASE_URL=base, REQUEST_JELLYFIN_URL=host, REQUEST_JELLYFIN_API_KEY="jelly")
    for name in ("CINEMA", "MOVIE_REQUESTS", "TORBOX", "STREAM_POC"):
        env["REQUEST_ENABLE_" + name] = "true"
    log = open(data / "log", "w+")
    app = subprocess.Popen(["target/debug/request"], env=env, stdout=log, stderr=log)

    def api(path, body=None, code=200, device=None):
        headers = {"Content-Type": "application/json", "Origin": base, **({"X-Request-Device": device} if device else {})}
        req = Request(base + "/api/v1/" + path, data=None if body is None else json.dumps(body).encode(), headers=headers)
        try:
            with urlopen(req, timeout=60) as res:
                status, raw = res.status, res.read()
        except HTTPError as e:
            status, raw = e.code, e.read()
        assert status == code, (path, status, raw)
        return json.loads(raw) if raw else None

    def movie(n, title, **more):
        return api("movies/request", dict(title=title, year=2024, tmdb=n, **more), device=ids["mine"])

    def until(check, seconds=60):
        end = time.time() + seconds
        while not check():
            assert time.time() < end, ("Nothing arrived", got)
            time.sleep(.3)

    try:
        ready.wait(address)
        # Only push services are accepted, and only real keys.
        api("push", dict(mine.subscription(host), endpoint="https://example.org/x"), 400)
        api("push", dict(mine.subscription(host), keys=dict(p256dh=b64(b"\x04" + b"a" * 64), auth=b64(mine.auth))), 400)
        key = api("push")["key"]
        assert len(unb64(key)) == 65 and api("push")["key"] == key
        ids = {p.name: api("push", p.subscription(host, p is house))["device"] for p in (mine, house)}
        assert api("push", mine.subscription(host))["device"] == ids["mine"]
        api("push/test", dict(device=ids["mine"]), 204)
        assert [m["title"] for m in mine.inbox] == ["You're all set"] and not house.inbox
        api("push/test", dict(device="nobody"), 502)

        # Ask, close the page, and let the server finish on its own.
        assert movie(1, "Garden Film")["state"] == "scanning"
        time.sleep(12)
        assert len(got) == 1, "The page was still open"
        scanned.append(1)
        until(lambda: len(mine.inbox) == 2 and len(house.inbox) == 1)
        m = mine.inbox[-1]
        assert m["title"] == "Garden Film is ready" and m["body"].startswith("2024 · 1080p\n"), m
        assert m["icon"].endswith("/poster.jpg") and m["image"].endswith("/back.jpg") and m["url"] == "/?open=movie/1"
        assert m["play"].startswith(host + "/web/") and (m["unread"], house.inbox[-1]["unread"]) == (2, 1)
        api("push/seen", dict(device=ids["mine"]), 204)

        # Whoever watches it finish on the page is left alone. The rest of the house still hears.
        scanned.clear()
        assert movie(2, "River Film")["state"] == "scanning"
        scanned.append(1)
        assert movie(2, "River Film", poll=True)["state"] == "available"
        until(lambda: len(house.inbox) == 2)
        # An audiobook that finished, and one that will be retried from another source.
        db = sqlite3.connect(data / "request.db", timeout=20)
        for n, title in ((901, "Dracula"), (902, "Emma")):
            db.execute("INSERT INTO media_requests(id,provider,external_id,title) VALUES(?,'x',?,?)", (n, str(n), title))
            db.execute("INSERT INTO acquisition_jobs(id,request_id) VALUES(?,?)", (n, n))
        db.execute("UPDATE acquisition_jobs SET state='failed' WHERE id=902")
        db.execute("INSERT INTO acquisition_jobs(id,request_id,fallback_from) VALUES(903,902,902)")
        db.execute("UPDATE acquisition_jobs SET state='completed' WHERE id=901")
        db.commit()
        db.close()
        until(lambda: any(m["title"] == "Dracula is ready" for m in mine.inbox))
        assert not any("River" in m["title"] or "Emma" in m["title"] for m in mine.inbox)

        # Something goes wrong while nobody looks. A device that is gone is forgotten.
        scanned.clear()
        gone.append("house")
        assert movie(3, "Harbour Film")["state"] == "scanning"
        down.append(1)
        until(lambda: mine.inbox[-1]["title"] == "Harbour Film needs a hand", 150)
        assert "Jellyfin didn't answer" in mine.inbox[-1]["body"]
        until(lambda: sqlite3.connect(data / "request.db", timeout=20).execute(
            "SELECT count(*) FROM push_devices").fetchone()[0] == 1)
        down.clear()
        scanned.append(1)

        # A real browser: turn it on, receive one, tap it.
        browser = pw.chromium.launch(channel="chromium")  # The lighter default blocks notifications.
        context = browser.new_context(viewport=dict(width=390, height=844), permissions=["notifications"], base_url=base)
        phone = phones["browser"]
        context.add_init_script("""PushManager.prototype.subscribe=async function(o){
            window.asked=o;return {toJSON:()=>(%s),options:{applicationServerKey:o.applicationServerKey},unsubscribe:async()=>true}}"""
                                % json.dumps({k: v for k, v in phone.subscription(host).items() if k != "everything"}))
        page = context.new_page()
        page.set_default_timeout(9000)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route("https://**", lambda r: r.abort())
        page.goto("/", wait_until="domcontentloaded")
        ui = page.locator(".fn:not(.desktop, dialog .fn)")
        # Browser startup and service-worker activation race on heavily loaded runners.
        page.wait_for_function("async () => !!(await navigator.serviceWorker.getRegistration())?.active", timeout=30000)
        ui.get_by_role("button", name="Settings", exact=True).click()
        bell = ui.locator(".bell")
        bell.get_by_role("button", name="Turn on notifications").click()
        bell.get_by_role("button", name="Send a test").click()
        bell.get_by_text("Sent.", exact=False).wait_for()
        assert phone.inbox[-1]["title"] == "You're all set"
        page.wait_for_timeout(1200)
        page.screenshot(path=os.environ.get("SHOT", str(data / "shot.png")))
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")

        cdp = context.new_cdp_session(page)
        found = []
        cdp.on("ServiceWorker.workerRegistrationUpdated", lambda e: found.extend(r["registrationId"] for r in e["registrations"]))
        cdp.send("ServiceWorker.enable")
        page.wait_for_timeout(500)
        cdp.send("ServiceWorker.deliverPushMessage", dict(origin=base, registrationId=found[-1], data=json.dumps(m)))
        shown = None
        for _ in range(30):
            shown = page.evaluate("""async()=>{const r=await navigator.serviceWorker.ready;const [n]=await r.getNotifications();
                return n&&{title:n.title,body:n.body,badge:n.badge,image:n.image,actions:n.actions.map(a=>a.title),url:n.data.url}}""")
            if shown:
                break
            page.wait_for_timeout(200)
        assert shown["title"] == "Garden Film is ready" and shown["actions"] == ["Play now", "Details"], shown
        assert shown["image"].endswith("/back.jpg") and shown["badge"].endswith("/request-badge.png") and shown["url"] == m["url"]
        page.goto(m["url"], wait_until="domcontentloaded")
        page.locator("#friday-title").filter(has_text="Garden Film").wait_for()
        ui.get_by_role("button", name="Done watching").wait_for()
        # The small actions share one row on a phone, each as wide as the next.
        small = ui.locator(".fnsmall > button").evaluate_all(
            "all=>all.map(b=>{const r=b.getBoundingClientRect();return [Math.round(r.top),Math.round(r.width),b.scrollWidth<=b.clientWidth]})")
        assert len(small) > 3 and all(b == small[0] and b[2] for b in small), small
        page.wait_for_url("**/movie/*/garden-film")
        ui.get_by_role("button", name="Settings", exact=True).click()
        # Turning it off wins from the renewal that every launch does.
        page.add_init_script("""const real=fetch;window.fetch=async(a,b)=>{const r=await real(a,b);
            if(String(a).endsWith('/api/v1/push')&&b?.method==='POST'){window.renewing=1;await new Promise(d=>setTimeout(d,2500))}return r}""")
        page.reload(wait_until="domcontentloaded")
        page.wait_for_function("window.renewing")
        bell.get_by_role("button", name="Turn off").click()
        bell.get_by_role("button", name="Turn on notifications").wait_for()
        page.wait_for_timeout(3500)
        assert bell.get_by_role("button", name="Turn on notifications").is_visible()
        assert not errors, errors

        # Safari has no install button, so iPhones and iPads are told how. A modern iPad says it is a Mac.
        # Fields stay at 16px or more, because iOS zooms the page into anything smaller.
        for agent, platform, width in (("iPhone", "iPhone", 390), ("Macintosh", "MacIntel", 1024)):
            apple = browser.new_context(viewport=dict(width=width, height=844), user_agent=f"Mozilla/5.0 ({agent}) Safari/605.1",
                                        has_touch=True, base_url=base, service_workers="block")
            apple.add_init_script("""Object.defineProperty(navigator,'platform',{get:()=>'%s'});
                Object.defineProperty(navigator,'maxTouchPoints',{get:()=>5})""" % platform)
            page = apple.new_page()
            page.set_default_timeout(9000)
            page.route("https://**", lambda r: r.abort())
            page.goto("/settings", wait_until="domcontentloaded")
            page.get_by_text("On an iPhone or iPad, tap Share, then Add to Home Screen.").wait_for()
            page.goto("/explore", wait_until="domcontentloaded")
            page.get_by_label("Choose a mood").wait_for()
            page.get_by_role("button", name="Build a mix").click()
            page.get_by_role("button", name="Search everything").click()
            page.get_by_label("Find a title").wait_for()
            small = page.evaluate("""()=>[...document.querySelectorAll('input:not([type=checkbox],[type=radio],[type=range]),select,textarea')]
                .map(e=>[e.getAttribute('aria-label')||e.placeholder||e.name,parseFloat(getComputedStyle(e).fontSize)])""")
            assert len(small) > 4 and all(size >= 16 for _, size in small), small
            apple.close()
        browser.close()

        log.flush()
        text = (data / "log").read_text()
        for secret in ("/push/", "torbox-key", mine.subscription(host)["keys"]["auth"], ids["mine"]):
            assert secret not in text, secret
        print("Push smoke passed: signing, encryption, closed page, house scope, audiobooks, trouble, gone devices, browser")
    finally:
        app.terminate()
        app.wait(timeout=12)
        fake.shutdown()
