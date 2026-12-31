"""fanart.tv's other pictures: a movie's real disc, a background for each season, a character cut out of a show.
Run from the repository root after both builds. Needs playwright."""
import base64
import json
import os
import re
import socket
import struct
import subprocess
import tempfile
import threading
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import urlsplit
from urllib.request import Request, urlopen

import ready
from playwright.sync_api import expect, sync_playwright

asked = []
JPEG = base64.b64decode("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDABsSFBcUERsXFhceHBsgKEIrKCUlKFE6PTBCYFVlZF9VXVtqeJmBanGQc1tdhbWGkJ6jq62rZ4C8ybqmx5moq6T/2wBDARweHigjKE4rK06kbl1upKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKT/wAARCAASACADASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwBlFFFcR6IUUUUAFFFFABRRRQB//9k=")


def png(size, ink):
    """A drawing that is only there where `ink` says so."""
    rows = b"".join(b"\0" + b"".join(b"\xc8\x1e\x1e\xff" if ink(x, y) else b"\0\0\0\0" for x in range(size)) for y in range(size))
    part = lambda name, data: struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))
    return b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)) + part(b"IDAT", zlib.compress(rows)) + part(b"IEND", b"")


def art(file, likes="1", lang="en", **more):
    return dict(id="1", url="https://assets.fanart.tv/fanart/" + file, lang=lang, likes=likes, **more)


round_ = lambda x, y: 20 ** 2 < (x - 350) ** 2 + (y - 350) ** 2 < 330 ** 2
PICTURES = {"disc.png": png(700, round_), "banner.png": png(300, lambda x, y: 100 < y < 160), "keeper.png": png(300, lambda x, y: 90 < x < 200 and y > 40), "two.jpg": JPEG, "three.jpg": JPEG, "fake.jpg": b"<html>no</html>"}
FANART = {
    "movies/1": dict(moviedisc=[art("dvd.png", "90", disc="1", disc_type="dvd"), art("disc.png", "2", disc="1", disc_type="bluray"), art("second.png", "99", disc="2", disc_type="bluray")]),
    # The first isn't a disc, and the next lives somewhere else.
    "movies/2": dict(moviedisc=[art("banner.png", "9", disc="1", disc_type="bluray"), dict(url="http://127.0.0.1/fanart/private.png", lang="en", likes="99", disc="1", disc_type="bluray")]),
    "tv/4242": dict(characterart=[art("keeper.png")], showbackground=[art("all.jpg", "50", "", season="all"), art("two.jpg", "1", "", season="2"), art("three.jpg", "1", "", season="3"), art("fake.jpg", "1", "", season="4")]),
}


class Fake(BaseHTTPRequestHandler):
    def do_GET(self):
        path = urlsplit(self.path).path
        if path.startswith("/3/"):
            return self.tmdb(path[2:])
        asked.append(path)
        if path.startswith("/v3/"):
            assert "fanart-secret" in (self.headers["client-key"], self.headers["api-key"])
            found = FANART.get(path[4:])
            return self.answer(found or dict(status="error"), 200 if found else 404)
        assert self.headers["client-key"] is None and self.headers["api-key"] is None
        name = path.rsplit("/", 1)[-1]
        self.answer(PICTURES.get(name, b"gone"), 200 if name in PICTURES else 404)

    def tmdb(self, path):
        kind, number = path.split("/")[1], path.split("/")[-1]
        if kind == "movie" and number.isdigit():
            return self.answer(dict(id=int(number), title="Film " + number, release_date="2001-01-01", status="Released", overview="A story.", runtime=100, poster_path="/p.jpg", backdrop_path="/b.jpg", credits={}, recommendations={}))
        if kind == "tv" and path.count("/") == 2 and number.isdigit():
            return self.answer(dict(id=int(number), name="Show " + number, first_air_date="2010-01-01", status="Ended", overview="A story.", poster_path="/p.jpg", backdrop_path="/b.jpg", external_ids=dict(tvdb_id=4242 if number == "7" else None),
                                    number_of_seasons=3, seasons=[dict(season_number=n, episode_count=2, air_date="201%d-01-01" % n) for n in (1, 2, 3)]))
        if path == "/trending/tv/week":
            return self.answer(dict(results=[dict(id=7, media_type="tv", name="Show 7", first_air_date="2010-01-01", vote_count=900, poster_path="/p.jpg", backdrop_path="/b.jpg")]))
        self.answer(dict(results=[], episodes=[]))

    def answer(self, out, code=200):
        body = out if isinstance(out, bytes) else json.dumps(out).encode()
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
    env.update(REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=tmp, REQUEST_ENABLE_CINEMA="true", REQUEST_ENABLE_ARCHIVE="false", REQUEST_TMDB_TOKEN="tmdb-secret", REQUEST_TMDB_API_URL=here,
               REQUEST_FANART_API_KEY="fanart-secret", REQUEST_FANART_API_URL=here, REQUEST_FANART_ASSETS_URL=here)
    log = open(Path(tmp) / "log", "w+")

    def start(**more):
        app = subprocess.Popen(["target/debug/request"], env={k: v for k, v in dict(env, **more).items() if v}, stdout=log, stderr=log)
        ready.wait(address)
        return app

    def get(path, raw=False):
        try:
            with urlopen(Request("http://%s/api/v1/%s" % (address, path)), timeout=60) as r:
                body = r.read()
                return r.status, body if raw else json.loads(body)
        except HTTPError as e:
            return e.code, None

    app = start()
    try:
        assert get("cinema/gallery/movie/1") == (200, dict(disc=True, figure=False, seasons=[]))
        assert get("cinema/gallery/tv/7") == (200, dict(disc=False, figure=True, seasons=[2, 3, 4]))
        # Nobody there knows the first, and the second has no number they would know it by.
        assert get("cinema/gallery/movie/3")[1] == get("cinema/gallery/tv/8")[1] == dict(disc=False, figure=False, seasons=[])
        assert sum(a.startswith("/v3/tv/") for a in asked) == 1, asked

        code, disc = get("cinema/gallery/movie/1/disc", raw=True)
        # Cut to the disc itself, and no larger than it is shown.
        assert code == 200 and disc[:4] == b"\x89PNG" and struct.unpack(">II", disc[16:24]) == (480, 480), struct.unpack(">II", disc[16:24])
        assert "/fanart/dvd.png" not in asked and "/fanart/second.png" not in asked, asked
        code, figure = get("cinema/gallery/tv/7/figure", raw=True)
        assert code == 200 and struct.unpack(">II", figure[16:24]) == (109, 259), struct.unpack(">II", figure[16:24])
        assert get("cinema/gallery/tv/7/season-2", raw=True) == (200, JPEG)
        before = len(asked)
        assert get("cinema/gallery/movie/1/disc", raw=True)[1] == disc and get("cinema/gallery/movie/1")[0] == 200 and len(asked) == before
        for path in ("movie/2/disc", "tv/7/season-1", "tv/7/season-4", "tv/7/season-0", "tv/7/season-02", "tv/7/disc", "movie/1/figure", "movie/1/lettering", "book/1/disc", "tv/7/..%2f..%2frequest.db"):
            assert get("cinema/gallery/" + path)[0] == 404, path
        assert not any("private" in a for a in asked), asked

        # ---- On the page ----
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"))
        page = browser.new_page(service_workers="block", viewport=dict(width=1366, height=768), base_url="http://" + address)
        page.set_default_timeout(12000)
        errors, away = [], []
        page.route("**/api/v1/art/**", lambda r: r.fulfill(body=JPEG, content_type="image/jpeg"))
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route(re.compile("^https://"), lambda r: (away.append(r.request.url), r.fulfill(body=JPEG, content_type="image/jpeg", headers={"Access-Control-Allow-Origin": "*"}) if "image.tmdb.org" in r.request.url else r.abort()))
        page.route("**/api/v1/debrid/capabilities", lambda r: r.fulfill(json=dict(movie_requests=True, show_requests=True, pictures=True)))
        page.route("**/api/v1/watching", lambda r: r.fulfill(json=[]))
        page.route("**/api/v1/books/browse?*", lambda r: r.fulfill(json=[]))
        going = dict(state="waiting", progress=.42, message="TorBox is downloading it.", choice=dict(name="x", source="Shelf", quality="1080p", size=6e9, seeders=9, matched="id", wait=True, cached=False, checked=True))
        page.route("**/api/v1/movies/request", lambda r: r.fulfill(json=going))
        page.goto("/movie/1/film", wait_until="domcontentloaded")
        request = page.get_by_role("button", name="Request movie")
        request.wait_for()
        assert page.locator(".disc").count() == 0
        request.click()
        page.locator(".fntray .disc.real .ring").wait_for()
        assert page.evaluate("getComputedStyle(document.querySelector('.disc')).getPropertyValue('--share').trim()") == "0.42"
        assert page.locator(".fntray .plate img").get_attribute("src") == "/api/v1/cinema/gallery/movie/1/disc"
        page.screenshot(path=os.environ.get("SHOT", str(Path(tmp) / "shot.png")))
        # Without a real one, it is printed with the poster.
        page.goto("/movie/3/film", wait_until="domcontentloaded")
        request.click()
        page.locator(".fntray .disc:not(.real)").wait_for()
        assert page.locator(".fntray .plate img").get_attribute("src").startswith("https://image.tmdb.org/")
        # The list of downloads has it too, and it never lies on the words.
        page.route("**/api/v1/asks", lambda r: r.fulfill(json=[dict(id=1, subject="a", kind="movie", title="Film 1", poster="https://image.tmdb.org/t/p/w500/p.jpg", year=2001, tmdb="1", season=None, quality=None, state="working", message="On it.", progress=.5, other=False, at=1)]))
        page.set_viewport_size(dict(width=390, height=844))
        page.goto("/downloads", wait_until="domcontentloaded")
        page.locator(".reel .disc.real").wait_for()
        tray, words = page.locator(".reel .tray").bounding_box(), page.locator(".reel .info").bounding_box()
        assert tray["x"] + tray["width"] <= words["x"], (tray, words)

        # A show: the character stands in front of the banner, and each season has its own picture.
        page.set_viewport_size(dict(width=1366, height=768))
        page.goto("/tv-shows", wait_until="domcontentloaded")
        page.locator(".fnfigure").wait_for()
        page.goto("/tv/7/show", wait_until="domcontentloaded")
        page.locator(".fnfigure").wait_for()
        scenes = page.locator(".fnstage .ofseason")
        expect(scenes).to_have_count(0)
        for season in (2, 3):
            page.get_by_role("radio", name="Season %d" % season).check()
            expect(scenes.last).to_have_attribute("src", "/api/v1/cinema/gallery/tv/7/season-%d" % season)
            # The one before is gone once this one has faded in.
            expect(scenes).to_have_count(1)
        page.get_by_role("radio", name="Season 1").check()
        expect(scenes).to_have_count(0)
        expect(page.locator(".fncredit")).to_contain_text("Lettering and pictures from fanart.tv.")
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        assert not [u for u in away if "fanart" in u], away
        assert not errors, errors
        browser.close()

        # ---- Afterwards ----
        app.terminate()
        app.wait()
        app = start()
        before = len(asked)
        assert get("cinema/gallery/movie/1/disc", raw=True)[1] == disc and get("cinema/gallery/tv/7")[1]["figure"] and len(asked) == before, "Kept in the data folder"
        app.terminate()
        app.wait()
        app = start(REQUEST_FANART_API_KEY="")
        assert get("cinema/gallery/movie/1")[0] == 503 and get("debrid/capabilities")[1]["pictures"] is False
        log.seek(0)
        assert "secret" not in log.read()
        print("Pictures smoke passed: real discs, printed discs, seasons, a character, what isn't a picture, restart")
    finally:
        app.terminate()
        app.wait()
