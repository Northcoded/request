"""Scores from MDBList beside OMDb's, and title lettering from fanart.tv where TMDB has none.
Run from the repository root after both builds. Needs playwright."""
import json
import os
import socket
import struct
import subprocess
import tempfile
import threading
import time
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import parse_qs, urlsplit
from urllib.request import urlopen

from playwright.sync_api import sync_playwright

KEYS = dict(omdb="omdb-secret-1", mdblist="mdblist-secret-2", fanart="fanart-secret-3", tmdb="tmdb-secret-4")
asked = []
mode = dict(mdblist=200, omdb=200, fanart=200)
stumble = []


def png(width, height, ink):
    """White letters inside `ink` (left, top, right, bottom), nothing around them."""
    left, top, right, bottom = ink
    rows = b"".join(b"\0" + b"".join(b"\xff\xff\xff\xff" if top <= y < bottom and left <= x < right and x % 9 < 6 else b"\0\0\0\0" for x in range(width)) for y in range(height))
    part = lambda name, data: struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))
    return b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)) + part(b"IDAT", zlib.compress(rows)) + part(b"IEND", b"")


FILMS = {1: "The Breakwater", 2: "Night Watch", 3: "Plain Words", 4: "Bad Pictures", 5: "Slow Letters"}
art = lambda *files: [dict(id="1", url="https://assets.fanart.tv/fanart/movies/%s" % f, lang=lang, likes=likes) for f, lang, likes in files]
FANART = {
    "movies/1": dict(name="x", hdmovielogo=art(("de.png", "de", "9"), ("one.png", "en", "3")), movielogo=art(("old.png", "en", "40"))),
    "movies/4": dict(name="x", hdmovielogo=[dict(url="http://127.0.0.1/fanart/private.png", lang="en", likes="9"), dict(url="https://evil.example/fanart/a.png", lang="en", likes="8")] + art(("empty.png", "en", "2"), ("page.png", "en", "1"))),
    "movies/5": dict(name="x", hdmovielogo=art(("five.png", "en", "1"))),
    "movies/603": dict(name="x"),
    "tv/4242": dict(name="x", hdtvlogo=[dict(url="https://assets.fanart.tv/fanart/tv/4242/show.png", lang="en", likes="1")]),
}
PICTURES = {"/fanart/movies/one.png": png(800, 310, (100, 80, 700, 230)), "/fanart/movies/five.png": png(800, 310, (0, 100, 800, 200)),
            "/fanart/movies/empty.png": png(800, 310, (0, 0, 0, 0)), "/fanart/movies/page.png": b"<html>not a picture</html>",
            "/fanart/tv/4242/show.png": png(400, 155, (40, 20, 360, 100))}
MDBLIST = {"tt0000001": dict(imdb=(7.4, 90000), tomatoes=(91, 210), metacritic=(64, 40), letterboxd=(3.62, 800), popcorn=(77, 900)),
           "tt0000077": dict(imdb=(8.6, 50000), tomatoes=(95, 60)), "tt0903747": dict(imdb=(9.5, 1), tomatoes=(96, 200), letterboxd=(4.6, 5))}


class Fake(BaseHTTPRequestHandler):
    def do_GET(self):
        url = urlsplit(self.path)
        q = {k: v[0] for k, v in parse_qs(url.query).items()}
        path = url.path
        if path.startswith("/3/"):
            return self.answer(200, tmdb(path[3:]))
        asked.append(path + ("?i=" + q["i"] if "i" in q else ""))
        if path == "/omdb/":
            assert q["apikey"] == KEYS["omdb"]
            return self.answer(mode["omdb"], dict(Response="True", imdbRating="7.1", imdbVotes="12,000", Metascore="60", BoxOffice="$1,000,000",
                                                  Awards="Won 2 Oscars. 9 wins & 9 nominations total", Ratings=[dict(Source="Metacritic", Value="60/100")]))
        if path.startswith("/imdb/any/"):
            assert q["apikey"] == KEYS["mdblist"]
            found = MDBLIST.get(path.split("/")[3])
            if stumble:
                return self.answer(stumble.pop(), dict(error="busy"))
            if mode["mdblist"] != 200 or not found:
                return self.answer(mode["mdblist"] if mode["mdblist"] != 200 else 404, dict(error="no"), {"Retry-After": "7200"})
            rows = [dict(source=s, value=v, score=1, votes=n, url="/x") for s, (v, n) in found.items()] + [dict(source="trakt", value=None, votes=None)]
            return self.answer(200, dict(title="x", ratings=rows, **(dict(commonsense=True, age_rating=17) if path.endswith("tt0903747/") else {})))
        if path.startswith("/v3/"):
            # This key belongs to a person, so it only works in the header for those.
            if self.headers["client-key"] != KEYS["fanart"]:
                assert self.headers["api-key"] == KEYS["fanart"]
                return self.answer(401, dict(error="invalid api_key"))
            if path == "/v3/movies/5":
                time.sleep(1.2)
            found = FANART.get(path[4:])
            return self.answer(mode["fanart"] if mode["fanart"] != 200 or found else 404, found or dict(status="error"), {"Retry-After": "60"})
        if path in PICTURES:
            assert self.headers["client-key"] is None and self.headers["api-key"] is None
            return self.answer(200, PICTURES[path])
        self.answer(404, {})

    def answer(self, code, out, more={}):
        body = out if isinstance(out, bytes) else json.dumps(out).encode()
        self.send_response(code)
        for k, v in (more if code == 429 else {}).items():
            self.send_header(k, v)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


def tmdb(path):
    kind, _, number = path.partition("/")
    if kind == "discover" or path.count("/") > 1 or not number.isdigit():
        return dict(results=[])
    n = int(number)
    out = dict(id=n, overview="A story.", tagline="", runtime=100, vote_average=7, vote_count=500, images=dict(logos=[]), credits=dict(cast=[], crew=[]))
    if kind == "tv":
        return dict(out, name="Harbour Nine", first_air_date="2024-01-01", external_ids=dict(imdb_id="tt%07d" % n, tvdb_id=4242 if n == 77 else None))
    logos = [dict(file_path="/own.png", aspect_ratio=2.5, iso_639_1="en")] if n == 2 else []
    return dict(out, title=FILMS.get(n, "Other"), release_date="2021-01-01", imdb_id="tt%07d" % n, images=dict(logos=logos))


def size(raw):
    return struct.unpack(">II", raw[16:24])


with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1", 0), Fake) as fake:
    threading.Thread(target=fake.serve_forever, daemon=True).start()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    here = "http://127.0.0.1:%d/" % fake.server_port
    log = open(Path(tmp) / "log", "w+")
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=tmp, REQUEST_ENABLE_CINEMA="true", REQUEST_ENABLE_ARCHIVE="false",
               REQUEST_TMDB_TOKEN=KEYS["tmdb"], REQUEST_TMDB_API_URL=here, REQUEST_OMDB_API_KEY=KEYS["omdb"], REQUEST_OMDB_API_URL=here + "omdb/",
               REQUEST_MDBLIST_API_KEY=KEYS["mdblist"], REQUEST_MDBLIST_API_URL=here, REQUEST_FANART_API_KEY=KEYS["fanart"],
               REQUEST_FANART_API_URL=here, REQUEST_FANART_ASSETS_URL=here, REQUEST_WIKIDATA_API_URL=here)
    seen = []

    def start(**more):
        app = subprocess.Popen(["target/debug/request"], env={k: v for k, v in dict(env, **more).items() if v}, stdout=log, stderr=log)
        for _ in range(100):
            try:
                urlopen("http://%s/readyz" % address)
                return app
            except OSError:
                time.sleep(0.1)
        raise SystemExit("Request did not start")

    def get(path, raw=False):
        try:
            with urlopen("http://%s/api/v1/%s" % (address, path), timeout=60) as r:
                body = r.read()
                if not raw:
                    seen.append(body.decode())
                return r.status, body if raw else json.loads(body)
        except HTTPError as e:
            return e.code, None

    def check(name):
        return next(x for x in get("checks")[1] if x["name"] == name)

    app = start()
    try:
        # ---- Scores ----
        code, s = get("cinema/ratings/tt0000001")
        assert code == 200 and s == dict(imdb=7.4, imdb_votes=90000, critics=91, metacritic=64, letterboxd=3.6,
                                         awards="Won 2 Oscars. 9 wins & 9 nominations total", box_office="$1,000,000", age=None, home=None), s
        before = len(asked)
        assert get("cinema/ratings/tt0000001")[1] == s and len(asked) == before  # Remembered.
        # MDBList doesn't know it, so OMDb's stand alone.
        s = get("cinema/ratings/tt0000002")[1]
        assert (s["imdb"], s["metacritic"], s["critics"], s["letterboxd"]) == (7.1, 60, None, None), s
        # OMDb is down. The scores are still there, only the awards are missing.
        mode["omdb"] = 500
        s = get("cinema/ratings/tt0000077")[1]
        assert (s["imdb"], s["critics"], s["awards"]) == (8.6, 95, None), s
        mode["omdb"] = 200
        # A used-up allowance is left alone until it is back.
        mode["mdblist"] = 429
        s = get("cinema/ratings/tt0000003")[1]
        assert s["imdb"] == 7.1 and asked[-2:].count("/imdb/any/tt0000003/") == 1, (s, asked[-3:])
        before = sum(a.startswith("/imdb/") for a in asked)
        assert get("cinema/ratings/tt0000004")[1]["imdb"] == 7.1 and sum(a.startswith("/imdb/") for a in asked) == before
        row = check("MDBList scores and ages")
        assert row["state"] == "bad" and "allowance is used up" in row["message"], row
        mode["mdblist"] = 401
        row = check("MDBList scores and ages")
        assert row["state"] == "bad" and "refused the key" in row["message"], row
        mode["mdblist"] = 200
        # One bad moment isn't an outage, and trouble on its side isn't the container's.
        stumble[:] = [503, 502]
        assert check("MDBList scores and ages")["state"] == "ok" and not stumble
        mode["mdblist"] = 503
        row = check("MDBList scores and ages")
        assert row["state"] == "bad" and "trouble on its side" in row["message"], row
        mode["mdblist"] = 200
        assert check("MDBList scores and ages") == dict(name="MDBList scores and ages", state="ok", message="Scores and Common Sense Media ages are working.")
        assert get("cinema/ratings/nonsense")[0] == 400

        # ---- Lettering ----
        assert check("fanart.tv pictures")["state"] == "ok"
        title = get("cinema/title/movie/1")[1]
        assert title["logo"] is None and title["lettering"] is True
        code, found = get("cinema/lettering/movie/1")
        # Cut to its letters, which took up 600 by 150 of the 800 by 310.
        assert code == 200 and found["src"] == "/api/v1/cinema/lettering/movie/1/picture" and 3.9 < found["ratio"] < 4.1, found
        code, raw = get("cinema/lettering/movie/1/picture", raw=True)
        assert code == 200 and raw[:4] == b"\x89PNG" and size(raw)[1] == 150 and 590 <= size(raw)[0] <= 600, size(raw)
        assert "/fanart/movies/one.png" in asked and "/fanart/movies/de.png" not in asked
        assert 3.9 < get("cinema/lettering/tv/77")[1]["ratio"] < 4.1
        # TMDB's own comes first, and nothing is asked elsewhere.
        assert get("cinema/title/movie/2")[1]["lettering"] is False
        assert get("cinema/lettering/movie/2")[1]["src"] == "https://image.tmdb.org/t/p/original/own.png" and "/v3/movies/2" not in asked
        # Nothing there, no number for the show, or nothing usable: no lettering, and it isn't asked again.
        for path in ("movie/3", "tv/78", "movie/4"):
            assert get("cinema/lettering/" + path) == (200, None), path
            before = len(asked)
            assert get("cinema/lettering/" + path) == (200, None) and len(asked) == before, path
            assert get("cinema/lettering/%s/picture" % path)[0] == 404
        assert not any("private" in a or "evil" in a for a in asked), asked
        assert get("cinema/lettering/book/1")[0] == 404

        # ---- On the page ----
        with sync_playwright() as pw:
            browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"))
            errors = []

            def phone(width):
                page = browser.new_context(service_workers="block", viewport=dict(width=width, height=844), base_url="http://" + address).new_page()
                page.set_default_timeout(12000)
                page.on("pageerror", lambda e: errors.append(str(e)))
                page.route("https://**", lambda r: r.abort())
                # Every look the title takes on, in order.
                page.add_init_script("""window.looks=[];const look=()=>{const h=document.querySelector('#friday-title');
                  if(h){const now=h.classList.contains('lettered')?'letters':h.classList.contains('waiting')?'blank':'words';if(looks.at(-1)!==now)looks.push(now)}requestAnimationFrame(look)};look()""")
                return page

            for width in (320, 360, 390):
                page = phone(width)
                page.goto("/movie/1/the-breakwater", wait_until="domcontentloaded")
                marks = page.locator(".fnside .marks li:not(.blank)")
                page.wait_for_function("document.querySelectorAll('.fnside .marks li:not(.blank)').length===4")
                boxes = [marks.nth(i).bounding_box() for i in range(4)]
                assert len({round(b["y"]) for b in boxes}) == 1, boxes
                assert all(a["x"] + a["width"] <= b["x"] + 1 for a, b in zip(boxes, boxes[1:])), (width, boxes)
                assert page.evaluate("document.documentElement.scrollWidth <= innerWidth"), width
                panel = page.locator(".fnside:visible").first.bounding_box()
                assert boxes[-1]["x"] + boxes[-1]["width"] <= panel["x"] + panel["width"], (width, boxes[-1], panel)
            said = [t.split("\n")[0] for t in marks.all_inner_texts()]
            assert [x.split(" ")[0] for x in said] == ["7.4", "91%", "64", "3.6"], said
            page.wait_for_function("looks.at(-1)==='letters'")
            assert "words" not in page.evaluate("looks"), page.evaluate("looks")
            ratio = page.evaluate("(()=>{const b=document.querySelector('.fnletters').getBoundingClientRect();return b.width/b.height})()")
            assert 3.8 < ratio < 4.2, ratio
            page.screenshot(path=os.environ.get("SHOT", str(Path(tmp) / "shot.png")))
            # The rest of the page is there while the lettering is still on its way.
            page.goto("/movie/5/slow-letters", wait_until="domcontentloaded")
            page.wait_for_function("document.querySelectorAll('.fnside .marks li:not(.blank)').length>0")
            assert page.evaluate("looks.at(-1)") == "blank"
            page.wait_for_function("looks.at(-1)==='letters'")
            assert "words" not in page.evaluate("looks")
            # And plain words where there is none.
            page.goto("/movie/3/plain-words", wait_until="domcontentloaded")
            page.wait_for_function("looks.at(-1)==='words'")
            assert "letters" not in page.evaluate("looks") and page.locator("#friday-title").text_content().strip() == "Plain Words"
            assert not errors, errors
            seen.append(page.content())
            browser.close()

        # ---- After a restart ----
        app.terminate()
        app.wait()
        app = start()
        before = len(asked)
        assert 3.9 < get("cinema/lettering/movie/1")[1]["ratio"] < 4.1 and len(asked) == before  # Kept in the data folder.
        mode["fanart"] = 429
        row = check("fanart.tv pictures")
        assert row["state"] == "bad" and "limiting" in row["message"], row
        before = len(asked)
        # That there is none for this title is remembered too. Another one has to wait.
        assert get("cinema/lettering/movie/3") == (200, None)
        assert get("cinema/lettering/movie/6")[0] == 429 and not [a for a in asked[before:] if a.startswith("/v3/")]
        # Without the keys everything works as before.
        app.terminate()
        app.wait()
        app = start(REQUEST_MDBLIST_API_KEY="", REQUEST_FANART_API_KEY="")
        assert get("cinema/title/movie/1")[1]["lettering"] is False
        assert get("cinema/ratings/tt0000001")[1]["letterboxd"] is None
        assert check("MDBList scores and ages")["state"] == check("fanart.tv pictures")["state"] == "off"
        log.seek(0)
        out = log.read() + "".join(seen)
        assert not any(k in out for k in KEYS.values()), "A key left the server"
        print("Scores smoke passed: four scores, one source down, allowances, lettering, restart")
    finally:
        app.terminate()
        app.wait()
