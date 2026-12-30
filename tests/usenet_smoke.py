"""Movies from Usenet through TorBox: fetch, check, wait, publish, refuse. Loopback fixtures only."""
import fake_cdn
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

GB = 10**9
KEY, NEWS = "prowlarr-key", "indexer-secret"
items, posted, searched, linked, magnets = {}, [], [], [], []
plan = threading.Event()
plan.set()
CACHED = {"a" * 40: ("Equal.Film.2024.1080p.mkv", 5 * GB), "b" * 40: ("Better.Film.2024.720p.mkv", 3 * GB)}


def nzb(name, password=""):
    head = '<meta type="password">%s</meta>' % password if password else ""
    return ('<?xml version="1.0"?><!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://x/nzb.dtd"><nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">'
            '<head>%s</head><file poster="p" subject="&quot;%s&quot; yEnc"><segments><segment bytes="5000000" number="1">a@b</segment></segments></file></nzb>' % (head, name)).encode()


class Quiet(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, value, code=200, **headers):
        body = value if isinstance(value, bytes) else json.dumps(value).encode()
        self.send_response(code)
        for k, v in headers.items():
            self.send_header(k, v)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


class News(Quiet):
    """The indexer's own site, which Prowlarr redirects to."""
    def do_GET(self):
        assert "X-Api-Key" not in self.headers, "The Prowlarr key left Prowlarr"
        name = parse_qs(urlsplit(self.path).query)["id"][0]
        self.reply(dict(html=b"<html>Log in</html>", virus=nzb("setup.exe"), locked=nzb("x.rar", "sesame")).get(name, nzb("x.part01.rar")))


class Prowlarr(Quiet):
    def do_GET(self):
        url, q = urlsplit(self.path), {k: v[0] for k, v in parse_qs(urlsplit(self.path).query).items()}
        assert self.headers["X-Api-Key"] == KEY
        if url.path == "/api/v1/indexer":
            return self.reply([dict(id=n, name=name, enable=True, protocol=p, supportsSearch=True,
                                    capabilities=dict(movieSearchParams=["q"], categories=[dict(id=2000)]))
                               for n, name, p in ((1, "News", "usenet"), (2, "Shared", "torrent"))])
        if url.path == "/api/v1/indexerstatus":
            return self.reply([])
        if url.path == "/1/download":
            return self.reply(b"", 301, Location="http://127.0.0.1:%d/api?t=get&id=%s&apikey=%s" % (news.server_port, q["link"], NEWS))
        assert url.path == "/api/v1/search", url.path
        n = int(q["indexerIds"])
        searched.append((n, q["query"]))
        title = q["query"][:-5].title().replace(" ", ".")

        def post(link, tag="1080p", size=5 * GB, grabs=9):
            return dict(indexerId=1, protocol="usenet", title="%s.2024.%s.WEB" % (title, tag), size=size, grabs=grabs,
                        guid="https://news.example.test/1", downloadUrl="http://127.0.0.1:%d/1/download?apikey=%s&link=%s&file=F" % (prowlarr.server_port, KEY, link))
        if n == 2:
            found = {"Equal.Film": "a" * 40, "Better.Film": "b" * 40}.get(title)
            return self.reply([dict(indexerId=2, protocol="torrent", title=CACHED[found][0][:-4], size=CACHED[found][1], seeders=3, infoHash=found)] if found else [])
        self.reply(dict([
            ("Hidden.Film", [post("hidden")]), ("Locked.Film", [post("locked")]), ("Equal.Film", [post("equal")]), ("Better.Film", [post("better")]),
            ("Fake.Film", [post("fake", grabs=900), post("real", "720p", 3 * GB)]), ("Html.Film", [post("html")]),
            ("Virus.Film", [post("virus")]), ("Plan.Film", [post("plan"), post("plan2", "720p", 3 * GB)])]).get(title, []))


class Services(Quiet):
    def do_GET(self):
        url, q = urlsplit(self.path), {k: v[0] for k, v in parse_qs(urlsplit(self.path).query).items()}
        if fake_cdn.serve(self):
            return
        if url.path == "/Items":
            rows = [] if "SearchTerm" in q else [dict(Name=f.stem, Id="%032x" % (i + 1), Type="Movie", Path=str(f)) for i, f in enumerate(sorted(root.glob("*/*.strm")))]
            return self.reply(dict(Items=rows, TotalRecordCount=len(rows)))
        if url.path.startswith("/Videos/"):
            return self.reply(b"video", 206, **{"Content-Type": "video/mp4"})
        if url.path.endswith("/checkcached"):
            assert "/torrents/" in url.path
            return self.reply(dict(success=True, data=[dict(hash=h, files=[dict(name=CACHED[h][0], size=CACHED[h][1])]) for h in q["hash"].split(",") if h in CACHED]))
        if url.path.endswith("/requestdl"):
            linked.append((url.path.split("/")[-2], q.get("usenet_id"), q.get("torrent_id")))
            return self.reply(dict(success=True, data=fake_cdn.link(self.server.server_port, "torbox-key")))
        assert url.path.endswith("/mylist")
        if "id" not in q:
            return self.reply(dict(success=True, data=[]))
        service, item = items[int(q["id"])]
        assert "/%s/" % service in url.path
        item["polls"] += 1
        ready = item["polls"] > item["after"]
        self.reply(dict(success=True, data=dict(id=int(q["id"]), download_present=ready, progress=1 if ready else .42,
                                                download_state="completed" if ready else "downloading", files=item["files"] if ready else [])))

    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if self.path == "/Library/Refresh":
            return self.reply({})
        n = len(items) + 1
        if self.path.endswith("/createtorrent"):
            h = next(h for h in CACHED if h.encode() in raw)
            magnets.append(h)
            items[n] = ("torrents", dict(polls=0, after=0, files=[dict(id=0, name=CACHED[h][0], size=CACHED[h][1])]))
            return self.reply(dict(success=True, data=dict(torrent_id=n)))
        assert self.path.endswith("/createusenetdownload") and b"</nzb>" in raw and NEWS.encode() not in raw
        name = raw.split(b'name="name"\r\n\r\n')[1].split(b"\r\n")[0].decode()
        if not plan.is_set():
            return self.reply(dict(success=False, error="PLAN_RESTRICTED_FEATURE"), 403)
        posted.append((name, b"sesame" in raw.split(b"</nzb>")[1]))
        files = [dict(id=3, name="x/8f3kd9a.mkv", size=5 * GB), dict(id=4, name="x/info.nfo", size=9)]
        if name.startswith("Fake.Film.2024.1080p"):
            files.append(dict(id=5, name="x/codec.exe", size=9))
        items[n] = ("usenet", dict(polls=0, after=2 if name.startswith("Hidden") else 0, files=files))
        # A cached answer can carry another entry's hash. Only the ID counts.
        self.reply(dict(success=True, data=dict(usenetdownload_id=n, hash="f" * 32)))


def serve(handler):
    server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


news, prowlarr, services = serve(News), serve(Prowlarr), serve(Services)
with tempfile.TemporaryDirectory() as tmp:
    data = Path(tmp).resolve()
    root = data / "movies"
    root.mkdir()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    base, host = "http://" + address, "http://127.0.0.1:%d" % services.server_port
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=str(data), REQUEST_TORBOX_API_URL=host + "/",
               REQUEST_TORBOX_API_KEY="torbox-key", REQUEST_STREAM_MOVIES_DIR=str(root), REQUEST_JELLYFIN_MOVIES_PATH=str(root),
               REQUEST_STREAM_BASE_URL=base, REQUEST_JELLYFIN_URL=host, REQUEST_JELLYFIN_API_KEY="jelly", REQUEST_MOVIE_INDEXERS="1,2",
               REQUEST_PROWLARR_URL="http://127.0.0.1:%d" % prowlarr.server_port, REQUEST_PROWLARR_API_KEY=KEY)
    for name in ("CINEMA", "MOVIE_REQUESTS", "TORBOX", "STREAM_POC", "TORBOX_USENET"):
        env["REQUEST_ENABLE_" + name] = "true"
    log = open(data / "log", "w")
    seen = []

    def launch(**more):
        p = subprocess.Popen(["target/debug/request"], env=dict(env, **more), stdout=log, stderr=log)
        for _ in range(100):
            try:
                urlopen(base + "/readyz", timeout=2)
                return p
            except OSError:
                time.sleep(.1)
        raise RuntimeError("Request did not start")

    def movie(title, code=200, **more):
        req = Request(base + "/api/v1/movies/request", data=json.dumps(dict(title=title, year=2024, **more)).encode(),
                      headers={"Content-Type": "application/json", "Origin": base})
        try:
            with urlopen(req, timeout=60) as r:
                status, raw = r.status, r.read().decode()
        except HTTPError as e:
            status, raw = e.code, e.read().decode()
        seen.append(raw)
        assert status == code, (title, more, status, raw)
        return json.loads(raw)

    app = launch()
    try:
        # TorBox downloads it first. Real progress shows, and a hidden file name still publishes.
        row = movie("Hidden Film")
        assert row["state"] == "waiting" and row["progress"] == .42 and row["choice"]["via"] == "usenet", row
        assert movie("Hidden Film", poll=True)["state"] == "waiting"
        row = movie("Hidden Film", poll=True)
        assert row["state"] == "available" and row["verified"] and len(posted) == 1, row
        assert linked[-1][0] == "usenet" and linked[-1][1] and not linked[-1][2]
        # A password published with the post is passed on for unpacking.
        assert movie("Locked Film")["state"] == "available" and posted[-1][1] and not posted[0][1]

        # Same quality: the cached torrent plays sooner. Better quality: Usenet wins.
        equal = movie("Equal Film")
        assert equal["choice"]["via"] == "torrent" and magnets == ["a" * 40], (equal, magnets)
        assert movie("Better Film")["choice"]["via"] == "usenet" and len(magnets) == 1

        # A program among the files means refusal, and the next one is offered.
        before = len(list(root.glob("*/*.strm")))
        row = movie("Fake Film", 422)
        assert "refused" in row["message"] and row["next"]["quality"] == "720p", row
        assert len(list(root.glob("*/*.strm"))) == before
        assert movie("Fake Film", next=True)["choice"]["quality"] == "720p"

        # A login page or a program in the NZB never reaches TorBox.
        count = len(posted)
        assert "couldn't add" in movie("Html Film", 422)["message"]
        movie("Virus Film", 422)
        assert len(posted) == count

        # A plan without Usenet is named once, then Usenet indexers rest.
        plan.clear()
        row = movie("Plan Film", 424)
        assert "Pro plan" in row["message"] and row["next"] is None, row
        searched.clear()
        row = movie("Later Film", 404)
        assert "Pro plan" in row["message"] and {n for n, _ in searched} == {2}, (row, searched)

        # Off by default.
        app.terminate()
        app.wait(timeout=12)
        plan.set()
        app = launch(REQUEST_ENABLE_TORBOX_USENET="")
        searched.clear()
        movie("Quiet Film", 404)
        assert {n for n, _ in searched} == {2} and len(posted) == count
        log.flush()
        everything = "\n".join(seen) + (data / "log").read_text() + (data / "request.db").read_bytes().decode("latin1")
        for secret in (NEWS, KEY, "torbox-key"):
            assert secret not in everything, secret
        print("Usenet passed: wait, hidden names, password, preference, fakes, bad NZBs, plan, off by default")
    finally:
        app.terminate()
        app.wait(timeout=12)
