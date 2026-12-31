"""What Request remembers about movies, shows, books and Jellyfin between restarts: shown at once, renewed behind.
Run from the repository root after both builds. Needs playwright."""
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

import ready
from playwright.sync_api import sync_playwright

asked, down = [], set()
line = {"now": "The first line."}
shelf = ["Old Friend"]
in_theatres = time.strftime("%Y-%m-%d", time.gmtime(time.time() - 9 * 86400))


class Fake(BaseHTTPRequestHandler):
    def do_GET(self):
        url = urlsplit(self.path)
        path, q = url.path, {k: v[0] for k, v in parse_qs(url.query).items()}
        asked.append(path)
        if path.startswith("/3/"):
            if "tmdb" in down:
                return self.answer({}, 503)
            if path in ("/3/movie/1", "/3/movie/2"):
                n = int(path[-1])
                return self.answer(dict(id=n, title="Old Film" if n == 1 else "New Film", release_date="1994-09-23" if n == 1 else in_theatres, status="Released",
                                        tagline=line["now"], overview="A story.", runtime=100, imdb_id=None, credits={}, recommendations={}))
            if path == "/3/tv/3":
                return self.answer(dict(id=3, name="Finished Show", first_air_date="2008-01-20", status="Ended", last_episode_to_air=dict(air_date="2013-09-29", season_number=1),
                                        number_of_seasons=1, seasons=[dict(season_number=1, episode_count=1, air_date="2008-01-20")], external_ids={}))
            if path == "/3/tv/3/season/1":
                return self.answer(dict(episodes=[dict(episode_number=1, name="One", air_date="2008-01-20", runtime=50)]))
            if path == "/3/trending/movie/week":
                return self.answer(dict(results=[dict(id=1, media_type="movie", title="Old Film", release_date="1994-09-23")]))
            return self.answer(dict(results=[]))
        if path == "/1.0/catalog/products":
            if "audible" in down:
                return self.answer({}, 503)
            return self.answer(dict(products=[dict(title="A Book", language="english", authors=[dict(name="Ann Author")], narrators=[dict(name="Rae Reader")], runtime_length_min=300,
                                                   rating=dict(overall_distribution=dict(average_rating=4.5, num_ratings=900)))]))
        if path == "/Items":
            if "jellyfin" in down:
                return self.answer({}, 503)
            time.sleep(.6 if "slow" in down else 0)
            rows = [dict(Id="%032x" % (n + 1), Type="Movie", Name=name, ProductionYear=2001, ProviderIds={}) for n, name in enumerate(shelf)]
            return self.answer(dict(Items=rows if q.get("StartIndex") == "0" else [], TotalRecordCount=len(rows)))
        self.answer({}, 404)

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
    file = Path(tmp) / "known.db"
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=tmp, REQUEST_ENABLE_CINEMA="true", REQUEST_ENABLE_ARCHIVE="false", REQUEST_TMDB_TOKEN="tmdb-secret",
               REQUEST_TMDB_API_URL=here, REQUEST_AUDIBLE_API_URL=here, REQUEST_JELLYFIN_URL=here, REQUEST_JELLYFIN_API_KEY="jelly-secret")
    log = open(Path(tmp) / "log", "w+")
    app = None

    def start():
        global app
        app = subprocess.Popen(["target/debug/request"], env=env, stdout=log, stderr=log)
        ready.wait(address)

    def stop():
        app.terminate()
        app.wait()

    def later(key="%"):
        """The answers are past their time now."""
        stop()
        with sqlite3.connect(file) as db:
            assert db.execute("UPDATE answers SET fresh=0 WHERE key LIKE ?", (key,)).rowcount, key
        db.close()
        start()

    def get(path, **headers):
        """The answer, and whether a newer one is on its way."""
        try:
            with urlopen(Request("http://%s/api/v1/%s" % (address, path), headers={k.replace("_", "-"): v for k, v in headers.items()}), timeout=30) as r:
                return json.loads(r.read()), r.headers["x-old"] == "1"
        except HTTPError as e:
            return e.code, None

    def questions(path):
        before = len(asked)
        out = get(path)
        time.sleep(.3)
        return out, [a for a in asked[before:]]

    book = "books/about/sound?title=A+Book&author=Ann+Author"
    everything = ["cinema/title/movie/1", "cinema/title/tv/3", "cinema/episodes/3/1", "cinema/discover/movies", book]
    start()
    try:
        # ---- A restart forgets nothing ----
        first = [get(p) for p in everything]
        assert all(v and old is False for v, old in first), first
        time.sleep(.5)
        stop()
        start()
        for path, before in zip(everything, first):
            assert questions(path) == (before, []), path
        # An old film stays for a month, one in the cinema for hours.
        with sqlite3.connect(file) as db:
            fresh = lambda key: db.execute("SELECT fresh-unixepoch() FROM answers WHERE key=?", (key,)).fetchone()[0] / 3600
            assert get("cinema/title/movie/2")[0]["home"]["out"] is False
            time.sleep(.3)
            assert 700 < fresh("movie/1") <= 720 and 5 < fresh("movie/2") <= 6 and 700 < fresh("tv/3") <= 720, "How long they last"
            assert not [r for r in db.execute("SELECT value FROM answers") if "secret" in r[0]]
        db.close()

        # ---- What was known comes first, and the news follows ----
        line["now"] = "A better line."
        later()
        (told, old), _ = questions("cinema/title/movie/1")
        assert (told["tagline"], old) == ("The first line.", True)
        told, old = get("cinema/title/movie/1", x_newest="1")
        assert (told["tagline"], old) == ("A better line.", False)
        assert get("cinema/title/movie/1") == (told, False)
        # Nobody answers: the last answer is better than an error, and it isn't asked for again and again.
        down.add("tmdb")
        down.add("audible")
        later()
        for path in everything:
            assert get(path)[0] and get(path, x_newest="1")[0], path
        before = len(asked)
        assert get("cinema/title/movie/1") == (told, False) and len(asked) == before
        assert get("cinema/title/movie/9")[0] == 502
        down.clear()

        # ---- On the page ----
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"))
        page = browser.new_page(service_workers="block", viewport=dict(width=390, height=844), base_url="http://" + address)
        page.set_default_timeout(12000)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route("https://**", lambda r: r.abort())
        page.add_init_script("""window.lines=[];new MutationObserver(()=>{const t=document.querySelector('.fnline')?.textContent;if(t&&lines.at(-1)!==t)lines.push(t)}).observe(document,{childList:true,subtree:true,characterData:true})""")
        line["now"] = "The best line."
        later("movie/1")
        page.goto("/movie/1/old-film", wait_until="domcontentloaded")
        page.get_by_text("The best line.").wait_for()
        assert [x for x in page.evaluate("lines") if x.endswith("line.")] == ["A better line.", "The best line."], page.evaluate("lines")
        # The shelf from last time is there before Jellyfin has answered. A new title joins by itself.
        page.goto("/", wait_until="domcontentloaded")
        row = page.locator(".fnrow").filter(has=page.get_by_role("heading", name="In Jellyfin"))
        row.locator(".fntile", has_text="Old Friend").wait_for()
        shelf.append("New Friend")
        later("jellyfin/%")
        down.add("slow")
        page.reload(wait_until="domcontentloaded")
        row.locator(".fntile", has_text="Old Friend").wait_for()
        assert row.locator(".fntile").count() == 1
        row.locator(".fntile", has_text="New Friend").wait_for()
        down.clear()
        # Jellyfin sleeps, and the shelves stay.
        later("jellyfin/%")
        down.add("jellyfin")
        page.reload(wait_until="domcontentloaded")
        row.locator(".fntile", has_text="New Friend").wait_for()
        assert not errors, errors
        browser.close()

        # ---- A damaged file is started over ----
        stop()
        file.write_bytes(b"This is no database." * 400)
        for end in ("-wal", "-shm"):
            Path(str(file) + end).unlink(missing_ok=True)
        start()
        (told, old), again = questions("cinema/title/movie/1")
        assert told["tagline"] == "The best line." and "/3/movie/1" in again, (told, again)
        time.sleep(.3)
        with sqlite3.connect(file) as db:
            assert db.execute("SELECT count(*) FROM answers").fetchone()[0] >= 1
        db.close()
        log.seek(0)
        assert "secret" not in log.read()
        print("Known smoke passed: restarts, old answers first, outages, the page catching up, a damaged file")
    finally:
        stop()
