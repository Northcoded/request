"""Ages from Common Sense Media by way of MDBList, and the shelves they and Letterboxd fill.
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

day = lambda n: time.strftime("%Y-%m-%d", time.gmtime(time.time() + n * 86400))
listed, batches, singles = [], [], []
mode = dict(mdblist=200)
decade = [2020, 1990, 2010, 1980, 2000, 1970][(int(time.time()) - 9 * 3600) // 86400 % 6]
# TMDB's numbers. Their hundreds say which list they are on.
NAMES = {101: "Fresh One", 102: "Fresh Two", 103: "Old Film, New Disc", 104: "Next Week"}
HOME = {101: day(-3), 102: day(-20), 103: "2001-05-01", 104: day(6)}
LIKED = {201: (3.4, 900000), 202: (4.5, 800000), 203: (4.9, 40), 204: (4.1, 50000)}
SUITS = {**{300 + n: n for n in range(2, 12)}, **{320 + n: 3 + n % 4 for n in range(8)}, 340: 5, 341: None, **{400 + n: 11 + n for n in range(6)}, **{500 + n: 2 + n for n in range(8)}}
GUESSED = {340}
ALL = [*HOME, *LIKED, *SUITS]


def film(n, kind="movie"):
    name = NAMES.get(n) or "Title %d" % n
    when = "%d-06-01" % (decade + 2) if n in LIKED else "2015-06-01"
    row = dict(id=n, overview="A story.", poster_path="/p%d.jpg" % n, backdrop_path="/b%d.jpg" % n, vote_count=900, genre_ids=[10751])
    return dict(row, title=name, release_date=when) if kind == "movie" else dict(row, name=name, first_air_date=when)


def discover(kind, q):
    if q.get("page") != "1":
        return []
    listed.append((kind, q))
    if kind == "tv":
        assert "10762" in q["with_genres"]
        return range(500, 508) if q["sort_by"] == "popularity.desc" and "first_air_date.gte" not in q else []
    if "certification.lte" in q:
        assert q["certification_country"] == "US"
        if q["certification.lte"] == "PG-13":
            return range(400, 406) if q["sort_by"] == "vote_count.desc" and "with_runtime.lte" not in q and "primary_release_date.gte" not in q else []
        assert q["with_genres"] == "10751|16"
        if "with_release_type" in q:
            return [340, 341, 302, 303, 304, 305, 306]
        return range(320, 328) if "with_runtime.lte" in q else [] if "primary_release_date.lte" in q else range(302, 312)
    if q.get("with_release_type") == "4|5":
        assert q["region"] == "US" and q["release_date.lte"] == day(0)
        return HOME
    if q.get("primary_release_date.gte") == "%d-01-01" % decade:
        return LIKED
    return []


def about(n):
    """MDBList's answer for one title, with its own number where TMDB's might be expected."""
    age = SUITS.get(n, 8)
    out = dict(id=n + 7000, title="x", ids=dict(tmdb=n, imdb="tt%07d" % n), ratings=[dict(source="imdb", value=7.1, votes=9)], commonsense=n not in GUESSED and age is not None, age_rating=age)
    if n in LIKED:
        out["ratings"].append(dict(source="letterboxd", value=LIKED[n][0], score=1, votes=LIKED[n][1]))
    if age and n not in GUESSED:
        out["commonsense_media"] = dict(common_sense=age, common_sense_selection=n == 305, parental_violence=2, parental_nudity=0, parental_language=1, parental_drinking=0)
    return out


class Fake(BaseHTTPRequestHandler):
    def do_GET(self):
        url = urlsplit(self.path)
        path, q = url.path, {k: v[0] for k, v in parse_qs(url.query).items()}
        if path.startswith("/3/discover/"):
            kind = path.split("/")[-1]
            return self.answer(dict(results=[film(n, kind) for n in discover(kind, q)]))
        if path.startswith("/3/movie/") and path[9:].isdigit():
            n = int(path[9:])
            dates = [dict(iso_3166_1="US", release_dates=[dict(type=4, release_date=HOME[n] + "T00:00:00.000Z")])] if n in HOME else []
            return self.answer(dict(film(n), imdb_id="tt%07d" % n, runtime=88, tagline="", status="Released", genres=[dict(name="Family")], credits={}, recommendations={},
                                    release_date="2001-01-01" if n == 103 else "2015-06-01", release_dates=dict(results=dates)))
        if path.startswith("/3/"):
            return self.answer(dict(results=[film(n) for n in (305, 311, 340)] if path == "/3/trending/movie/week" else []))
        if path.startswith("/imdb/any/tt"):
            assert q["apikey"] == "mdblist-secret" and "parental" in q["append_to_response"]
            n = int(path[12:19])
            singles.append(n)
            source = "ai" if n in GUESSED else "csm"
            parental = dict(age=SUITS.get(n, 8), source=source, users_age=dict(age=7, label="7+", votes=12) if n == 305 else None, categories=[
                dict(key="violence", label="Violence", score=2, level="Mild", summary="A fox chases a rabbit.", community=None),
                dict(key="language", label="Language", score=0, level="None", summary="", community=None)])
            return self.answer(dict(about(n), parental=parental, released="2015-06-01"), mode["mdblist"])
        self.answer({}, 404)

    def do_POST(self):
        url = urlsplit(self.path)
        assert parse_qs(url.query)["apikey"] == ["mdblist-secret"]
        ids = json.loads(self.rfile.read(int(self.headers["Content-Length"])))["ids"]
        assert len(ids) <= 200 and url.path in ("/tmdb/movie/", "/tmdb/show/"), url.path
        batches.append((url.path.split("/")[2], sorted(ids)))
        # 999 is a title it never heard of. The order isn't ours.
        self.answer([about(n) for n in reversed(ids) if n != 999], mode["mdblist"])

    def answer(self, out, code=200):
        body = json.dumps(out).encode()
        self.send_response(code)
        if code == 429:
            self.send_header("Retry-After", "3600")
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
    seen = []

    def start(**more):
        app = subprocess.Popen(["target/debug/request"], env={k: v for k, v in dict(env, **more).items() if v}, stdout=log, stderr=log)
        ready.wait(address)
        return app

    def get(path):
        try:
            with urlopen(Request("http://%s/api/v1/%s" % (address, path)), timeout=60) as r:
                seen.append(r.read().decode())
                return r.status, json.loads(seen[-1])
        except HTTPError as e:
            return e.code, None

    app = start()
    try:
        # ---- Ages for a shelf ----
        code, got = get("cinema/ages/movie?ids=305,340,341,999")
        assert code == 200 and got == {"305": [5, True], "340": [5, False], "341": None, "999": None}, got
        assert batches == [("movie", [305, 340, 341, 999])]
        assert get("cinema/ages/movie?ids=305,340,999")[1] == {k: v for k, v in got.items() if k != "341"} and len(batches) == 1
        assert get("cinema/ages/movie?ids=305,306")[1] == {"305": [5, True], "306": [6, True]} and batches[-1] == ("movie", [306])
        # The same number is another title among the shows.
        assert get("cinema/ages/tv?ids=503")[1] == {"503": [5, True]} and batches[-1] == ("show", [503])
        for path, why in (("cinema/ages/book?ids=1", 404), ("cinema/ages/movie?ids=x", 400), ("cinema/ages/movie?ids=" + ",".join(map(str, range(1, 202))), 400)):
            assert get(path)[0] == why, path
        assert get("cinema/ratings/tt0000305")[1]["age"] == dict(
            age=5, **{"from": "csm"}, pick=True, others=dict(age=7, votes=12),
            parts=[dict(key="violence", score=2, about="A fox chases a rabbit."), dict(key="nudity", score=0, about=None), dict(key="language", score=0, about=None), dict(key="drinking", score=0, about=None)])

        # ---- Shelves ----
        row = get("cinema/shelf/at-home")[1]
        # An old film on a new disc has been home for years, and next week isn't today.
        assert row["name"] == "New at home" and [i["title"] for i in row["items"]] == ["Fresh One", "Fresh Two"], row
        assert row["items"][0]["tag"].startswith("Out ") and row["items"][0]["poster"].endswith("/p101.jpg"), row
        row = get("cinema/shelf/letterboxd")[1]
        assert row["name"].startswith("Letterboxd’s best of the ") and str(decade)[2:] in row["name"], row["name"]
        # The best loved first. Forty people aren't enough.
        assert [i["tag"].split("★ ")[1] for i in row["items"]] == ["4.5", "4.1", "3.4"], row
        assert batches[-1] == ("movie", [201, 202, 203, 204])
        count = (len(batches), len(listed))
        assert get("cinema/shelf/letterboxd")[1] == row and get("cinema/shelf/at-home")[0] == 200 and (len(batches), len(listed)) == count
        assert get("cinema/shelf/else")[0] == 404

        rows = get("cinema/fitting/movie/5")[1]
        assert [r["name"] for r in rows] == ["New at home", "Done before bedtime"], [(r["name"], len(r["items"])) for r in rows]
        ids = lambda rows: [[int(i["tmdb"]) for i in r["items"]] for r in rows]
        # An estimate and a title without an age stay out, and nothing shows twice.
        assert ids(rows) == [[302, 303, 304, 305], [320, 321, 322, 324, 325, 326]], ids(rows)
        assert all(i["age"] <= 5 for r in rows for i in r["items"])
        count = (len(batches), len(listed))
        rows = get("cinema/fitting/movie/9")[1]
        assert ids(rows)[1] == [307, 308, 309] or ids(rows)[0] == [302, 303, 304, 305, 306], ids(rows)
        assert (len(batches), len(listed)) == count, "Another age asks nobody anything"
        assert ids(get("cinema/fitting/movie/14")[1]) == [[400, 401, 402, 403]]
        assert ids(get("cinema/fitting/tv/6")[1]) == [[500, 501, 502, 503, 504]] and batches[-1][0] == "show"
        for path in ("cinema/fitting/movie/1", "cinema/fitting/movie/40", "cinema/fitting/movie/x"):
            assert get(path)[0] == 400, path

        # ---- On the page ----
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"))
        errors = []

        def phone(width=390):
            page = browser.new_context(service_workers="block", viewport=dict(width=width, height=844), base_url="http://" + address).new_page()
            page.set_default_timeout(12000)
            page.on("pageerror", lambda e: errors.append(str(e)))
            page.route("https://**", lambda r: r.abort())
            page.route("**/api/v1/books/browse?*", lambda r: r.fulfill(json=[]))
            return page

        page = phone()
        tile = lambda name: page.locator(".fntile", has_text=name).first
        page.goto("/movies", wait_until="domcontentloaded")
        # Posters carry the age where Common Sense Media gave one, and no estimates.
        expect(tile("Title 305").locator(".fnage")).to_have_text("5+")
        expect(tile("Title 311").locator(".fnage")).to_have_text("11+")
        assert tile("Title 340").locator(".fnage").count() == 0
        page.get_by_role("heading", name="New at home").wait_for()
        couch = page.get_by_role("group", name="Youngest on the couch")
        couch.get_by_role("radio", name="5 years old", exact=True).check()
        page.wait_for_url("**/movies?age=5")
        page.get_by_role("heading", name="Done before bedtime").wait_for()
        ages = page.locator(".fnage").all_inner_texts()
        assert len(ages) == 10 and all(int(a[:-1]) <= 5 for a in ages), ages
        assert page.get_by_role("heading", name="Late Night Comedies").count() == 0
        expect(page.locator("#friday-title")).to_contain_text("Title 302")
        # It holds for shows too, and not for the rest of the app.
        page.get_by_role("button", name="TV Shows", exact=True).click()
        page.wait_for_url("**/tv-shows?age=5")
        page.get_by_role("heading", name="Popular right now").wait_for()
        assert page.locator(".fnage").count() == 4
        page.get_by_role("button", name="Home", exact=True).first.click()
        page.wait_for_url(lambda u: urlsplit(u).path == "/" and not urlsplit(u).query)
        assert couch.count() == 0
        page.go_back()
        page.go_back()
        page.wait_for_url("**/movies?age=5")
        expect(couch.get_by_role("radio", name="5 years old", exact=True)).to_be_checked()

        # Its own page says why.
        tile("Title 305").click()
        stamp = page.get_by_role("button", name="Ages 5 and up. See why.")
        stamp.click()
        why = page.get_by_role("region", name="Who it suits")
        for words in ("Common Sense Media recommends it for families, ages 5 and up.", "A fox chases a rabbit.", "Other parents on MDBList say 7+."):
            expect(why).to_contain_text(words)
        assert why.get_by_role("link", name="Read the full review").get_attribute("href") == "https://www.commonsensemedia.org/search/Title%20305"
        box = why.bounding_box()
        assert box["x"] >= 0 and box["x"] + box["width"] <= 390 and page.evaluate("document.documentElement.scrollWidth <= innerWidth"), box
        page.screenshot(path=os.environ.get("SHOT", str(Path(tmp) / "shot.png")))
        page.keyboard.press("Escape")
        expect(why).to_have_count(0)
        expect(stamp).to_be_focused()
        page.go_back()
        page.wait_for_url("**/movies?age=5")
        couch.get_by_role("radio", name="Anyone").check()
        page.wait_for_url(lambda u: u.endswith("/movies"))
        # An estimate says that it is one.
        page.goto("/movie/340/title-340", wait_until="domcontentloaded")
        page.get_by_role("button", name="About 5 and up. See why.").click()
        expect(why).to_contain_text("An estimate. Common Sense Media hasn’t rated it, so MDBList had AI work this out.")
        # An address with an age opens there, at any width.
        for width in (320, 1366):
            other = phone(width)
            other.goto("/movies?age=9", wait_until="domcontentloaded")
            other.get_by_role("heading", name="Done before bedtime").wait_for()
            assert other.evaluate("document.documentElement.scrollWidth <= innerWidth"), width
            other.context.close()

        # ---- The allowance is used up ----
        mode["mdblist"] = 429
        count = len(batches)
        assert get("cinema/ages/movie?ids=700")[0] == 429 and get("cinema/ages/movie?ids=701")[0] == 429 and len(batches) == count + 1
        assert get("cinema/ages/movie?ids=305,702")[1] == {"305": [5, True]}, "What is known still counts"
        assert get("cinema/fitting/movie/5")[0] == 200

        # ---- Without the key ----
        app.terminate()
        app.wait()
        app = start(REQUEST_MDBLIST_API_KEY="")
        for path in ("cinema/ages/movie?ids=305", "cinema/shelf/letterboxd", "cinema/fitting/movie/5"):
            assert get(path)[0] == 503, path
        assert get("debrid/capabilities")[1]["ages"] is False and get("cinema/shelf/at-home")[0] == 200
        page = phone()
        page.goto("/movies?age=5", wait_until="domcontentloaded")
        page.get_by_role("heading", name="New at home").wait_for()
        assert couch.count() == 0 and page.locator(".fnage").count() == 0
        assert not errors, errors
        browser.close()
        log.seek(0)
        out = log.read() + "".join(seen)
        assert "mdblist-secret" not in out and "tmdb-secret" not in out, "A key left the server"
        print("Ages smoke passed: ages, shelves, the picker, the reasons, estimates, an empty allowance, no key")
    finally:
        app.terminate()
        app.wait()
