"""The rest of a title's family, by way of MDBList: its film series, its worlds, its spin-offs and originals.
Run from the repository root after both builds. Needs playwright."""
import json
import os
import socket
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import parse_qs, urlsplit
from urllib.request import Request, urlopen

import ready
from playwright.sync_api import expect, sync_playwright

asked = []
picky = {"lists": False}


def film(n, title, year, poster=True, kind="movie", **more):
    """The way MDBList lists a title: the first number is its own."""
    return dict(id=n + 5000, title=title, year=year, type=kind, score=70, ids=dict(tmdb=n, imdb="tt%07d" % n), seen=False, upcoming=False,
                poster="https://image.tmdb.org/t/p/original/m%d.jpg" % n if poster else None, **more)


WORLD = [film(n, "World %d" % n, 1990 + n) for n in range(10, 40)]
AROUND = WORLD[8:18]
HERO = 23
SERIES = [film(n, "Hero %d" % n, 2000 + n) for n in (21, HERO, 25)]


class Fake(BaseHTTPRequestHandler):
    def do_GET(self):
        url = urlsplit(self.path)
        path, q = url.path, {k: v[0] for k, v in parse_qs(url.query).items()}
        asked.append(path)
        if path.startswith("/3/movie/") or path.startswith("/3/tv/"):
            kind, n = path.split("/")[2], int(path.split("/")[3])
            name = dict(title="World %d" % n, release_date="%d-05-01" % (1990 + n), imdb_id="tt%07d" % n) if kind == "movie" else dict(name="Show %d" % n, first_air_date="2015-01-01", status="Ended", external_ids=dict(imdb_id="tt%07d" % (n + 9000)))
            return self.answer(dict(name, id=n, poster_path="/t%d.jpg" % n, backdrop_path="/b%d.jpg" % n, overview="A story.", credits={}, recommendations={}, runtime=100,
                                    belongs_to_collection=dict(id=3, name="Hero Collection") if n == HERO else None))
        if path == "/3/collection/3":
            return self.answer(dict(name="Hero Collection", parts=[dict(id=s["ids"]["tmdb"], title=s["title"], release_date="%d-01-01" % s["year"], poster_path="/c.jpg") for s in SERIES]))
        if path.startswith("/3/"):
            return self.answer(dict(results=[]))
        assert q["apikey"] == "mdblist-secret", path
        if path == "/imdb/any/tt%07d/" % HERO:
            time.sleep(.3)
            assert {"related", "franchises"} <= set(q["append_to_response"].split(","))
            return self.answer(dict(title="x", ratings=[dict(source="imdb", value=8.1, votes=90)], franchises=[
                dict(id=1, list_id=31, kind="collection", name="Hero Collection", items=SERIES, released_count=3, upcoming_count=0),
                dict(id=2, list_id=32, kind="universe", name="The Big Universe", items=AROUND, released_count=29, upcoming_count=2)],
                related=[film(60, "Sidekick", 2015, poster=False, kind="show", relation="spinoff", relation_label="Spin-off"), dict(SERIES[0], relation="prequel", relation_label="Prequel"),
                         film(61, "Second Cousin", 2016, relation="cousin", relation_label="?")]))
        # A strict server: release days are for movies, and this is a show.
        if path == "/imdb/any/tt0009070/":
            extras = q.get("append_to_response", "").split(",")
            if "releases" in extras:
                return self.answer(dict(error="Invalid append_to_response"), 400)
            return self.answer(dict(title="x", ratings=[dict(source="imdb", value=7.7, votes=5)], parental=dict(age=8, source="csm", categories=[]) if "parental" in extras else None))
        if path == "/lists/32/items":
            # An older server that doesn't know how to sort.
            if picky["lists"] and "sort" in q:
                return self.answer(dict(error="Invalid sort"), 400)
            return self.answer(dict(movies=[{**f, "mediatype": "movie", "release_year": f["year"]} for f in WORLD], shows=[film(60, "Sidekick", 2015, poster=False, kind="show"), film(62, "Soon", None, kind="show")]))
        self.answer(dict(error="not found"), 404)

    def answer(self, out, code=200):
        body = json.dumps(out).encode()
        self.send_response(code)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        try:
            self.wfile.write(body)
        except OSError:
            pass

    def log_message(self, *_):
        pass


with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1", 0), Fake) as fake, sync_playwright() as pw:
    fake.daemon_threads = True
    threading.Thread(target=fake.serve_forever, daemon=True).start()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    here = "http://127.0.0.1:%d/" % fake.server_port
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=tmp, REQUEST_ENABLE_CINEMA="true", REQUEST_ENABLE_ARCHIVE="false", REQUEST_TMDB_TOKEN="tmdb-secret",
               REQUEST_TMDB_API_URL=here, REQUEST_MDBLIST_API_KEY="mdblist-secret", REQUEST_MDBLIST_API_URL=here)
    log = open(Path(tmp) / "log", "w+")
    app = subprocess.Popen(["target/debug/request"], env=env, stdout=log, stderr=log)
    ready.wait(address)

    def get(path):
        try:
            with urlopen(Request("http://%s/api/v1/%s" % (address, path)), timeout=60) as r:
                return r.status, json.loads(r.read())
        except HTTPError as e:
            return e.code, None

    try:
        # The page asks for scores and family in the same moment. One question answers both.
        imdb = "tt%07d" % HERO
        both = {}
        jobs = [threading.Thread(target=lambda p=p: both.update({p: get("cinema/%s/%s" % (p, imdb))})) for p in ("ratings", "saga")]
        [j.start() for j in jobs]
        [j.join() for j in jobs]
        assert both["ratings"][1]["imdb"] == 8.1 and sum(a.startswith("/imdb/") for a in asked) == 1, (both, asked)
        code, saga = both["saga"]
        assert [(w["name"], w["list"], w["count"], len(w["titles"])) for w in saga["worlds"]] == [("The Big Universe", 32, 31, 10)], saga
        # The poster MDBList left out comes from TMDB. What isn't a known relation stays out.
        assert [(k["title"], k["kind"], k["tmdb"], k["tag"], k["poster"][-8:]) for k in saga["kin"]] == [
            ("Sidekick", "tv", "60", "Spin-off · 2015", "/t60.jpg"), ("Hero 21", "movie", "21", "Prequel · 2021", "/m21.jpg")], saga["kin"]
        picky["lists"] = True
        code, world = get("cinema/world/32")
        assert code == 200 and len(world) == 32 and [t["year"] for t in world[:3]] == [2000, 2001, 2002] and world[-1]["title"] == "Soon", world
        at = [t["title"] for t in world].index("Sidekick")
        assert world[at - 1]["year"] == 2015 and world[at]["kind"] == "tv" and world[at]["poster"].endswith("/t60.jpg"), world[at]
        assert get("cinema/world/32")[1] == world and asked.count("/lists/32/items") == 2, "It is remembered after the second try"
        show = get("cinema/ratings/tt0009070")[1]
        assert show["imdb"] == 7.7 and show["age"]["age"] == 8 and asked.count("/imdb/any/tt0009070/") == 2, show
        assert get("cinema/saga/nonsense")[0] == 400 and get("cinema/world/99")[0] == 404

        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"))
        page = browser.new_page(service_workers="block", viewport=dict(width=390, height=844), base_url="http://" + address)
        page.set_default_timeout(12000)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route("https://**", lambda r: r.abort())
        page.goto("/movie/%d/hero" % HERO, wait_until="domcontentloaded")
        tabs = page.get_by_role("tablist", name="The whole saga")
        expect(tabs.get_by_role("tab")).to_have_text(["Hero Collection", "The Big Universe", "Family tree"])
        tiles = page.get_by_role("region", name="The whole saga").locator(".fntile")
        expect(tiles).to_have_count(3)
        expect(tiles.nth(1)).to_contain_text("You’re here")
        # The whole world comes in around this title, which stays where it is.
        page.evaluate("window.lefts=[];const s=()=>{const c=document.querySelector('.run [aria-current]');if(c)lefts.push(Math.round(c.getBoundingClientRect().left));requestAnimationFrame(s)};s()")
        tabs.get_by_role("tab", name="The Big Universe").click()
        expect(tiles).to_have_count(32)
        page.wait_for_timeout(300)
        lefts = page.evaluate("[...new Set(lefts)]")
        assert all(0 < x < 390 for x in lefts) and max(lefts) - min(lefts) <= 3, lefts
        # The tabs work with the arrow keys.
        page.keyboard.press("ArrowRight")
        expect(tabs.get_by_role("tab", name="Family tree")).to_be_focused()
        # What the film series already shows isn't repeated.
        expect(tiles).to_have_count(1)
        expect(tiles).to_contain_text("Spin-off · 2015")
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.screenshot(path=os.environ.get("SHOT", str(Path(tmp) / "shot.png")))
        tiles.first.click()
        page.wait_for_url("**/tv/60/**")
        expect(page.locator("#friday-title")).to_contain_text("Sidekick")
        # A title MDBList doesn't know simply has no such shelf.
        page.wait_for_timeout(500)
        assert page.get_by_role("region", name="The whole saga").count() == 0
        assert not errors, errors
        browser.close()
        log.seek(0)
        assert "secret" not in log.read()
        print("Saga smoke passed: one question, worlds in full, relations, tabs, staying in place")
    finally:
        app.terminate()
        app.wait()
