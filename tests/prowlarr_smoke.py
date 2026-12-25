"""Prowlarr search end to end: slow, failing, limited and lying indexers. Loopback fixtures only."""
import hashlib
import fake_cdn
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

KEY = "prowlarr-secret-key"
GB = 10**9
lock = threading.Lock()
searches, downloads, submits, outside, cached_calls = [], [], [], [], []
account, gone = {}, set()


def h(name):
    return hashlib.sha1(name.encode()).hexdigest()


def ben(v):
    if isinstance(v, int):
        return b"i%de" % v
    if isinstance(v, str):
        v = v.encode()
    if isinstance(v, bytes):
        return b"%d:%s" % (len(v), v)
    if isinstance(v, list):
        return b"l" + b"".join(map(ben, v)) + b"e"
    return b"d" + b"".join(ben(k) + ben(v[k]) for k in sorted(v)) + b"e"


def torrent(name, files):
    info = {"name": name, "piece length": 1 << 22, "pieces": b"\0" * 20,
            "files": [{"path": [n], "length": s} for n, s in files]}
    return ben({"announce": "http://tracker.example.test/x", "info": info}), hashlib.sha1(ben(info)).hexdigest()


def video(title, quality="1080p", size=5 * GB):
    return [dict(id=0, name="x/%s.2024.%s.mkv" % (title, quality), size=size)]


raw_good, hash_good = torrent("Hidden.Film.2024.1080p", [("Hidden.Film.2024.1080p.mkv", 5 * GB)])
raw_fake, hash_fake = torrent("Hidden.Film.2024.1080p.x", [("Hidden.Film.2024.1080p.mkv", 5 * GB), ("play.exe", 9)])
BLOBS = dict(good=raw_good, fake=raw_fake, html=b"<html>Log in</html>")
# What TorBox has cached, and what is really inside.
CACHE = {
    h("garden best"): video("Garden.Film"),
    h("garden second"): video("Garden.Film", "720p", 3 * GB),
    h("garden trap"): video("Garden.Film") + [dict(id=1, name="x/codec.exe", size=100)],
    h("garden locked"): [dict(id=0, name="x/Garden.Film.2024.1080p.rar", size=5 * GB)],
    hash_good: video("Hidden.Film"),
    hash_fake: video("Hidden.Film") + [dict(id=1, name="play.exe", size=9)],
    h("magnet"): video("Magnet.Film"),
    h("refused"): video("Refused.Film"),
    h("refused second"): video("Refused.Film", "720p", 3 * GB),
    h("again"): video("Again.Film"),
}


jelly_down = []


class Quiet(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, value, code=200, **headers):
        body = value if isinstance(value, bytes) else json.dumps(value).encode()
        self.send_response(code)
        for k, v in headers.items():
            self.send_header(k.replace("_", "-"), v)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        try:
            self.wfile.write(body)
        except OSError:
            pass


class Outside(Quiet):
    def do_GET(self):
        outside.append(self.path)
        self.reply(raw_good)


def link(n, name, host=None, port=None):
    return "http://%s:%d/%d/download?apikey=%s&link=%s&file=F" % (
        host or "127.0.0.1", port or prowlarr.server_port, n, KEY, name)


def row(n, title, name=None, size=5 * GB, seeders=5, **more):
    return dict(indexerId=n, indexer="x", protocol="torrent", title=title, size=size, seeders=seeders,
                **(dict(infoHash=h(name)) if name else {}), **more)


def results(n, q):
    if n == 1 and q == "{TmdbId:7}":
        return [
            row(1, "Garden.Film.2024.1080p.WEB", "garden best", seeders=50),
            row(1, "Garden.Film.2024.720p.WEB", "garden second", 3 * GB),
            row(1, "Garden.Film.2024.1080p.TRAP", "garden trap", seeders=9000),
            row(1, "Garden.Film.2024.1080p.LOCKED", "garden locked", seeders=8000),
            row(1, "Garden.Film.2024.1080p.mkv.exe", "exe", seeders=9999),
            row(1, "Garden.Film.2024.1080p.lnk", "lnk", seeders=9999),
            row(1, "Garden.Film.2024.1080p.TINY", "tiny", 30 * 10**6, 9999),
            row(1, "Garden.Film.2024.HDCAM.1080p", "cam", seeders=9999),
            row(1, "Garden.Film.2024.1080p.OTHER", "other", seeders=9999, tmdbId=8),
            row(1, "Another.Garden.Film.2024.1080p", "wrong", seeders=9999),
            row(1, "Garden.Film.2024.1080p.UNCACHED", "uncached", seeders=9999)]
    if n == 4 and q == "garden film 2024":
        return [dict(row(4, "Garden Film 2024 1080p", seeders=2), infoHash=h("garden best").upper())]
    if n == 4 and q == "hidden film 2024":
        return [row(4, "Hidden.Film.2024.1080p.A", seeders=5000, downloadUrl=link(4, "fake")),
                row(4, "Hidden.Film.2024.1080p.B", seeders=900, downloadUrl=link(4, "good", "evil.example.test")),
                row(4, "Hidden.Film.2024.1080p.C", seeders=300, downloadUrl=link(4, "good")),
                row(4, "Hidden.Film.2024.1080p.D", seeders=100, downloadUrl=link(4, "html"))]
    if n == 4 and q == "magnet film 2024":
        return [row(4, "Magnet.Film.2024.1080p", seeders=900, downloadUrl=link(4, "away")),
                row(4, "Magnet.Film.2024.1080p.B", magnetUrl=link(4, "magnet"))]
    if n == 4 and q == "refused film 2024":
        return [row(4, "Refused.Film.2024.1080p", "refused"),
                row(4, "Refused.Film.2024.720p", "refused second", 3 * GB)]
    if n == 4 and q == "again film 2024":
        return [row(4, "Again.Film.2024.1080p", "again")]
    if n == 9 and q == "guarded film 2024":
        return [row(9, "Guarded.Film.2024.1080p", downloadUrl=link(9, "good")), row(9, "Guarded.Film.2024.720p", downloadUrl=link(9, "fake"))]
    if n == 4 and q == "many":
        return [dict(row(4, "Many M4B", "book", 5 * 10**8)), dict(row(4, "Many.exe", "bookfake", 5 * 10**8))]
    return []


class Prowlarr(Quiet):
    def do_GET(self):
        url, q = urlsplit(self.path), {k: v[0] for k, v in parse_qs(urlsplit(self.path).query).items()}
        assert self.headers["X-Api-Key"] == KEY and "apikey" not in q, self.path
        if url.path == "/api/v1/system/status":
            return self.reply(dict(version="2.9.9"))
        if url.path == "/api/v1/health":
            return self.reply([dict(source="IndexerStatusCheck", type="warning", message="Bad http://x/?apikey=" + KEY)])
        if url.path == "/api/v1/indexerstatus":
            blocked = [6] + ([3] if any(s[0] == 3 for s in searches) else [])
            return self.reply([dict(indexerId=n, disabledTill="2030-01-01T00:00:00Z") for n in blocked])
        if url.path == "/api/v1/indexer":
            def one(n, name, params=("q",), **more):
                return dict(dict(id=n, name=name, enable=True, protocol="torrent", supportsSearch=True, redirect=False,
                    fields=[dict(name="password", value="indexer-password")], capabilities=dict(
                        movieSearchParams=params, categories=[dict(id=2000), dict(id=3000, subCategories=[dict(id=3030)])])), **more)
            return self.reply([one(1, "Good", ("q", "tmdbId", "imdbId")), one(2, "Slow"), one(3, "Failing"),
                               one(4, "Plain"), one(5, "Limited"), one(6, "Paused"), one(7, "Unapproved"),
                               one(8, "Disabled", enable=False), one(9, "Private", privacy="private")])
        if url.path == "/api/v1/search":
            n = int(q["indexerIds"])
            with lock:
                searches.append((n, q["type"], q["query"], q["categories"]))
            assert "{" not in q["query"] or q["type"] == "movie"
            if n == 2 and slow.is_set():
                time.sleep(23)
            if n == 5:
                return self.reply(b"", 429, Retry_After="600")
            return self.reply(results(n, q["query"]))
        assert url.path == "/4/download", url.path
        downloads.append(q["link"])
        if q["link"] == "magnet":
            return self.reply(b"", 301, Location="magnet:?xt=urn:btih:" + h("magnet"))
        if q["link"] == "away":
            return self.reply(b"", 301, Location="http://127.0.0.1:%d/away" % away.server_port)
        self.reply(BLOBS[q["link"]])


class Services(Quiet):
    """TorBox, Jellyfin and one extra audiobook source."""
    def do_GET(self):
        url, q = urlsplit(self.path), {k: v[0] for k, v in parse_qs(urlsplit(self.path).query).items()}
        if fake_cdn.serve(self):
            return
        if url.path == "/Items":
            if jelly_down:
                return self.reply({}, 503)
            rows = [dict(Name=f.stem, Id="%032x" % (i + 1), Type="Movie", Path=str(f)) for i, f in enumerate(sorted(root.glob("*/*.strm")))]
            if "SearchTerm" in q or "searchTerm" in q:
                rows = []
            return self.reply(dict(Items=rows, TotalRecordCount=len(rows)))
        if url.path.startswith("/Videos/"):
            return self.reply(b"video", 206, Content_Type="video/mp4")
        if url.path == "/torznab":
            return self.reply(b"<rss><channel><item><title>Many MP3</title></item></channel></rss>")
        if url.path.endswith("/requestdl"):
            return self.reply(dict(success=True, data=fake_cdn.link(self.server.server_port, "torbox-key")))
        if url.path.endswith("/checkcached"):
            hashes = q["hash"].split(",")
            assert len(hashes) == len(set(hashes)) <= 100
            cached_calls.append(hashes)
            files = q["list_files"] == "true"
            return self.reply(dict(success=True, data=[dict(hash=x, **(dict(files=CACHE[x]) if files else {}))
                                                       for x in hashes if x in CACHE] or None))
        assert url.path.endswith("/mylist"), url.path
        if "id" in q:
            n = int(q["id"])
            return self.reply(dict(success=True, data=None if n in gone else account[n]))
        self.reply(dict(success=True, data=[account[90]] if q["offset"] == "0" else []))

    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if self.path == "/Library/Refresh":
            return self.reply({})
        assert self.path.endswith("/createtorrent") and b"add_only_if_cached" in raw
        found = next(x for x in CACHE if x.encode() in raw)
        submits.append(found)
        if found == h("refused"):
            return self.reply(dict(success=False, error="DOWNLOAD_NOT_CACHED"), 400)
        n = len(submits)
        account[n] = dict(id=n, hash=found, download_present=True, files=CACHE[found])
        self.reply(dict(success=True, data=dict(torrent_id=n)))


def serve(handler):
    server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


account[90] = dict(id=90, hash=h("mine"), download_present=True, files=video("Owned.Film"))
slow = threading.Event()
prowlarr, services, away = serve(Prowlarr), serve(Services), serve(Outside)
with tempfile.TemporaryDirectory() as tmp:
    data = Path(tmp).resolve()
    root = data / "movies"
    root.mkdir()
    # An installation from before this change, to prove the copy and the upgrade.
    db = sqlite3.connect(data / "request.db")
    db.execute("""CREATE TABLE _sqlx_migrations (version BIGINT PRIMARY KEY, description TEXT NOT NULL,
        installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, success BOOLEAN NOT NULL,
        checksum BLOB NOT NULL, execution_time BIGINT NOT NULL)""")
    for f in sorted(Path("migrations").glob("*.sql"))[:18]:
        db.executescript(f.read_text())
        db.execute("INSERT INTO _sqlx_migrations(version,description,success,checksum,execution_time) VALUES(?,?,1,?,0)",
                   (int(f.name[:4]), f.stem[5:].replace("_", " "), hashlib.sha384(f.read_bytes()).digest()))
    db.execute("INSERT INTO debrid_transfers(title,media_type,fingerprint,rights,state) VALUES('Kept','movie','bt:kept','x','deleted')")
    db.commit()
    db.close()

    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    base = "http://" + address
    host = "http://127.0.0.1:%d" % services.server_port
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_TORBOX_DOWNLOADS="false", REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=str(data), REQUEST_ENABLE_LAN_QUEUE="true",
               REQUEST_TORBOX_API_URL=host + "/", REQUEST_TORBOX_API_KEY="torbox-key",
               REQUEST_STREAM_MOVIES_DIR=str(root), REQUEST_JELLYFIN_MOVIES_PATH=str(root),
               REQUEST_STREAM_BASE_URL=base, REQUEST_JELLYFIN_URL=host, REQUEST_JELLYFIN_API_KEY="jelly",
               REQUEST_TORZNAB_URL=host + "/torznab", REQUEST_TORZNAB_API_KEY="t",
               REQUEST_MOVIE_INDEXERS="1,2,3,4,5,6,8,9", REQUEST_PROWLARR_API_KEY=KEY,
               REQUEST_PROWLARR_URL="http://127.0.0.1:%d" % prowlarr.server_port)
    for name in ("CINEMA", "MOVIE_REQUESTS", "TORBOX", "STREAM_POC"):
        env["REQUEST_ENABLE_" + name] = "true"
    log = open(data / "log", "w+")
    app = subprocess.Popen(["target/debug/request"], env=env, stdout=log, stderr=log)
    seen = []

    def api(path, body=None, code=200):
        req = Request(base + "/api/v1/" + path, data=None if body is None else json.dumps(body).encode(),
                      headers={"Content-Type": "application/json", "Origin": base})
        try:
            with urlopen(req, timeout=100) as res:
                status, raw = res.status, res.read().decode()
        except HTTPError as e:
            status, raw = e.code, e.read().decode()
        seen.append(raw)
        assert status == code, (path, body, status, raw)
        return json.loads(raw) if raw else None

    def movie(title, code=200, **more):
        return api("movies/request", dict(title=title, year=2024, **more), code)

    try:
        for _ in range(100):
            try:
                urlopen(base + "/readyz", timeout=2)
                break
            except OSError:
                time.sleep(.1)
        # Upgrade: a checked copy at the old version, then the new structure with old rows intact.
        copies = list((data / "backups").iterdir())
        assert len(copies) == 1 and copies[0].name.startswith("request-schema18-") and copies[0].stat().st_mode & 0o77 == 0
        old, new = sqlite3.connect(copies[0]), sqlite3.connect(data / "request.db")
        assert old.execute("SELECT value FROM app_metadata WHERE key='schema_generation'").fetchone()[0] == "18"
        assert new.execute("SELECT value FROM app_metadata WHERE key='schema_generation'").fetchone()[0] == "27"
        assert all(c.execute("SELECT count(*) FROM debrid_transfers WHERE title='Kept'").fetchone()[0] == 1 for c in (old, new))
        # A request that was under way before Downloads learned about them keeps its place.
        steps = sorted(Path("migrations").glob("*.sql"))
        trial = sqlite3.connect(":memory:")
        for step in steps[:24]:
            trial.executescript(step.read_text())
        trial.execute("INSERT INTO follows(kind,subject,body,name,page_at) VALUES('movie','movie:casino:1995','{}','Casino',0)")
        trial.execute("INSERT INTO finales(tmdb,season,name,next_at) VALUES(7,2,'Our Show',9999999999)")
        trial.executescript(steps[24].read_text())
        assert trial.execute("SELECT title,state FROM asks").fetchall() == [("Casino", "working")]
        assert trial.execute("SELECT next_at,last_on FROM finales").fetchall() == [(0, None)]
        # A movie from before names were kept is listed as people write it.
        trial.execute("INSERT INTO debrid_transfers(id,title,media_type,fingerprint,rights,state,remote_id) VALUES(5,'x','movie','bt:%s','x','ready',9)" % h("dune"))
        trial.execute("INSERT INTO stream_movies(transfer_id,file_id,title,title_key,release_year,state) VALUES(5,0,'Dune_ Part Two','duneparttwo',2024,'available')")
        trial.executescript(steps[25].read_text())
        assert trial.execute("SELECT kind,name,subject,kept,lost FROM titles").fetchall() == [("movie", "Dune: Part Two", "movie:duneparttwo:2024", 0, 0)]

        # One slow, one failing, one paused and one limited indexer do not stop the good ones.
        slow.set()
        began = time.time()
        found = movie("Garden Film", tmdb=7)
        assert 15 < time.time() - began < 45
        slow.clear()
        assert found["state"] == "available" and found["verified"], found
        assert submits == [h("garden best")], "A fake, a cam or the wrong movie was added"
        pick = found["choice"]
        assert (pick["quality"], pick["source"], pick["matched"], pick["checked"]) == ("1080p", "Good", "Movie ID, title and year", True)
        notes = " ".join(found["notes"])
        assert all(n in notes for n in ("Slow", "Failing", "Limited", "Paused")) and "Good" not in notes, notes
        assert {s[0] for s in searches} == {1, 2, 3, 4, 5, 9}
        assert [s for s in searches if s[0] == 1] == [(1, "movie", "{TmdbId:7}", "2000")]
        assert sum(s[0] == 5 for s in searches) == 1, "A rate limit must not be retried"
        assert not downloads, "No torrent files are needed when a cached hash wins"

        # Jellyfin being down is not the copy's fault, so no other copy is pushed.
        jelly_down.append(1)
        lost = movie("Garden Film", 409, tmdb=7, poll=True)
        assert "Jellyfin didn't answer" in lost["message"] and not lost.get("replaceable") and not lost.get("next"), lost
        jelly_down.clear()
        # TorBox refusing the file is, and it recovers by itself.
        fake_cdn.broken.append(1)
        lost = movie("Garden Film", 502, tmdb=7, poll=True)
        assert "TorBox isn't sending" in lost["message"] and lost["replaceable"] and lost["next"], lost
        assert "torbox-key" not in str(lost)
        fake_cdn.broken.clear()
        assert movie("Garden Film", tmdb=7, poll=True)["state"] == "available"

        # The person rejects it. The next one replaces it, without new searches or a return to the first.
        before = len(searches)
        found = movie("Garden Film", tmdb=7, next=True)
        assert submits[1:] == [h("garden second")] and found["choice"]["quality"] == "720p", found
        assert len(searches) == before and len(list(root.glob("*/*.strm"))) == 1
        # No third copy exists, so the current one stays where it is.
        found = movie("Garden Film", 404, tmdb=7, next=True)
        assert "No other suitable copy" in found["message"] and len(list(root.glob("*/*.strm"))) == 1
        assert sum(s[0] == 5 for s in searches) == 1, "A limited indexer must rest"

        # Hashes from .torrent files, only through Prowlarr, and never from an infected one.
        found = movie("Hidden Film")
        assert submits[-1] == hash_good and hash_fake not in submits, found
        assert found["choice"]["name"].endswith(".C") and "good" in downloads
        assert movie("Magnet Film")["choice"]["name"].endswith(".B") and submits[-1] == h("magnet")
        assert "away" in downloads and not outside, "A redirect was followed"

        # Private trackers are searched, but their torrent files are left alone. Asking again reuses the answer.
        count, before = len(downloads), len([s for s in searches if s[0] != 3])
        for _ in range(2):
            assert "only on private trackers" in movie("Guarded Film", 404)["message"]
            assert before + 5 >= len([s for s in searches if s[0] != 3]) > before
        assert len(downloads) == count

        # TorBox refuses one. The page can offer the next, and nothing switches by itself.
        found = movie("Refused Film", 422)
        assert "couldn't add" in found["message"] and found["next"]["quality"] == "720p", found
        assert submits[-1] == h("refused")
        assert movie("Refused Film", next=True)["choice"]["quality"] == "720p"

        # Watch, delete, request again.
        assert movie("Again Film")["state"] == "available"
        first = len(submits)
        gone.add(first)
        db = sqlite3.connect(data / "request.db")
        sid = db.execute("SELECT id FROM stream_movies WHERE title='Again Film'").fetchone()[0]
        urlopen(Request(base + "/api/v1/stream-poc/movies/%d" % sid, method="DELETE", headers={"Origin": base}), timeout=9)
        assert "no longer in TorBox" in movie("Again Film", 404)["message"]
        assert movie("Again Film")["state"] == "available"
        assert submits[-1] == h("again") and len(submits) == first + 1

        # A repeated search within ten minutes stays inside Request.
        before = len([s for s in searches if s[0] != 3])
        assert "no matching release" in movie("Nothing Film", 404)["message"]
        middle = len([s for s in searches if s[0] != 3])
        movie("Nothing Film", 404)
        assert middle > before and len([s for s in searches if s[0] != 3]) == middle

        # Settings.
        info = api("prowlarr")
        state = {i["name"]: i["state"] for i in info["indexers"]}
        assert info["connected"] and info["version"] == "2.9.9" and state["Good"] == "ready"
        assert state["Failing"] == state["Paused"] == "failing" and state["Disabled"] == "off"
        assert info["health"][0]["message"].startswith("IndexerStatusCheck")
        test = api("prowlarr/test", dict(kind="movies"))
        assert test["ok"] and any(s[2] == "{TmdbId:10331}" for s in searches), test
        api("prowlarr/test", dict(kind="movies"), 429)
        api("prowlarr/test", dict(kind="anything"), 400)

        # Audiobooks: every enabled indexer, right category, fakes dropped, other sources intact.
        found = api("explore?q=many")
        assert sorted(x["title"] for x in found["hits"]) == ["Many M4B", "Many MP3"], found
        assert any(s[0] == 7 and s[3] == "3030" for s in searches) and any("Limited" in i for i in found["issues"])

        # Prowlarr goes away.
        prowlarr.shutdown()
        prowlarr.server_close()
        assert movie("Owned Film")["choice"]["source"] == "Your TorBox library"
        time.sleep(1)
        down = movie("Later Film", 502)
        assert "Prowlarr can't be reached" in down["message"], down
        info = api("prowlarr")
        assert info["configured"] and not info["connected"] and "can't be reached" in info["message"]
        found = api("explore?q=other")
        assert [x["provider"] for x in found["hits"]] == ["Torznab"] and any("Prowlarr" in i for i in found["issues"])
        urlopen(base + "/readyz", timeout=2)

        log.flush()
        everything = "\n".join(seen) + (data / "log").read_text()
        for secret in (KEY, "torbox-key", "indexer-password", "download?"):
            assert secret not in everything, secret
        assert not outside and h("bookfake") not in submits
        print("Prowlarr smoke passed: IDs, fakes, hashes, slow, failed, limited, next best, re-request, outage, upgrade")
    finally:
        app.terminate()
        app.wait(timeout=12)
        services.shutdown()
        away.shutdown()
