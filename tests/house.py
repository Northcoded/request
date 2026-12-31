"""A whole household on loopback: TMDB, Prowlarr, TorBox, Jellyfin and a push service, with Request in the middle.
Tests fill it with titles and then change things behind Request's back. One household per test process."""
import contextlib
import hashlib
import json
import os
import re
import socket
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import parse_qs, unquote_plus, urlsplit
from urllib.request import Request, urlopen

import fake_cdn
from phone import Phone, signed

GB = 10**9
lock = threading.Lock()
# What TorBox was asked: magnets added, removed, edited, files opened. What the indexers were asked.
submits, deleted, edits, opened, searches, magnets = [], [], [], [], [], []
account, cache, swarms, releases = {}, {}, {}, []
views, names, sessions = {}, {}, []
airlock, room = {"answer": None}, {"full": False}
MOVIES, SHOWS = {}, {}
# What TMDB's lists hold, by a piece of the question.
LISTS = {}
# What MDBList knows about days at home, by IMDb number.
RELEASES = {}
# "torbox" or "jellyfin": the service answers nothing useful until it is taken out again.
down = set()
# One phone asks for everything here. The other belongs to someone else in the house.
mine, other = Phone("mine"), Phone("other")
place = {}


def h(name):
    return hashlib.sha1(name.encode()).hexdigest()


def release(title, tag, size, seeders, names=None, cached=True, inside=None, seeds=None):
    """One release on the indexer. TorBox has it, or else only the people who share it do."""
    name = title.replace(" ", ".") + "." + tag
    releases.append((name, h(name), int(size * GB), seeders))
    files = inside or [dict(name="x/" + n, size=int(size * GB) // len(names or [1])) for n in names or [name + ".mkv"]]
    if cached:
        cache[h(name)] = files
    else:
        swarms[h(name)] = dict(files=files, seeds=seeders if seeds is None else seeds)
    return h(name)


def movie(number, title, *tags, **facts):
    MOVIES[number] = dict(id=number, title=title, release_date="2024-02-01", runtime=100, overview="A film.", vote_count=90, vote_average=7.1, **facts)
    return [release(title + " 2024", *t) if isinstance(t, tuple) else release(title + " 2024", **t) for t in tags]


def show(number, title, seasons, airing=None, episodes=4):
    """A series with whole seasons, one of which may still be on the air."""
    SHOWS[number] = dict(id=number, name=title, original_name=title, first_air_date="2019-03-01", origin_country=["US"], external_ids={},
                         next_episode_to_air=dict(season_number=airing) if airing else None, number_of_seasons=seasons,
                         seasons=[dict(season_number=n, episode_count=episodes, air_date="20%d-03-01" % (18 + n)) for n in range(1, seasons + 1)])
    for n in range(1, seasons + 1):
        last = day(20) if n == airing else "2020-01-01"
        SHOWS[number]["season/%d" % n] = dict(air_date="20%d-03-01" % (18 + n), episodes=[
            dict(episode_number=e, runtime=45, air_date=last if e == episodes else "2020-01-01") for e in range(1, episodes + 1)])
    return [release(title, "S%02d.1080p.WEB" % n, 4, 50, ["%s.S%02dE%02d.1080p.mkv" % (title.replace(" ", "."), n, e) for e in range(1, episodes + 1)])
            for n in range(1, seasons + 1)]


def dated(*days):
    """Release dates the way TMDB lists them: 3 is the cinema, 4 is digital, 5 is a disc."""
    return dict(results=[dict(iso_3166_1="CA", release_dates=[dict(type=t, release_date=d + "T00:00:00.000Z", certification="") for t, d in days])])


def day(offset):
    return time.strftime("%Y-%m-%d", time.gmtime(time.time() + offset * 86400))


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

    def torbox(self, data, error=None):
        self.reply(dict(success=True, error=error, detail="", data=data))

    def refuse(self, status, code, detail="secret-detail"):
        self.reply(dict(success=False, error=code, detail=detail, data=None), status)

    def do_GET(self):
        url = urlsplit(self.path)
        q = {k: v[0] for k, v in parse_qs(url.query).items()}
        path = url.path
        if "torbox" in down and path.startswith("/v1/api/"):
            return self.reply({}, 503)
        if "jellyfin" in down and re.match(r"/(Library|Items|Users|Sessions|Videos)\b", path):
            return self.reply({}, 503)
        # A download link works only while TorBox has the file.
        if path.startswith("/dld/") and not account.get(int(path.split("/")[2]), {}).get("download_present"):
            return self.reply({}, 404)
        if fake_cdn.serve(self):
            return
        # TMDB
        if found := re.fullmatch(r"/3/movie/(\d+)", path):
            film = MOVIES.get(int(found[1]))
            return self.reply(film) if film else self.reply({}, 404)
        if found := re.fullmatch(r"/3/tv/(\d+)", path):
            show = SHOWS.get(int(found[1]))
            return self.reply(show) if show else self.reply({}, 404)
        if path.startswith("/3/"):
            return self.reply(dict(results=next((v for k, v in LISTS.items() if k in unquote_plus(self.path)), []) if q.get("page", "1") == "1" else []))
        if found := re.fullmatch(r"/imdb/any/(tt\d+)/", path):
            assert q["apikey"] == "mdblist-key"
            return self.reply(dict(title="x", ratings=[], releases=RELEASES[found[1]])) if found[1] in RELEASES else self.reply({}, 404)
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
            return self.reply([dict(indexerId=1, protocol="torrent", title=t, infoHash=x, size=s, seeders=p,
                                    magnetUrl="magnet:?xt=urn:btih:%s&tr=udp%%3A%%2F%%2Ftracker.example%%3A1337%%2Fannounce&tr=https%%3A%%2F%%2Ft.example%%2Fa%%3Fpasskey%%3Dsecret-passkey" % x)
                               for t, x, s, p in releases if re.split(r"\W+", t.lower())[:len(words)] == words])
        # Jellyfin
        if path == "/Library/VirtualFolders":
            return self.reply([dict(Name=k, CollectionType=k, Locations=[str(place[v])]) for k, v in (("movies", "movies"), ("tvshows", "shows"))])
        if path == "/Users":
            return self.reply([dict(Id="u1", Name="One")])
        if path == "/Sessions":
            return self.reply(sessions)
        if path == "/Items" and "ids" in q:
            return self.reply(dict(Items=[dict(dict(Type="Movie"), **names.get(i, {}), Id=i, UserData=views.get(i, dict(Played=False))) for i in q["ids"].split(",")]))
        if path == "/Items" and "SearchTerm" in q or q.get("IncludeItemTypes") == "Movie,Series":
            return self.reply(dict(Items=[], TotalRecordCount=0))
        if path == "/Items":
            root = place["movies"] if q["IncludeItemTypes"] == "Movie" else place["shows"]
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
        if path.endswith("/torrentinfo"):
            swarm = swarms.get(q["hash"])
            if not swarm or swarm["files"] is None:
                return self.torbox(dict(name=None, hash=q["hash"], size=None, files=None, seeds=(swarm or {}).get("seeds", 0), peers=0),
                                   "DOWNLOAD_METADATA_ERROR")
            return self.torbox(dict(name="x", hash=q["hash"], size=sum(f["size"] for f in swarm["files"]), trackers=[], peers=3, **swarm))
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
            signed(self.headers["Authorization"], place["host"])
            next(p for p in (mine, other) if self.path == "/push/" + p.name).receive(raw)
            return self.reply(b"", 201)
        if self.path.endswith("/controltorrent"):
            body = json.loads(raw)
            assert body["operation"] == "delete"
            gone = account.pop(body["torrent_id"], None)
            if gone is None:
                return self.refuse(404, "ITEM_NOT_FOUND")
            deleted.append(gone["hash"])
            return self.torbox(None)
        assert self.path == "/v1/api/torrents/createtorrent", self.path
        fields = dict(re.findall(rb'name="(\w+)"\r\n\r\n(.*?)\r\n--', raw, re.S))
        magnet = fields[b"magnet"].decode()
        wanted, cached_only = re.search(r"btih:(\w{40})", magnet)[1], fields[b"add_only_if_cached"] == b"true"
        with lock:
            if any(i["hash"] == wanted for i in account.values()):
                return self.refuse(409, "DUPLICATE_ITEM")
            if wanted in refused or wanted not in cache and cached_only:
                return self.refuse(404, "DOWNLOAD_NOT_CACHED")
            if wanted not in cache and room["full"]:
                return self.refuse(429, "ACTIVE_LIMIT", "You have reached your active download limit of 3.")
            submits.append(wanted)
            magnets.append(unquote_plus(magnet))
            n = len(submits)
            account[n] = dict(id=n, hash=wanted, name="x", download_present=False, download_state="metaDL", progress=0, size=0, files=None,
                              eta=0, download_speed=0, seeds=0, airlocked=False, tags=["family"], alternative_hashes=[])
            if wanted in cache:
                arrive(wanted)
                account[n]["download_state"] = "cached"
        self.torbox(dict(torrent_id=n))

    def do_PUT(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert self.path == "/v1/api/torrents/edittorrent", self.path
        edits.append(body)
        if airlock["answer"]:
            return self.refuse(*airlock["answer"])
        account[body["torrent_id"]]["airlocked"] = body["airlocked"]
        self.torbox(None)


# TorBox turns these down even though its cache lists them.
refused = set()


def item_of(which):
    return next(n for n, i in account.items() if i["hash"] == which)


def grow(which, progress, state="downloading", eta=700, speed=8_000_000):
    """A download gets somewhere, or stands still."""
    size = sum(f["size"] for f in (cache.get(which) or swarms[which]["files"]))
    account[item_of(which)].update(progress=progress, download_state=state, eta=eta, download_speed=speed, size=size)


def arrive(which):
    """TorBox has all of it. The same files get new numbers every time."""
    n = item_of(which)
    inside = cache.get(which) or swarms[which]["files"]
    files = [dict(f, id=i + 10 * n) for i, f in enumerate([dict(name="x/readme.nfo", size=9)] * (n % 3) + inside)]
    account[n].update(download_present=True, download_state="completed", progress=1, files=files, size=sum(f["size"] for f in inside))


def expire(which, uncache=False):
    """What TorBox does after 30 days without a play. The entry stays, without its files."""
    n = item_of(which)
    account[n].update(download_present=False, download_state="expired", files=None)
    if uncache:
        cache.pop(which, None)
    return n


def file_of_season(number, season):
    return [f for f in place["shows"].rglob("*.strm") if f.stem.startswith(SHOWS[number]["name"]) and "S%02dE" % season in f.stem]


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


class Home:
    """Request itself, and what a test asks it."""
    def __init__(self, base, data, app, log):
        self.base, self.data, self.app, self.log = base, data, app, log
        self.answers, self.device = [], {}

    def api(self, path, body=None, code=200, post=False, method=None):
        payload = json.dumps(body).encode() if body is not None else b"" if post else None
        req = Request(self.base + "/api/v1/" + path, data=payload,
                      headers={"Content-Type": "application/json", "Origin": self.base, **self.device}, method=method)
        try:
            with urlopen(req, timeout=60) as res:
                status, raw = res.status, res.read().decode()
        except HTTPError as e:
            status, raw = e.code, e.read().decode()
        self.answers.append(raw)
        assert code in (None, status), (path, body, status, raw)
        return json.loads(raw) if raw else None

    def ask(self, number, code=200, **more):
        return self.api("movies/request", dict(title=MOVIES[number]["title"], year=2024, tmdb=number, **more), code)

    def shelf(self, number, kind="movie"):
        return next((w for w in self.api("watching") if w["kind"] == kind and w["tmdb"] == str(number)), None)

    def item(self, number, kind="movie"):
        """Its number in Jellyfin."""
        return re.search(r"id=(\w+)", self.shelf(number, kind)["link"])[1]

    def file_of(self, number):
        word = MOVIES[number]["title"].split(":")[0]
        return [f for f in place["movies"].rglob("*.strm") if f.stem.startswith(word)]

    def until(self, check, seconds=25):
        end = time.time() + seconds
        while time.time() < end:
            if value := check():
                return value
            time.sleep(.3)
        raise AssertionError(("Never happened", self.api("watching"), self.api("asks"), self.log_text()[-1500:]))

    def log_text(self):
        self.log.flush()
        return (self.data / "log").read_text()

    def keeps_secrets(self):
        everything = "\n".join(self.answers) + self.log_text()
        for secret in ("torbox-key", "tmdb-token", "mdblist-key", "prowl\"", "secret-detail", "secret-passkey"):
            assert secret not in everything, secret


@contextlib.contextmanager
def household(**settings):
    with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1", 0), Fake) as fake:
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
        place.update(movies=movies, shows=shows, host=host, base=base)
        env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
        env.update(REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=str(data), REQUEST_PUSH_FIXTURE="true",
                   REQUEST_TMDB_API_URL=host + "/", REQUEST_TMDB_TOKEN="tmdb-token",
                   REQUEST_TORBOX_API_URL=host + "/", REQUEST_TORBOX_API_KEY="torbox-key",
                   REQUEST_STREAM_MOVIES_DIR=str(movies), REQUEST_JELLYFIN_MOVIES_PATH=str(movies),
                   REQUEST_STREAM_SHOWS_DIR=str(shows), REQUEST_JELLYFIN_SHOWS_PATH=str(shows),
                   REQUEST_STREAM_BASE_URL=base, REQUEST_JELLYFIN_URL=host, REQUEST_JELLYFIN_API_KEY="jelly",
                   REQUEST_MDBLIST_API_URL=host + "/", REQUEST_MOVIE_INDEXERS="1", REQUEST_PROWLARR_URL=host, REQUEST_PROWLARR_API_KEY="prowl")
        for name in ("CINEMA", "MOVIE_REQUESTS", "TORBOX", "STREAM_POC"):
            env["REQUEST_ENABLE_" + name] = "true"
        env["REQUEST_ENABLE_ARCHIVE"] = "false"
        env.update({k: host + "/" if v == "PLACE" else str(v) for k, v in settings.items()})
        log = open(data / "log", "w+")
        app = subprocess.Popen(["target/debug/request"], env=env, stdout=log, stderr=log)
        home = Home(base, data, app, log)
        try:
            for _ in range(100):
                try:
                    urlopen(base + "/readyz", timeout=2)
                    break
                except OSError:
                    time.sleep(.1)
            home.api("push", other.subscription(host))
            home.device["X-Request-Device"] = home.api("push", mine.subscription(host))["device"]
            yield home
        finally:
            app.terminate()
            app.wait(timeout=12)
            fake.shutdown()
            log.close()
