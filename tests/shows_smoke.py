"""TV seasons and Done watching, against loopback TMDB, Prowlarr, TorBox and Jellyfin.
Run from the repository root after both builds."""
import hashlib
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
from ready import wait as wait_until_ready
from playwright.sync_api import sync_playwright

GB = 10**9
submits, deleted, searches, refreshed, added, over = [], [], [], [], [], []
views = {}                 # What each person has watched, by Jellyfin ID
listed = {"most": 99}      # How many of Request's episodes Jellyfin shows


def h(name):
    return hashlib.sha1(name.encode()).hexdigest()


def pack(show, season, episodes, size=GB):
    return [dict(name="%s/Season %d/%s.S%02dE%02d.1080p.mkv" % (show, season, show, season, n), size=size) for n in episodes]


def numbered(files):
    return [dict(f, id=n + 40) for n, f in enumerate(files)]


SHOW = "Our.Show"
CACHE = {
    h("full"): pack(SHOW, 1, range(1, 5)) + [dict(name="Our.Show/readme.nfo", size=900)],
    h("half"): pack(SHOW, 1, (1, 2)),
    h("virus"): pack(SHOW, 1, range(1, 5)) + [dict(name="Our.Show/codec.exe", size=9000)],
    h("second"): pack(SHOW, 1, range(1, 5), GB // 2),
    h("everything"): pack(SHOW, 2, range(1, 4)) + pack(SHOW, 3, range(1, 4)),
    h("older"): pack(SHOW, 1, range(1, 5)),
    h("fourth"): pack(SHOW, 4, range(1, 4)),
}
RELEASES = {
    "Our.Show.S01.1080p.VIRUS": ("virus", 4 * GB, 9000),
    "Our.Show.S01.1080p.HALF": ("half", 4 * GB, 8000),
    "Our.Show.S01E01.1080p": ("single", GB, 9999),
    "Our.Show.UK.S01.1080p": ("uk", 4 * GB, 9999),
    "Our.Show.S01.1080p.WEB": ("full", 4 * GB, 50),
    "Our.Show.2008.S01.1080p.WEB": ("older", 4 * GB, 900),
    "Our.Show.S01.720p.WEB": ("second", 2 * GB, 20),
    "Our.Show.S04.1080p.WEB": ("fourth", 3 * GB, 40),
    "Our.Show.S02-S03.1080p.WEB": ("everything", 6 * GB, 30),
}
account = {}
weekly = {"enabled": False, "next_season": False}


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

    def torbox(self, data):
        self.reply(dict(success=True, data=data))

    def do_GET(self):
        url = urlsplit(self.path)
        q = {k: v[0] for k, v in parse_qs(url.query).items()}
        path = url.path
        if fake_cdn.serve(self):
            return
        # Ignore unrelated home-page suggestions.
        if path.startswith("/3/movie/"):
            return self.reply({}, 404)  # catalogue enrichment in a TV-only fixture
        if path == "/3/tv/88" or path.startswith(("/3/discover/", "/3/trending/")):
            return self.reply(dict(results=[]))
        # TMDB
        if path in ("/3/tv/77", "/3/tv/78"):
            assert self.headers["Authorization"] == "Bearer tmdb-token"
            other = path.endswith("78")      # Another show with the very same name.
            show = dict(id=78 if other else 77, name="Our Show", original_name="Our Show", first_air_date="2008-03-01" if other else "2019-03-01", origin_country=["US"],
                        external_ids=dict(tvdb_id=5), next_episode_to_air=None if over else dict(season_number=4), number_of_seasons=4, seasons=[
                            dict(season_number=n, episode_count=c, air_date=d) for n, c, d in
                            ((0, 2, "2019-01-01"), (1, 4, "2019-03-01"), (2, 3, "2020-03-01"), (3, 3, "2021-03-01"), (4, 3, "2024-01-01"))])
            if weekly["next_season"]:
                show["seasons"].append(dict(season_number=5, episode_count=2, air_date="2025-01-01"))
                show["next_episode_to_air"] = dict(season_number=5, episode_number=2, air_date="2999-01-01")
            for part in q["append_to_response"].split(","):
                if part.startswith("season/"):
                    n = int(part[7:])
                    if n == 5 and weekly["next_season"]:
                        show[part] = dict(air_date="2025-01-01", episodes=[
                            dict(episode_number=1, runtime=45, air_date="2025-01-01"),
                            dict(episode_number=2, runtime=45, air_date=None)])
                    if n <= 4:
                        show[part] = dict(air_date="2019-03-01", episodes=[
                            dict(episode_number=e, runtime=45, air_date="2999-01-01" if n == 4 and e == 3 and not over else "2020-01-01")
                            for e in range(1, 5 if n == 1 else 4)])
            return self.reply(show)
        if path.startswith("/3/tv/77/season/"):
            return self.reply(dict(episodes=[dict(episode_number=1, name="First night", air_date="2020-01-01", runtime=45, still_path="/a.jpg"),
                dict(episode_number=3, name="Later", air_date="2999-01-01", runtime=45)]))
        # Prowlarr
        if path == "/api/v1/indexer":
            return self.reply([dict(id=1, name="Shows", enable=True, protocol="torrent", supportsSearch=True, capabilities=dict(
                tvSearchParams=["q", "season"], categories=[dict(id=5000)]))])
        if path == "/api/v1/indexerstatus":
            return self.reply([])
        if path == "/api/v1/search":
            assert q["categories"] == "5000", q
            searches.append(q["query"])
            return self.reply([dict(indexerId=1, protocol="torrent", title=t, infoHash=h(n), size=s, seeders=p)
                               for t, (n, s, p) in RELEASES.items()])
        # Jellyfin
        if path == "/3/configuration":
            return self.reply({}, 200 if self.headers["Authorization"] == "Bearer tmdb-token" else 401)
        if path == "/Library/VirtualFolders":
            return self.reply([dict(Name="Films", CollectionType="movies", Locations=["/media/movies"]),
                               dict(Name="TV", CollectionType="tvshows", Locations=["/media/old"] + (["/media/shows"] if added else []))])
        if path == "/Sessions":
            return self.reply([])
        if path == "/Items" and q.get("IncludeItemTypes") == "Movie,Series":
            rows = [dict(Id="d" * 32, Type="Series", Name="Other Show", ProviderIds=dict(Tmdb="88"))]
            if "SearchTerm" in q:
                rows = [dict(Id="e" * 32, Type="Series", Name="Our Show", ProviderIds=dict(Tmdb="77"))]
            return self.reply(dict(Items=rows, TotalRecordCount=1))
        if path == "/Users":
            return self.reply([dict(Id="u1", Name="One"), dict(Id="u2", Name="Two")])
        if path == "/Items" and "ids" in q:
            return self.reply(dict(Items=[dict(Id=i, Type="Episode" if i=="2"*32 else "Season", UserData=views.get((q["userId"], i), dict(Played=False)))
                                          for i in q["ids"].split(",")]))
        if path == "/Items":
            assert q["IncludeItemTypes"] == "Episode", q
            files = sorted(shows.rglob("*.strm"))[:listed["most"]]
            assert q["StartIndex"] == "0"
            # Jellyfin sees the same folder somewhere else.
            return self.reply(dict(Items=[dict(Id=h(f.name)[:32], SeasonId=h(f.parent.name)[:32],
                                               Path="/media/shows/" + str(f.relative_to(shows))) for f in files]))
        if path.endswith("/Images/Primary"):
            return self.reply({}, 404)
        if path.startswith("/Shows/"):
            rows = [dict(Id="1" * 32, LocationType="Virtual", IndexNumber=2)]
            if weekly.get("partial") and q.get("season")=="3":
                rows.append(dict(Id="2"*32, ParentIndexNumber=3, IndexNumber=1, IndexNumberEnd=2))
            if weekly["enabled"] and q.get("season") == "4":
                rows.append(dict(Id="2" * 32, ParentIndexNumber=4, IndexNumber=1, RunTimeTicks=1000, Name="First night"))
            return self.reply(dict(Items=rows))
        if path.startswith("/Videos/"):
            return self.reply(b"video", 206, "video/mp4")
        # TorBox
        if path.endswith("/requestdl"):
            return self.torbox(fake_cdn.link(self.server.server_port, "torbox-key"))
        if path.endswith("/checkcached"):
            return self.torbox([dict(hash=x, files=CACHE[x]) for x in q["hash"].split(",") if x in CACHE])
        assert path.endswith("/mylist"), path
        if "id" in q:
            return self.torbox(account.get(int(q["id"])))
        self.torbox([])

    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if self.path == "/Library/Refresh":
            refreshed.append(1)
            return self.reply({})
        if self.path.endswith("/controltorrent"):
            body = json.loads(raw)
            assert body["operation"] == "delete"
            item = account.pop(body["torrent_id"], None)
            if item is None:
                return self.reply({}, 404)
            deleted.append(item["hash"])
            return self.torbox(None)
        found = next(x for x in CACHE if x.encode() in raw)
        submits.append(found)
        n = len(submits)
        account[n] = dict(id=n, hash=found, name="x", download_present=True, files=numbered(CACHE[found]))
        self.torbox(dict(torrent_id=n))


with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1", 0), Fake) as fake, sync_playwright() as pw:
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
    env.update(REQUEST_WATCHED_SECONDS="2", REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=str(data),
               REQUEST_TMDB_API_URL=host + "/", REQUEST_TMDB_TOKEN="tmdb-token",
               REQUEST_TORBOX_API_URL=host + "/", REQUEST_TORBOX_API_KEY="torbox-key",
               REQUEST_STREAM_MOVIES_DIR=str(movies), REQUEST_JELLYFIN_MOVIES_PATH="/media/movies",
               REQUEST_STREAM_SHOWS_DIR=str(shows), REQUEST_JELLYFIN_SHOWS_PATH="/media/shows",
               REQUEST_STREAM_BASE_URL=base, REQUEST_JELLYFIN_URL=host, REQUEST_JELLYFIN_API_KEY="jelly",
               REQUEST_MOVIE_INDEXERS="9", REQUEST_TV_INDEXERS="1", REQUEST_PROWLARR_URL=host, REQUEST_PROWLARR_API_KEY="prowl")
    for name in ("CINEMA", "MOVIE_REQUESTS", "TORBOX", "STREAM_POC"):
        env["REQUEST_ENABLE_" + name] = "true"
    log = open(data / "log", "w+")
    app = subprocess.Popen(["target/debug/request"], env=env, stdout=log, stderr=log)
    answers = []

    def api(path, body=None, code=200, post=False):
        payload = json.dumps(body).encode() if body is not None else b"" if post else None
        req = Request(base + "/api/v1/" + path, data=payload, headers={"Content-Type": "application/json", "Origin": base})
        try:
            with urlopen(req, timeout=60) as res:
                status, raw = res.status, res.read().decode()
        except HTTPError as e:
            status, raw = e.code, e.read().decode()
        answers.append(raw)
        assert code in (None, status), (path, body, status, raw)
        return json.loads(raw) if raw else None

    def season(n, code=200, **more):
        return api("shows/request", dict(tmdb=77, season=n, **more), code)

    def finish(n):
        w = next(w for w in api("watching") if w["season"] == n)
        return api("watching/season/%d/done" % w["id"], post=True)["message"]

    try:
        for _ in range(100):
            try:
                urlopen(base + "/readyz", timeout=2)
                break
            except OSError:
                time.sleep(.1)
        assert api("debrid/capabilities")["show_requests"]
        # Settings names the exact step that is missing.
        checks = {c["name"]: c for c in api("checks")}
        assert [checks[n]["state"] for n in ("TorBox", "Jellyfin", "Movies folder", "TMDB")] == ["ok"] * 4, checks
        assert checks["TV folder"]["message"] == "Add /media/shows to your Shows library in Jellyfin.", checks
        assert "No key reached Request" in checks["OMDb ratings"]["message"]
        added.append(1)
        assert {c["name"]: c["state"] for c in api("checks")}["TV folder"] == "ok"
        info = api("cinema/title/tv/77")["season_list"]
        assert [(s["season"], s["finished"]) for s in info] == [(1, True), (2, True), (3, True), (4, False)], info

        # Refused before anything is searched or added.
        assert "still airing" in season(4, 409)["message"]
        # Downloads remembers why, and lets go of it when told.
        ask, = api("asks")
        assert (ask["state"], ask["season"], ask["tmdb"], ask["other"]) == ("failed", 4, "77", False), ask
        assert "still airing" in ask["message"]
        for _ in range(50):
            if api("asks")[0]["title"] == "Our Show":
                break
            time.sleep(.1)
        assert api("asks")[0]["title"] == "Our Show"
        api("asks/%d/dismiss" % ask["id"], code=204, post=True)
        api("asks/%d/dismiss" % ask["id"], code=404, post=True)
        api("asks/999/again", code=404, post=True)
        assert api("asks") == []
        assert "no episode list" in season(9, 409)["message"]
        season(0, 400)
        season(1, 409, poll=True)
        for ask in api("asks"):
            api("asks/%d/dismiss" % ask["id"], code=204, post=True)
        assert not searches and not submits

        # The full, safe pack wins over an infected one, half a season, a single episode and another show.
        listed["most"] = 2
        found = season(1)
        assert found["state"] == "scanning" and (found["listed"], found["total"]) == (2, 4), found
        assert submits == [h("full")] and found["choice"]["quality"] == "1080p", found
        assert found["choice"]["matched"] == "Title and season" and found["choice"]["checked"]
        ask, = api("asks")
        assert (ask["state"], ask["progress"], ask["message"]) == ("working", .5, "Jellyfin has added 2 of 4 episodes."), ask
        api("asks/%d/dismiss" % ask["id"], code=404, post=True)     # Still running, so it stays.
        folder = shows / "Our Show (2019) [tmdbid-77]" / "Season 01"
        files = sorted(folder.iterdir())
        assert [f.name for f in files] == ["Our Show S01E0%d.strm" % n for n in range(1, 5)]
        assert "torbox-key" not in files[0].read_text() and len({f.read_text() for f in files}) == 4
        listed["most"] = 99
        found = season(1, poll=True)
        assert found["state"] == "available" and found["verified"] and found["total"] == 4, found
        assert found["link"].endswith("id=" + h("Season 01")[:32]), found
        assert api("asks") == []
        assert len(submits) == 1 and len(searches) == 1

        # Every episode plays, with seeking.
        for f in files:
            req = Request(f.read_text().strip(), headers={"Range": "bytes=100-199"})
            with urlopen(req, timeout=9) as res:
                assert res.status == 206 and res.read() == fake_cdn.DATA[100:200]
        token = files[0].read_text().strip()

        # Next best replaces the season in place.
        found = season(1, next=True)
        assert submits[-1] == h("second") and found["choice"]["quality"] == "720p", found
        assert len(list(folder.iterdir())) == 4
        try:
            urlopen(token, timeout=9)
            raise AssertionError("A replaced episode still plays")
        except HTTPError as e:
            assert e.code == 404

        # Two seasons from one pack. The first to finish must not delete the other's files.
        assert season(2)["state"] == "available" and submits[-1] == h("everything")
        count = len(submits)
        assert season(3)["state"] == "available" and len(submits) == count
        assert len(list(shows.rglob("*.strm"))) == 10
        (folder.parent / "notes.txt").write_text("mine")
        assert "another season uses them" in finish(2) and not deleted
        assert "Jellyfin and TorBox" in finish(3) and deleted == [h("everything")]
        assert "Jellyfin and TorBox" in finish(1) and deleted[-1] == h("second")
        # Only Request's own files go.
        assert [p.name for p in shows.rglob("*") if p.is_file()] == ["notes.txt"] and not folder.exists()
        assert api("watching") == [] and refreshed

        # Watched seasons can be requested again.
        assert season(2)["state"] == "available" and submits[-1] == h("everything")
        # A file someone changed is never deleted.
        changed = next(shows.rglob("*S02E01.strm"))
        original = changed.read_text()
        changed.write_text("something else")
        w = api("watching")[0]
        assert "Nothing was removed" in api("watching/season/%d/done" % w["id"], code=409, post=True)["message"]
        assert len(list(shows.rglob("*.strm"))) == 3
        changed.write_text(original)
        api("watching/other/1/done", code=404, post=True)

        # The page, in a real browser at phone width.
        browser = pw.chromium.launch()
        page = browser.new_page(service_workers="block", viewport=dict(width=390, height=844))
        page.set_default_timeout(8000)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route("https://**", lambda r: r.abort())
        page.route("**/api/v1/books/browse?*", lambda r: r.fulfill(json=[]))
        page.route("**/api/v1/cinema/discover/**", lambda r: r.fulfill(json=[dict(
            id="tmdb:tv:77", tmdb="77", kind="tv", title="Our Show", year=2019)] if "series" in r.request.url else []))
        page.goto(base, wait_until="domcontentloaded")
        ui = page.locator(".fn:not(.desktop, dialog .fn)")
        ui.get_by_role("button", name="TV Shows", exact=True).first.click()
        ui.locator(".fntile").filter(has_text="Our Show").first.click()
        pick = ui.get_by_role("group", name="Season")
        pick.wait_for()
        assert pick.locator("input:checked").get_attribute("value") == "2", "Opens on the season being watched"
        ui.get_by_role("link", name="Open season 2").wait_for()
        ui.get_by_role("button", name="Done watching").wait_for()
        ui.get_by_text("First night").wait_for()
        pick.get_by_role("radio", name="Season 4").click()
        # Both choices are visible together. Waiting for the finale must not start a subscription.
        ui.get_by_role("button", name="Subscribe", exact=True).wait_for()
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        if os.getenv("SHOT_CHOICES"):
            page.screenshot(path=os.environ["SHOT_CHOICES"])
        # A season still on the air can be asked for in advance.
        ui.get_by_role("button", name="Get it when it’s finished").click()
        ui.get_by_text("Request gets the whole season", exact=False).wait_for()
        ui.get_by_role("button", name="Waiting for the finale").wait_for()
        api("shows/subscribe", dict(tmdb=77), 409)
        assert ui.get_by_role("button", name="Done watching").count() == 0
        pick.get_by_role("radio", name="Season 3").click()
        ui.get_by_role("button", name="Request season 3").click()
        ui.get_by_text("All 3 files are ready.", exact=False).wait_for()
        ui.get_by_role("link", name="Open season 3").wait_for()
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.screenshot(path=os.environ.get("SHOT", str(data / "shot.png")))
        ui.get_by_role("button", name="Done watching").click()
        ui.get_by_text("another season uses them", exact=False).wait_for()
        ui.get_by_role("button", name="Request season 3").wait_for()
        ui.get_by_role("button", name="TV Shows", exact=True).first.click()
        ui.get_by_role("heading", name="Waiting for the finale").wait_for()
        # Everything meets on one page: what is ready, what stopped, and what waits for its finale.
        season(9, 409)
        ui.get_by_role("button", name="Downloads").click()
        ready = page.locator("section[aria-labelledby=lot-ready]")
        assert "Season 2" in ready.inner_text() and ready.get_by_role("link", name="Watch Our Show").get_attribute("href").startswith("http")
        stopped = page.locator("section[aria-labelledby=lot-stopped] .reel")
        stopped.get_by_text("no episode list", exact=False).wait_for()
        stopped.get_by_role("button", name="Try again").click()
        stopped.get_by_text("no episode list", exact=False).wait_for()
        stopped.get_by_role("button", name="Remove Our Show from the list").click()
        stopped.wait_for(state="detached")
        waiting = page.locator("section[aria-labelledby=lot-waiting] .reel")
        assert "Season 4" in waiting.inner_text()
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.screenshot(path=os.environ.get("SHOT2", str(data / "shot2.png")))
        waiting.get_by_role("link", name="Show page").click()
        ui.get_by_role("group", name="Season").wait_for()
        assert not errors, errors
        browser.close()

        # Until the last episode is out, nothing is searched. Afterwards the whole season arrives by itself.
        def look():
            db = sqlite3.connect(data / "request.db", timeout=20)
            db.execute("UPDATE finales SET next_at=0")
            db.commit()
            db.close()
            time.sleep(8)
        api("shows/finale", dict(tmdb=77, season=0), 400)
        api("shows/finale", dict(tmdb=77, season=4))
        waits = [w for w in api("watching") if w["kind"] == "finale"]
        assert [(w["title"], w["season"], w["state"]) for w in waits] == [("Our Show", 4, "airing")]
        count = len(submits)
        look()
        assert len(submits) == count and [w["state"] for w in api("watching") if w["kind"] == "finale"] == ["airing"]
        assert [w["last"] for w in api("watching") if w["kind"] == "finale"] == ["2999-01-01"]
        over.append(1)
        look()
        now = api("watching")
        assert submits[-1] == h("fourth") and not [w for w in now if w["kind"] == "finale"], now
        assert [w["state"] for w in now if w["season"] == 4] == ["available"], now
        api("shows/finale", dict(tmdb=77, season=4))
        w = next(w for w in api("watching") if w["kind"] == "finale")
        assert "won't wait" in api("watching/finale/%d/done" % w["id"], post=True)["message"]

        # Once everyone who started a season has finished it, Request offers to clear it out.
        def offered():
            return [w["season"] for w in api("watching") if w.get("watched")]
        def until(want):
            for _ in range(60):
                if offered() == want:
                    return
                time.sleep(.5)
            raise AssertionError((offered(), want))
        item = h("Season 04")[:32]
        assert offered() == []
        views["u1", item] = dict(Played=True, PlaybackPositionTicks=0)
        views["u2", item] = dict(Played=False, PlayedPercentage=33.3)
        time.sleep(9)
        assert offered() == []
        views["u2", item] = dict(Played=False)
        until([4])
        views["u1", item] = dict(Played=False)       # Set back to unwatched: the offer goes away.
        until([])
        views["u1", item] = dict(Played=True)
        until([4])
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"))
        page = browser.new_page(viewport=dict(width=390, height=844))
        page.goto(base + "/?open=finished", wait_until="domcontentloaded")
        page.get_by_role("heading", name="Finished with this?").wait_for()
        page.screenshot(path=os.getenv("SHOT") or str(data / "finished.png"))
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.get_by_role("button", name="Keep Our Show").click()
        page.get_by_role("heading", name="Finished with this?").wait_for(state="hidden")
        time.sleep(7)
        assert offered() == []
        # Kept once, it stays kept. A fresh start of the season asks again.
        views["u1", item] = dict(Played=False)
        time.sleep(7)
        views["u1", item] = dict(Played=True)
        until([4])
        assert not (h("fourth") in deleted)
        page.reload(wait_until="domcontentloaded")
        page.get_by_role("button", name="Clear out Our Show").click()
        page.get_by_text("Removed from Jellyfin and TorBox.", exact=False).wait_for()
        assert h("fourth") in deleted and not [w for w in api("watching") if w["season"] == 4 and w["kind"] == "season"]
        browser.close()

        # A title Jellyfin or TorBox had trouble with once recovers without anyone asking again.
        season(1)
        for _ in range(20):
            if season(1, poll=True)["state"] == "available":
                break
            time.sleep(.5)
        def state():
            return next(w["state"] for w in api("watching") if w["season"] == 1)
        db = sqlite3.connect(data / "request.db", timeout=20)
        db.execute("UPDATE stream_seasons SET state='repairing',jellyfin_item_id=NULL,updated_at=1 WHERE season=1 AND state='available'")
        db.commit()
        db.close()
        assert state() == "repairing"
        for _ in range(40):
            if state() == "available":
                break
            time.sleep(.5)
        assert state() == "available"

        # Two shows can share a name. The second one gets its own search, never the first one's files.
        got = api("shows/request", dict(tmdb=78, season=1))
        assert got["choice"]["name"] == "Our.Show.2008.S01.1080p.WEB" and submits[-1] == h("older"), got

        # A subscription starts during season 4 and keeps up with season 5 after a restart.
        over.clear()
        weekly["enabled"] = True
        for n, ep in ((4, 2), (4, 3), (5, 1)):
            code = "S%02dE%02d" % (n, ep)
            RELEASES["Our.Show." + code + ".1080p.WEB"] = (code, GB, 50)
            CACHE[h(code)] = pack(SHOW, n, [ep])
        RELEASES["Our.Show.S04E02.1080p.Bad"] = ("mismatch", GB, 9999)
        CACHE[h("mismatch")] = pack(SHOW, 4, [3])
        initial = len(submits)
        start = len(searches)
        api("shows/subscribe", dict(tmdb=0), 400)
        api("shows/subscribe", dict(tmdb=77, quality="bad"), 400)
        browser = pw.chromium.launch()
        page = browser.new_page(service_workers="block", viewport=dict(width=360, height=800))
        page.set_default_timeout(10000)
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route("https://**", lambda r: r.abort())
        page.route("**/api/v1/cinema/discover/**", lambda r: r.fulfill(json=[]))
        page.goto(base + "/tv/77/our-show?season=4", wait_until="domcontentloaded")
        ui = page.locator(".fn:not(.desktop, dialog .fn)")
        views["u1","2"*32] = dict(Played=True)
        views["u2","2"*32] = dict(Played=False, PlaybackPositionTicks=250)
        page.reload(wait_until="domcontentloaded")
        guide_link = ui.get_by_role("link",name="Resume · 25%")
        guide_link.wait_for()
        ui.locator(".ticket").get_by_text("In ",exact=False).first.wait_for()
        assert ui.get_by_role("region", name="Episodes").get_by_role("progressbar").first.get_attribute("value")=="0.25"
        hero = ui.get_by_role("link", name="Resume Episode 1")
        assert hero.get_attribute("href") == guide_link.get_attribute("href")
        assert hero.get_attribute("href").endswith("2"*32)
        ui.get_by_role("button",name="Get all seasons").wait_for()
        older = ui.get_by_role("checkbox",name="Include earlier seasons")
        assert older.is_checked()
        older.uncheck()
        ui.get_by_role("button", name="Subscribe", exact=True).click()
        manage = ui.get_by_text("Manage subscription", exact=True)
        manage.wait_for()
        stop = ui.get_by_role("button", name="Unsubscribe", exact=True)
        assert not stop.is_visible()
        manage.focus()
        page.keyboard.press("Enter")
        stop.wait_for()
        ui.get_by_role("button",name="Get all seasons").wait_for()
        page.keyboard.press("Enter")
        stop.wait_for(state="hidden")
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.set_viewport_size(dict(width=1440, height=900))
        views["u1","2"*32] = views["u2","2"*32] = dict(Played=False)
        page.reload(wait_until="domcontentloaded")
        watch = ui.get_by_role("link", name="Watch Episode 1")
        watch.wait_for()
        assert watch.get_attribute("href").endswith("2"*32)
        views["u1","2"*32] = dict(Played=True)
        views["u2","2"*32] = dict(Played=False, PlaybackPositionTicks=250)
        page.set_viewport_size(dict(width=360, height=800))
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        sid = api("shows/subscribe", dict(tmdb=77, quality="1080p"))["id"]
        sub, = [w for w in api("watching") if w["kind"] == "subscription"]
        assert sub["id"] == sid and sub["season"] == sub["first_season"] == 4
        api("shows/finale", dict(tmdb=77, season=4), 409)
        assert not any(w.get("batch") for w in api("watching"))
        page.goto(base, wait_until="domcontentloaded")
        resume=ui.get_by_role("region",name="Up next").get_by_role("link",name="Resume")
        resume.wait_for()
        assert resume.get_attribute("href").endswith("2"*32)
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        browser.close()

        def arrived(n, episode):
            for _ in range(120):
                rows = [w for w in api("watching") if w.get("episode") == episode and w["season"] == n]
                if rows and rows[0]["state"] == "available":
                    assert len(rows) == 1 and rows[0]["subject"] == f"tv:77:{n}:{episode}"
                    assert rows[0]["link"].endswith(h(f"Our Show S{n:02}E{episode:02}.strm")[:32])
                    return rows[0]
                time.sleep(.25)
            raise AssertionError((n, episode, searches[start:], submits[initial:], api("watching"), api("asks")))

        def restart_for_schedule():
            global app
            app.terminate()
            app.wait(timeout=12)
            with sqlite3.connect(data / "request.db") as db:
                db.execute("UPDATE show_subscriptions SET next_at=0")
            app = subprocess.Popen(["target/debug/request"], env=env, stdout=log, stderr=log)
            wait_until_ready(address)

        second = arrived(4, 2)
        assert searches[start:] == ["our show S04E02"], searches[start:]
        assert submits[initial:] == [h("S04E02")]
        assert [w["last"] for w in api("watching") if w["kind"] == "subscription"] == ["2999-01-01"]
        second_file, = shows.rglob("*S04E02.strm")
        second_url = second_file.read_text().strip()
        # If no release turns up yet, the episode stays due. It doesn't become a failed download.
        over.append(1)
        late = RELEASES.pop("Our.Show.S04E03.1080p.WEB")
        restart_for_schedule()
        for _ in range(80):
            with sqlite3.connect(data / "request.db") as db:
                if db.execute("SELECT 1 FROM subscription_episodes WHERE season=4 AND episode=3 AND attempts=1 AND next_at>unixepoch()").fetchone():
                    break
            time.sleep(.25)
        else:
            raise AssertionError((searches[start:], api("asks")))
        assert not [a for a in api("asks") if a.get("episode") == 3]
        check=api("shows/guide/77/4")["episodes"]
        assert check["3"]["state"]=="searching" and check["3"]["retry"]>0
        assert check["1"]["progress"]==.25
        views["u2","2"*32]=dict(Played=False)
        assert api("shows/guide/77/4")["episodes"]["1"]["state"]=="watched"
        RELEASES["Our.Show.S04E03.1080p.WEB"] = late
        with sqlite3.connect(data / "request.db") as db:
            db.execute("UPDATE subscription_episodes SET next_at=0 WHERE episode=3")
        restart_for_schedule()
        third = arrived(4, 3)
        assert second_file.read_text().strip() == second_url
        with urlopen(Request(second_url, headers={"Range": "bytes=100-199"})) as res:
            assert res.read() == fake_cdn.DATA[100:200]
        api("watching/season/%d/done" % second["id"], post=True)
        assert not second_file.exists() and list(shows.rglob("*S04E03.strm"))
        weekly["next_season"] = True
        restart_for_schedule()
        arrived(5, 1)
        assert submits[initial:] == [h("S04E02"), h("S04E03"), h("S05E01")], submits[initial:]
        assert not second_file.exists()
        assert [w["season"] for w in api("watching") if w["kind"] == "subscription"] == [5]
        browser = pw.chromium.launch()
        page = browser.new_page(service_workers="block", viewport=dict(width=390, height=844))
        page.set_default_timeout(10000)
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route("https://**", lambda r: r.abort())
        page.route("**/api/v1/cinema/discover/**", lambda r: r.fulfill(json=[]))
        page.goto(base + "/tv-shows", wait_until="domcontentloaded")
        page.get_by_role("region",name="Release calendar").get_by_text("S5 · E2").first.wait_for()
        page.goto(base + "/?view=downloads", wait_until="domcontentloaded")
        page.get_by_role("button", name="Unsubscribe from Our Show").click()
        page.get_by_text("Unsubscribed.", exact=False).wait_for()
        assert not [w for w in api("watching") if w["kind"] == "subscription"]
        assert any(w["id"] == third["id"] and w.get("episode") == 3 for w in api("watching"))
        with sqlite3.connect(data / "request.db") as db:
            assert not db.execute("SELECT * FROM subscription_episodes").fetchall()
        browser.close()
        assert not errors, errors

        # An explicit subscription covers all earlier seasons once. An all-seasons order
        # also works without leaving a subscription behind.
        # Earlier tests left whole seasons 1 and 2 in the library. Season 3 has
        # a double episode in Jellyfin, so only the third one should be acquired.
        weekly["partial"] = True
        RELEASES["Our.Show.S03E03.1080p.WEB"] = ("S03E03", GB, 50)
        CACHE[h("S03E03")] = pack(SHOW, 3, [3])
        owned = {w["season"] for w in api("watching") if w.get("tmdb") == "77"
                 and w["kind"] == "season" and not w.get("episode")}
        order = api("shows/subscribe", dict(tmdb=77))
        active = api("watching")
        start_at = next(w["first_season"] for w in active if w["kind"] == "subscription")
        assert start_at == 5, active
        expected = set(range(1, start_at)) - owned
        assert 3 in expected and order["queued"] == len(expected), (active, owned)
        assert {w["season"] for w in active if w.get("batch")} == expected, active
        assert api("shows/subscribe", dict(tmdb=77))["queued"] == 0
        assert api("shows/all", dict(tmdb=77))["queued"] == 0
        api("watching/subscription/%d/done" % order["id"], post=True)
        for w in api("watching"):
            if w.get("batch"):
                api("watching/finale/%d/done" % w["id"], post=True)
        all_seasons = api("shows/all", dict(tmdb=77))
        queued = api("watching")
        assert not any(w["kind"] == "subscription" for w in queued)
        assert {w["season"] for w in queued if w["kind"] == "finale"} == set(range(1, 6)) - owned, queued
        assert all_seasons["queued"] == 5 - len(owned)
        with sqlite3.connect(data / "request.db") as db:
            db.execute("UPDATE finales SET next_at=CASE WHEN season=3 THEN 0 ELSE unixepoch()+3600 END")
        mark=len(searches)
        restart_for_schedule()
        arrived(3,3)
        assert searches[mark:]==["our show S03E03"],searches[mark:]
        log.flush()
        everything = "\n".join(answers) + (data / "log").read_text()
        for secret in ("torbox-key", "tmdb-token", "prowl\""):
            assert secret not in everything, secret
        print("Shows smoke passed: season packs, subscriptions, seeking, done watching, page and restart")
    finally:
        app.terminate()
        app.wait(timeout=12)
        fake.shutdown()
