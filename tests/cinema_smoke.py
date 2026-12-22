"""Isolated Friday Night browser test. Run from the repository root after both builds."""
import json
import os
import socket
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit
from urllib.request import urlopen

from playwright.sync_api import sync_playwright


class Jelly(BaseHTTPRequestHandler):
    release_later_page = threading.Event()

    def do_GET(self):
        assert self.headers["Authorization"] == 'MediaBrowser Token="fixture-secret"'
        assert "X-Emby-Token" not in self.headers
        if self.path.startswith("/Items/"+"a"*32+"/Images/Primary?"):
            self.send_response(200)
            self.send_header("Content-Type","image/jpeg")
            self.end_headers()
            self.wfile.write(bytes([255,216,255,217]))
            return
        assert self.path.startswith("/Items?")
        query = parse_qs(urlsplit(self.path).query)
        start = int(query["StartIndex"][0])
        limit = int(query["Limit"][0])
        search = "SearchTerm" in query
        rows = [] if search else [dict(Id="bad", Type="Movie")] * min(limit, 601-start)
        if not search:
            if start == 0:
                rows[0] = dict(Id="a"*32, Type="Movie", Name="Local film", ProviderIds={"Tmdb": "7"})
            elif start == 100:
                assert query["Fields"] == ["ProviderIds"]
                # A series may share a TMDB number with a movie. It is not that movie.
                rows[0] = dict(Id="c"*32, Type="Series", Name="Different series",
                               ProviderIds={"Tmdb": "11"})
            elif start == 600:
                assert query["Fields"] == ["ProviderIds"]
                self.release_later_page.wait(12)
                rows[0] = dict(Id="b"*32, Type="Movie", Name="Translated library title",
                               ProviderIds={"Tmdb": "11"})
        self.send_response(200)
        self.end_headers()
        self.wfile.write(json.dumps(dict(Items=rows, TotalRecordCount=0 if search else 601)).encode())


def fixture(route):
    series = "series" in route.request.url
    kind = "tv" if series else "movie"
    rows = [dict(id="tmdb:"+kind+":7", tmdb="7", kind=kind,
                 title="New series" if series else "Local film"),
            dict(id="tmdb:"+kind+":9", tmdb="9", kind=kind, year=2024, title="Friday special")]
    if route.request.url.endswith("/comedy"):
        rows.append(dict(id="tmdb:movie:11", tmdb="11", kind="movie", title="Deep cut"))
    route.fulfill(json=rows)


with tempfile.TemporaryDirectory() as tmp, sync_playwright() as pw, ThreadingHTTPServer(("127.0.0.1", 0), Jelly) as jf:
    threading.Thread(target=jf.serve_forever, daemon=True).start()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        addr = "127.0.0.1:%d" % sock.getsockname()[1]
    env = {k:v for k,v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_BIND=addr, REQUEST_AUTH="off", REQUEST_DATA_DIR=tmp,
               REQUEST_ENABLE_CINEMA="true", REQUEST_JELLYFIN_API_KEY="fixture-secret",
               REQUEST_JELLYFIN_URL="http://127.0.0.1:%d" % jf.server_port)
    app = subprocess.Popen(["target/debug/request"], env=env)
    try:
        base = "http://"+addr
        for _ in range(80):
            try:
                with urlopen(base+"/api/v1/cinema/library", timeout=2) as r:
                    raw = r.read()
                break
            except OSError:
                time.sleep(.1)
        else:
            raise RuntimeError("Cinema did not start")
        assert b"fixture-secret" not in raw and len(json.loads(raw)["items"]) == 1
        with urlopen(base+"/api/v1/cinema/art/"+"a"*32+"/Primary",timeout=2) as art:
            assert art.read()==bytes([255,216,255,217])
        browser = pw.chromium.launch()
        page = browser.new_page(service_workers="block")
        page.set_default_timeout(6000)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route("**/api/v1/cinema/discover/**", fixture)
        def shelf(route):
            new = "shelf=new" in route.request.url
            route.fulfill(json=[
                dict(key="/works/OL1W",title="Modern fixture",author_name=["Alex Reader"],cover_i=22,first_publish_year=2023),
                dict(key="/works/OL2W",title="Old fixture",author_name=["Sam"],cover_i=33,first_publish_year=1891),
            ] + ([dict(key="/works/OL3W",title="New fixture",author_name=["Casey"],cover_i=44,first_publish_year=2026)] if new else []))
        page.route("**/api/v1/books/browse?*", shelf)
        page.route("https://**", lambda route: route.abort())
        page.route("**/api/v1/debrid/capabilities", lambda r:r.fulfill(json={"stream_poc":True}))
        page.route("**/api/v1/debrid/transfers", lambda r:r.fulfill(json=[]))
        page.route("**/api/v1/stream-poc/movies", lambda r:r.fulfill(json=[]))
        page.goto(base, wait_until="domcontentloaded")
        ui = page.locator(".fn")
        def click(label):
            ui.get_by_role("button", name=label, exact=True).first.click()
        link = ui.get_by_role("link", name="Open in Jellyfin")
        link.wait_for()
        assert link.get_attribute("href").endswith("id="+"a"*32)
        shelf = ui.locator(".fnrow").filter(has=page.get_by_role(
            "heading", name="Late Night Comedies", exact=True))
        shelf.get_by_role("button", name="Deep cut", exact=False).click()
        ui.get_by_role("heading", name="Deep cut", exact=True).wait_for()
        assert link.count() == 0  # The earlier series with the same ID is not a match.
        Jelly.release_later_page.set()
        link.wait_for()
        assert link.get_attribute("href").endswith("id="+"b"*32)
        # Playback appeared while details were open, without pressing Load more.
        assert ui.get_by_role("heading", name="Deep cut", exact=True).is_visible()
        click("TV Shows")
        ui.get_by_role("heading", name="New series", exact=True).wait_for()
        assert link.count()==0
        click("Video Store")
        click("Random rental")
        ui.locator("#friday-title").wait_for()
        click("Search everything")
        ui.get_by_label("Find a title").fill("Friday special")
        ui.locator(".fntile").first.click()
        ui.locator(".fnoutline").click()
        page.reload(wait_until="domcontentloaded")
        link.wait_for()
        click("My list")
        ui.get_by_text("Saved on this device").wait_for()
        assert ui.locator("h1").inner_text()=="Friday special"
        page.set_viewport_size(dict(width=375,height=800))
        click("Audiobooks")
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        ui.get_by_role("heading", name="Trending on Open Library").wait_for()
        ui.get_by_role("heading", name="New this year").wait_for()
        assert ui.locator(".fntile").filter(has_text="Modern fixture").count()==1
        assert ui.get_by_text("Old fixture").count()==0
        ui.get_by_text("Project Hail Mary", exact=True).first.wait_for()
        click("Browse audiobooks →")
        page.get_by_text("← Discover", exact=True).click()
        click("Movies")
        ui.locator(".fntile").filter(has_text="Friday special").first.click()
        click("Set up cached movie")
        panel = page.locator(".stream-test")
        panel.get_by_label("Movie title").wait_for()
        assert panel.get_by_label("Movie title").input_value()=="Friday special"
        page.get_by_text("← Discover", exact=True).click()
        click("Settings")
        page.locator("main").wait_for()
        page.route("**/api/v1/debrid/capabilities", lambda r:r.fulfill(json={"stream_poc":True,"movie_requests":True}))
        calls=[]
        def movie(route):
            calls.append(route.request.post_data_json)
            route.fulfill(json={"state":"scanning"} if len(calls)==1 else
                          {"state":"available","verified":True,"link":"http://127.0.0.1:8096/web/index.html#!/details?id=99"})
        page.route("**/api/v1/movies/request", movie)
        page.reload(wait_until="domcontentloaded")
        link.wait_for()
        click("Movies")
        ui.locator(".fntile").filter(has_text="Friday special").first.click()
        click("Request movie")
        ui.get_by_text("Waiting for Jellyfin",exact=False).wait_for()
        link.wait_for()
        assert link.get_attribute("href").endswith("id=99")
        assert calls==[dict(title="Friday special",year=2024,tmdb=9,poll=p) for p in (False,True)]
        assert not errors, errors
        browser.close()
    finally:
        Jelly.release_later_page.set()
        app.terminate()
        app.wait(timeout=10)
        jf.shutdown()
