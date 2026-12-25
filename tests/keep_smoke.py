"""Picture quality, Keep, and titles TorBox lets go of. Loopback TMDB, Prowlarr, TorBox and Jellyfin.
Run from the repository root after both builds. Needs playwright and cryptography."""
import hashlib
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
from urllib.error import HTTPError
from urllib.parse import parse_qs, urlsplit
from urllib.request import Request, urlopen

import fake_cdn
from phone import Phone, signed
from playwright.sync_api import sync_playwright

GB = 10**9
lock = threading.Lock()
submits, deleted, edits, opened, searches = [], [], [], [], []
account, cache, releases = {}, {}, []
views, names, airlock = {}, {}, {"answer": None}
MOVIES = {}
# One phone asks for everything here. The other belongs to someone else in the house.
mine, other = Phone("mine"), Phone("other")


def h(name):
    return hashlib.sha1(name.encode()).hexdigest()


def release(title, tag, size, seeders, names=None, cached=True):
    """One release on the indexer, and what is inside when TorBox has it cached."""
    name = title.replace(" ", ".") + "." + tag
    releases.append((name, h(name), int(size * GB), seeders))
    if cached:
        cache[h(name)] = [dict(name="x/" + n, size=int(size * GB) // len(names or [1])) for n in names or [name + ".mkv"]]
    return h(name)


def movie(number, title, *tags):
    MOVIES[number] = title
    return [release(title + " 2024", *t) for t in tags]


sharp = movie(1, "Sharp Film", ("1080p.WEB", 6, 900), ("2160p.WEB.DV", 16, 800), ("2160p.WEB.HDR", 15, 40), ("720p.WEB", 3, 50))
bad = movie(9, "Grainy Film", ("1080p.WEB", 6, 900), ("2160p.A", 15, 90), ("2160p.B", 15, 40))
plain = movie(2, "Plain Film", ("1080p.WEB", 6, 90))
first = movie(3, "First Film", ("1080p.WEB", 6, 90), ("2160p.WEB", 15, 9))
stuck = movie(4, "Stuck Film", ("1080p.WEB", 6, 90), ("2160p.REFUSED", 15, 9))
sleepy = movie(5, "Sleepy: The Film", ("1080p.WEB", 6, 90))
restless = movie(6, "Restless Film", ("1080p.A", 6, 900), ("1080p.B", 6, 90), ("1080p.C", 6, 9))
watched = movie(7, "Watched Film", ("1080p.A", 6, 90), ("1080p.B", 6, 9))
lonely = movie(8, "Lonely Film", ("1080p.WEB", 6, 90))
many = [movie(20 + n, "Crowd %s Film" % "ABCDEF"[n], ("1080p.WEB", 6, 90))[0] for n in range(6)]
season = release("Our Show", "S01.1080p.WEB", 4, 50, ["Our.Show.S01E%02d.1080p.mkv" % n for n in range(1, 5)])


class Fake(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def reply(self, value, status=200, kind="application/json"):
        body = value if isinstance(value, bytes) else json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        try:
            self.wfile.write(body)
        except OSError:
            pass

    def torbox(self, data):
        self.reply(dict(success=True, error=None, detail="", data=data))

    def do_GET(self):
        url = urlsplit(self.path)
        q = {k: v[0] for k, v in parse_qs(url.query).items()}
        path = url.path
        # A download link works only while TorBox has the file.
        if path.startswith("/dld/") and not account.get(int(path.split("/")[2]), {}).get("download_present"):
            return self.reply({}, 404)
        if fake_cdn.serve(self):
            return
        # TMDB
        if found := re.fullmatch(r"/3/movie/(\d+)", path):
            n = int(found[1])
            if n not in MOVIES:
                return self.reply({}, 404)
            return self.reply(dict(id=n, title=MOVIES[n], release_date="2024-02-01", runtime=100, overview="A film.", vote_count=90, vote_average=7.1))
        if path == "/3/tv/77":
            show = dict(id=77, name="Our Show", original_name="Our Show", first_air_date="2019-03-01", origin_country=["US"], external_ids={},
                        next_episode_to_air=None, number_of_seasons=1, seasons=[dict(season_number=1, episode_count=4, air_date="2019-03-01")])
            show["season/1"] = dict(air_date="2019-03-01", episodes=[dict(episode_number=e, runtime=45, air_date="2020-01-01") for e in range(1, 5)])
            return self.reply(show)
        if path.startswith("/3/"):
            return self.reply(dict(results=[]))
        # Prowlarr
        if path == "/api/v1/indexer":
            return self.reply([dict(id=1, name="Shelf", enable=True, protocol="torrent", supportsSearch=True, capabilities=dict(
                movieSearchParams=["q"], tvSearchParams=["q"], categories=[dict(id=2000), dict(id=5000)]))])
        if path in ("/api/v1/indexerstatus", "/api/v1/health"):
            return self.reply([])
        if path == "/api/v1/system/status":
            return self.reply(dict(version="2.9.9"))
        if path == "/api/v1/search":
            searches.append(q["query"])
            words = [w for w in re.split(r"\W+", q["query"].lower()) if w]
            return self.reply([dict(indexerId=1, protocol="torrent", title=t, infoHash=x, size=s, seeders=p) for t, x, s, p in releases
                               if re.split(r"\W+", t.lower())[:len(words)] == words])
        # Jellyfin
        if path == "/Library/VirtualFolders":
            return self.reply([])
        if path == "/Users":
            return self.reply([dict(Id="u1", Name="One")])
        if path == "/Items" and "ids" in q:
            return self.reply(dict(Items=[dict(names.get(i, {}), Id=i, Type="Movie", UserData=views.get(i, dict(Played=False))) for i in q["ids"].split(",")]))
        if path == "/Items" and "SearchTerm" in q or q.get("IncludeItemTypes") == "Movie,Series":
            return self.reply(dict(Items=[], TotalRecordCount=0))
        if path == "/Items":
            root = movies if q["IncludeItemTypes"] == "Movie" else shows
            files = sorted(root.rglob("*.strm")) if q["StartIndex"] == "0" else []
            return self.reply(dict(Items=[dict(Id=h(str(f))[:32], SeasonId=h(str(f.parent))[:32], Path=str(f)) for f in files]))
        if path.startswith("/Videos/"):
            return self.reply(b"video", 206, "video/mp4")
        if path.startswith("/Items/"):
            return self.reply({}, 404)
        # TorBox
        if path.endswith("/requestdl"):
            opened.append((int(q["torrent_id"]), int(q["file_id"])))
            return self.torbox("http://127.0.0.1:%d/dld/%s?token=torbox-key" % (self.server.server_port, q["torrent_id"]))
        if path.endswith("/checkcached"):
            return self.torbox([dict(hash=x, files=cache[x]) for x in q["hash"].split(",") if x in cache])
        assert path == "/v1/api/torrents/mylist", path
        if "id" in q:
            return self.torbox(account.get(int(q["id"])))
        rows = [account[n] for n in sorted(account)]
        self.torbox(rows[int(q.get("offset", 0)):][:int(q.get("limit", 1000))])

    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if self.path == "/Library/Refresh":
            return self.reply({})
        if self.path.startswith("/push/"):
            signed(self.headers["Authorization"], host)
            next(p for p in (mine, other) if self.path == "/push/" + p.name).receive(raw)
            return self.reply(b"", 201)
        if self.path.endswith("/controltorrent"):
            body = json.loads(raw)
            assert body["operation"] == "delete"
            gone = account.pop(body["torrent_id"], None)
            if gone is None:
                return self.reply(dict(success=False, error="ITEM_NOT_FOUND"), 404)
            deleted.append(gone["hash"])
            return self.torbox(None)
        assert self.path == "/v1/api/torrents/createtorrent" and b"add_only_if_cached" in raw, self.path
        with lock:
            found = next((x for x in cache if x.encode() in raw), None)
            if found is None or found == stuck[1]:
                return self.reply(dict(success=False, error="DOWNLOAD_NOT_CACHED", detail="secret-detail"), 400)
            if any(i["hash"] == found for i in account.values()):
                return self.reply(dict(success=False, error="DUPLICATE_ITEM"), 409)
            submits.append(found)
            n = len(submits)
            # The same files get new numbers every time.
            files = [dict(f, id=i + 10 * n) for i, f in enumerate([dict(name="x/readme.nfo", size=9)] * (n % 3) + cache[found])]
            account[n] = dict(id=n, hash=found, name="x", download_present=True, download_state="cached", files=files, airlocked=False,
                              tags=["family"], alternative_hashes=[])
        self.torbox(dict(torrent_id=n))

    def do_PUT(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert self.path == "/v1/api/torrents/edittorrent", self.path
        edits.append(body)
        if airlock["answer"]:
            status, code = airlock["answer"]
            return self.reply(dict(success=False, error=code, detail="secret-detail", data=None), status)
        account[body["torrent_id"]]["airlocked"] = body["airlocked"]
        self.torbox(None)


def expire(which, uncache=False):
    """What TorBox does after 30 days without a play. The entry stays, without its files."""
    n = next(n for n, i in account.items() if i["hash"] == which)
    account[n].update(download_present=False, download_state="expired", files=None)
    if uncache:
        cache.pop(which, None)
    return n


with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1", 0), Fake) as fake, sync_playwright() as pw:
    fake.daemon_threads = True
    threading.Thread(target=fake.serve_forever, daemon=True).start()
    data = Path(tmp).resolve()
    shows, movies = data / "shows", data / "movies"
    shows.mkdir()
    movies.mkdir()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    base, host = "http://" + address, "http://127.0.0.1:%d" % fake.server_port
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_WATCHED_SECONDS="2", REQUEST_LOST_SECONDS="2", REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=str(data),
               REQUEST_PUSH_FIXTURE="true",
               REQUEST_TMDB_API_URL=host + "/", REQUEST_TMDB_TOKEN="tmdb-token",
               REQUEST_TORBOX_API_URL=host + "/", REQUEST_TORBOX_API_KEY="torbox-key",
               REQUEST_STREAM_MOVIES_DIR=str(movies), REQUEST_JELLYFIN_MOVIES_PATH=str(movies),
               REQUEST_STREAM_SHOWS_DIR=str(shows), REQUEST_JELLYFIN_SHOWS_PATH=str(shows),
               REQUEST_STREAM_BASE_URL=base, REQUEST_JELLYFIN_URL=host, REQUEST_JELLYFIN_API_KEY="jelly",
               REQUEST_MOVIE_INDEXERS="1", REQUEST_PROWLARR_URL=host, REQUEST_PROWLARR_API_KEY="prowl")
    for name in ("CINEMA", "MOVIE_REQUESTS", "TORBOX", "STREAM_POC"):
        env["REQUEST_ENABLE_" + name] = "true"
    log = open(data / "log", "w+")
    app = subprocess.Popen(["target/debug/request"], env=env, stdout=log, stderr=log)
    answers, device = [], {}

    def api(path, body=None, code=200, post=False):
        payload = json.dumps(body).encode() if body is not None else b"" if post else None
        req = Request(base + "/api/v1/" + path, data=payload, headers={"Content-Type": "application/json", "Origin": base, **device})
        try:
            with urlopen(req, timeout=60) as res:
                status, raw = res.status, res.read().decode()
        except HTTPError as e:
            status, raw = e.code, e.read().decode()
        answers.append(raw)
        assert code in (None, status), (path, body, status, raw)
        return json.loads(raw) if raw else None

    def ask(number, code=200, **more):
        return api("movies/request", dict(title=MOVIES[number], year=2024, tmdb=number, **more), code)

    def shelf(number):
        return next((w for w in api("watching") if w["kind"] == "movie" and w["tmdb"] == str(number)), None)

    def file_of(number):
        word = MOVIES[number].split(":")[0]
        return [f for f in movies.rglob("*.strm") if f.stem.startswith(word)]

    def play(strm):
        req = Request(strm.read_text().strip(), headers={"Range": "bytes=0-99"})
        try:
            with urlopen(req, timeout=40) as res:
                assert res.read() == fake_cdn.DATA[:100]
                return res.status
        except HTTPError as e:
            return e.code

    def heard(phone):
        """Its messages, without the offers to clear out what was watched."""
        return [m for m in phone.inbox if not m["title"].startswith("Finished with")]

    def until(check, seconds=25):
        end = time.time() + seconds
        while time.time() < end:
            if value := check():
                return value
            time.sleep(.3)
        raise AssertionError(("Never happened", api("watching"), api("asks")))

    try:
        for _ in range(100):
            try:
                urlopen(base + "/readyz", timeout=2)
                break
            except OSError:
                time.sleep(.1)

        api("push", other.subscription(host))
        device["X-Request-Device"] = api("push", mine.subscription(host))["device"]

        # ---- Picture quality ----
        assert api("quality") == dict(usual="1080p")
        api("quality", dict(usual="8K"), 400)
        ask(1, 400, quality="4K")
        ask(1, 400, switch=True)
        # 4K goes first, and never the copy that only screens with Dolby Vision show properly.
        got = ask(1, quality="2160p")
        assert submits == [sharp[2]] and got["choice"]["quality"] == "2160p" and "notes" not in got, got
        assert [o["quality"] for o in got["options"]] == ["2160p", "1080p", "720p"], got
        assert shelf(1)["quality"] == "2160p" and shelf(1)["title"] == "Sharp Film"
        # Switching keeps the good old copy around, so going back needs no search and no new transfer.
        old, count = file_of(1)[0].read_text(), len(searches)
        got = ask(1, next=True, switch=True, quality="720p")
        assert submits[1:] == [sharp[3]] and got["state"] == "available" and got["choice"]["quality"] == "720p", got
        assert len(file_of(1)) == 1 and file_of(1)[0].read_text() != old and shelf(1)["quality"] == "720p"
        got = ask(1, next=True, switch=True, quality="2160p")
        assert got["choice"]["quality"] == "2160p" and submits[1:] == [sharp[3]] and len(searches) == count, got
        assert play(file_of(1)[0]) == 206

        # Without such a copy a new request takes the next best and says so. A switch changes nothing.
        got = ask(2, quality="2160p")
        assert got["choice"]["quality"] == "1080p" and got["notes"][0] == "No 4K copy is ready, so this one is 1080p.", got
        before = file_of(2)[0].read_text()
        got = ask(2, 404, next=True, switch=True, quality="2160p")
        assert got["message"].startswith("No 4K copy is ready, so nothing changed.") and not got["replaceable"], got
        assert file_of(2)[0].read_text() == before and play(file_of(2)[0]) == 206
        assert api("asks") == [] and shelf(2)["state"] == "available"

        # TorBox turns the new copy down. The old one never left Jellyfin.
        assert ask(4)["choice"]["quality"] == "1080p"
        before = file_of(4)[0].read_text()
        got = ask(4, 422, next=True, switch=True, quality="2160p")
        assert got["message"] == "TorBox couldn't add this copy. The copy in Jellyfin stays.", got
        assert file_of(4)[0].read_text() == before and ask(4)["choice"]["quality"] == "1080p"
        for a in api("asks"):
            api("asks/%d/dismiss" % a["id"], code=204, post=True)

        # A movie from before names and numbers were kept gets both from Jellyfin.
        def forgetful():
            db = sqlite3.connect(data / "request.db", timeout=20)
            db.execute("UPDATE stream_movies SET name=NULL,tmdb=NULL WHERE title_key='plainfilm'")
            db.commit()
            db.close()
        strange = re.search(r"id=(\w+)", shelf(2)["link"])[1]
        names[strange] = dict(Name="Plain Film, Properly", ProviderIds=dict(Tmdb="2"))
        forgetful()
        until(lambda: (shelf(2) or {}).get("title") == "Plain Film, Properly")

        # Another copy than a bad 4K one is another 4K one, not the household's usual 1080p.
        assert ask(9, quality="2160p")["choice"]["name"].endswith("2160p.A")
        assert ask(9, next=True)["choice"]["name"].endswith("2160p.B") and shelf(9)["quality"] == "2160p"

        # The household can want 4K first everywhere.
        assert api("quality", dict(usual="2160p")) == api("quality") == dict(usual="2160p")
        assert ask(3)["choice"]["quality"] == "2160p" and submits[-1] == first[1]
        api("quality", dict(usual="1080p"))

        # ---- Keep ----
        n = shelf(3)["id"]
        got = api("watching/movie/%d/keep" % n, post=True)
        assert got["kept"] and shelf(3)["kept"], got
        locked = next(i for i in account.values() if i["hash"] == first[1])
        assert edits == [dict(torrent_id=locked["id"], airlocked=True, tags=["family"])] and locked["airlocked"]
        api("watching/movie/%d/keep" % n, post=True)
        assert len(edits) == 1, "It was in AirLock already"
        # Another copy takes its place in AirLock.
        assert ask(3, next=True, switch=True, quality="1080p")["choice"]["quality"] == "1080p"
        until(lambda: [i["airlocked"] for i in account.values() if i["hash"] in first] == [False, True])
        assert shelf(3)["kept"]
        got = api("watching/movie/%d/let-go" % shelf(3)["id"], post=True)
        assert not got["kept"] and not shelf(3)["kept"] and not any(i["airlocked"] for i in account.values())
        # Full, or not in the plan. TorBox's own text stays on the server.
        n = shelf(3)["id"]
        airlock["answer"] = (429, "AIRLOCK_LIMIT_REACHED")
        assert api("watching/movie/%d/keep" % n, code=409, post=True)["message"].startswith("Your AirLock is full.")
        airlock["answer"] = (403, "UPGRADE_REQUIRED")
        assert "paid plan" in api("watching/movie/%d/keep" % n, code=409, post=True)["message"]
        airlock["answer"] = None
        assert not shelf(3)["kept"]
        # A kept title whose new copy doesn't fit is no longer kept, and the answer says so.
        assert api("watching/movie/%d/keep" % n, post=True)["kept"]
        airlock["answer"] = (429, "AIRLOCK_LIMIT_REACHED")
        got = ask(3, next=True, switch=True, quality="2160p")
        assert got["notes"][-1].startswith("It isn't kept any more. Your AirLock is full.") and not shelf(3)["kept"], got
        airlock["answer"] = None
        api("watching/movie/999/keep", code=404, post=True)

        # ---- TorBox lets go of it ----
        # Still in its shared cache: the same copy is back while the player waits, under new numbers.
        assert ask(5)["state"] == "available" and shelf(5)["title"] == "Sleepy: The Film"
        strm, item = file_of(5)[0], shelf(5)["link"]
        before, count = strm.read_text(), len(searches)
        away = expire(sleepy[0])
        time.sleep(7)
        assert shelf(5)["state"] == "available" and shelf(5)["lost"] is None and submits.count(sleepy[0]) == 1, "Only a play brings it back"
        got = play(strm)
        assert got == 206 and submits.count(sleepy[0]) == 2 and away not in account, (got, submits.count(sleepy[0]), away, sorted(account), deleted[-2:], open(data / "log").read()[-900:])
        back = next(n for n, i in account.items() if i["hash"] == sleepy[0])
        video = next(f["id"] for f in account[back]["files"] if f["name"].endswith(".mkv"))
        assert opened[-1] == (back, video) and len(searches) == count, opened[-3:]
        assert strm.read_text() == before and shelf(5)["link"] == item, "Jellyfin never noticed"

        # A season comes back the same way, every episode.
        assert api("shows/request", dict(tmdb=77, season=1))["total"] == 4
        expire(season)
        files = sorted(shows.rglob("*.strm"))
        for n, f in enumerate(files, 1):
            assert play(f) == 206
            held = next(i for i in account.values() if i["hash"] == season)
            assert dict((x["id"], x["name"]) for x in held["files"])[opened[-1][1]].endswith("S01E%02d.1080p.mkv" % n)
        assert submits.count(season) == 2

        # Nowhere any more: another copy takes over by itself, once.
        ask(6)
        assert submits[-1] == restless[0]
        old = file_of(6)[0].read_text()
        expire(restless[0], uncache=True)
        until(lambda: submits[-1] == restless[1] and shelf(6)["state"] == "available")
        assert len(file_of(6)) == 1 and file_of(6)[0].read_text() != old and play(file_of(6)[0]) == 206
        assert api("asks") == []
        time.sleep(1)
        assert not mine.inbox and not other.inbox, "Nobody was waiting for any of this"
        # The second time nobody seems to miss it, so Request asks first.
        expire(restless[1], uncache=True)
        gone = until(lambda: (shelf(6)["lost"] or {}).get("why"))
        assert gone == "Request already brought it back once." and submits[-1] == restless[1]
        # Pressing play is an answer too.
        assert play(file_of(6)[0]) == 503
        until(lambda: submits[-1] == restless[2] and shelf(6)["state"] == "available" and not shelf(6)["lost"])
        assert play(file_of(6)[0]) == 206
        # Nobody knows who sits in front of the TV, so everyone hears.
        until(lambda: mine.inbox and other.inbox, 5)
        assert mine.titles() == other.titles() == ["Restless Film is back"], mine.inbox
        assert mine.inbox[0]["body"].startswith("TorBox had let it go") and mine.inbox[0]["play"] == shelf(6)["link"], mine.inbox

        # What someone has finished isn't searched for again. It only waits to be cleared out.
        ask(7)
        views[re.search(r"id=(\w+)", shelf(7)["link"])[1]] = dict(Played=True, PlaybackPositionTicks=0)
        until(lambda: shelf(7)["watched"])
        expire(watched[0], uncache=True)
        assert until(lambda: (shelf(7)["lost"] or {}).get("why")) == "Someone here has already watched it."
        assert submits[-1] == watched[0] and shelf(7)["watched"]
        assert api("watching/movie/%d/done" % shelf(7)["id"], post=True)["message"] == "Removed from Jellyfin and TorBox."
        assert shelf(7) is None and not file_of(7) and deleted[-1] == watched[0]

        # Nothing else exists. The page says why, and trying again is one tap.
        ask(8)
        expire(lonely[0], uncache=True)
        gone = until(lambda: next((a for a in api("asks") if a["state"] == "failed"), None))
        news = until(lambda: heard(mine)[1:], 5)[0]
        assert news["title"] == "Lonely Film is gone for now" and news["url"] == "/?view=downloads", news
        assert news["body"].startswith("TorBox let it go. No other suitable copy is ready."), news
        assert gone["title"] == "Lonely Film" and gone["message"].startswith("No other suitable copy is ready.") and gone["subject"] == shelf(8)["subject"], gone
        count = len(searches)
        api("asks/%d/again" % gone["id"], code=202, post=True)
        until(lambda: api("asks") and api("asks")[0]["state"] == "failed" and api("asks")[0]["at"] >= gone["at"])
        assert shelf(8)["lost"]

        # The page, in a real browser at phone width.
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"))
        page = browser.new_page(service_workers="block", viewport=dict(width=390, height=844))
        page.set_default_timeout(9000)
        errors, sent = [], []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.on("request", lambda r: sent.append(r.post_data_json) if r.url.endswith("/movies/request") else None)
        page.route("https://**", lambda r: r.abort())
        ui = page.locator(".fn:not(.desktop, dialog .fn)")

        def picture():
            return ui.locator(".fncut")

        # A movie in 1080p. Asking for 4K, which doesn't exist, leaves it alone and says so.
        page.goto(base + "/movie/2/plain-film", wait_until="domcontentloaded")
        ui.get_by_role("link", name="Open in Jellyfin").wait_for()
        assert picture().get_attribute("aria-label") == "Picture quality, 1080p"
        picture().click()
        sheet = page.get_by_role("group", name="Picture quality")
        assert sheet.get_by_role("radio").count() == 3 and sheet.locator("input:checked").get_attribute("value") == "1080p"
        box = sheet.bounding_box()
        assert box["x"] >= 0 and box["x"] + box["width"] <= 390 and box["y"] >= 0, box
        page.keyboard.press("Escape")
        sheet.wait_for(state="hidden")
        picture().click()
        sheet.get_by_role("radio", name="4K").click()
        sheet.wait_for(state="hidden")
        page.screenshot(path=os.environ.get("SHOT", str(data / "shot.png")))
        ui.get_by_role("button", name="Get it in 4K").click()
        ui.get_by_text("No 4K copy is ready, so nothing changed.", exact=False).wait_for()
        assert sent[-1] == dict(title="Plain Film", year=2024, tmdb=2, quality="2160p", poll=False, next=True, switch=True), sent[-1]
        ui.get_by_role("link", name="Open in Jellyfin").wait_for()
        ui.get_by_role("button", name="Keep", exact=True).click()
        ui.get_by_role("button", name="Kept", exact=True).wait_for()
        ui.get_by_text("TorBox holds on to it until you let it go.", exact=False).wait_for()
        assert shelf(2)["kept"] and page.evaluate("document.documentElement.scrollWidth <= innerWidth")

        # One that does exist takes over, and the sheet then knows the sizes.
        page.goto(base + "/movie/1/sharp-film", wait_until="domcontentloaded")
        ui.get_by_role("button", name="Picture quality, 4K").click()
        sheet.get_by_role("radio", name="1080p").click()
        ui.get_by_role("button", name="Get it in 1080p").click()
        ui.get_by_role("button", name="Picture quality, 1080p").wait_for()
        ui.get_by_text("Jellyfin returned video data.").wait_for()
        picture().click()
        sheet.get_by_text("6.0 GB").wait_for()
        assert shelf(1)["quality"] == "1080p"

        # What TorBox let go of, on its own page and on Downloads.
        page.goto(base + "/movie/8/lonely-film", wait_until="domcontentloaded")
        ui.get_by_text("TorBox let this copy go.", exact=False).wait_for()
        ui.get_by_role("button", name="Get it again").wait_for()
        page.goto(base + "/downloads", wait_until="domcontentloaded")
        wall = page.locator("section[aria-labelledby=lot-ready]")
        assert wall.get_by_role("button", name="Let go of Plain Film, Properly").get_attribute("aria-pressed") == "true"
        assert "4K" not in wall.locator("li").filter(has_text="Sharp Film").inner_text()
        wall.get_by_role("button", name="Let go of Plain Film, Properly").click()
        wall.get_by_role("button", name="Keep Plain Film, Properly").wait_for()
        assert not shelf(2)["kept"]
        gone = page.locator("section[aria-labelledby=lot-stopped] .reel").filter(has_text="Lonely Film")
        assert "GONE" in gone.inner_text().upper() and gone.get_by_role("button", name="Get it again").is_visible()
        page.screenshot(path=os.environ.get("SHOT2", str(data / "shot2.png")), full_page=True)
        gone.get_by_role("button", name="Clear out Lonely Film").click()
        gone.wait_for(state="detached")
        assert shelf(8) is None and not file_of(8)

        # The household's own choice.
        page.goto(base + "/settings", wait_until="domcontentloaded")
        usual = page.get_by_role("group", name="Picture quality")
        usual.get_by_role("radio", name="4K").click()
        until(lambda: api("quality")["usual"] == "2160p", 5)
        page.reload(wait_until="domcontentloaded")
        usual.locator("input:checked").wait_for(state="attached")
        assert usual.locator("input:checked").get_attribute("value") == "2160p"
        api("quality", dict(usual="1080p"))
        assert not errors, errors
        browser.close()

        # Nearly everything gone at once is a wrong key, not a clean-up. Nothing is replaced.
        for n in range(6):
            ask(20 + n)
        count = len(submits)
        kept = {n: dict(i) for n, i in account.items()}
        stored = dict(cache)
        for which in list({i["hash"] for i in account.values()}):
            expire(which, uncache=True)
        tb = until(lambda: next((c for c in api("checks") if c["name"] == "TorBox" and c["state"] == "bad"), None))
        assert "aren't in this account" in tb["message"], tb
        assert len(submits) == count and all(shelf(20 + n)["lost"] is None for n in range(6))
        account.update(kept)
        cache.update(stored)
        until(lambda: next(c for c in api("checks") if c["name"] == "TorBox")["state"] == "ok")

        # Only the phone that asked heard about the one that stays away.
        assert [m["title"] for m in heard(other)] == ["Restless Film is back"], heard(other)
        assert {m["title"] for m in heard(mine)[1:]} == {"Lonely Film is gone for now"}, heard(mine)

        log.flush()
        everything = "\n".join(answers) + (data / "log").read_text()
        for secret in ("torbox-key", "tmdb-token", "prowl\"", "secret-detail"):
            assert secret not in everything, secret
        print("Keep smoke passed: quality, switching, AirLock, expiry, revival, another copy, giving up, notifications, wrong account")
    finally:
        app.terminate()
        app.wait(timeout=12)
        fake.shutdown()
        log.close()
