"""One-movie STRM proof. Synthetic TorBox + Jellyfin, no account or LAN access."""
import http.client
import fake_cdn
import json
import os
import socket
import subprocess
import tempfile
import threading
import time
import urllib.error
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

HASH = "a" * 40
jelly_mode = []
calls = {"created": 0, "resolved": 0, "refreshed": 0}


class TorBox(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def reply(self, data):
        body = json.dumps({"success": True, "data": data}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        assert self.headers["Authorization"] == "Bearer fixture-torbox"
        assert self.path == "/v1/api/torrents/createtorrent"
        body = self.rfile.read(int(self.headers["Content-Length"]))
        assert b"add_only_if_cached" in body and b"\r\ntrue\r\n" in body, body
        assert b"magnet:?xt=urn:btih:" + HASH.encode() in body
        calls["created"] += 1
        return self.reply({"torrent_id": 42})

    def do_GET(self):
        if fake_cdn.serve(self):
            return
        if self.path.startswith("/v1/api/torrents/mylist?"):
            assert self.headers["Authorization"] == "Bearer fixture-torbox"
            assert "token=" not in self.path
            return self.reply({
                "id": 42, "download_state": "cached", "download_present": True,
                "progress": 1,
                "files": [{"id": 7, "name": "Sample.Movie.2024.1080p.mkv",
                           "size": 11_000_000}]
            })
        assert self.path.startswith("/v1/api/torrents/requestdl?")
        assert "Authorization" not in self.headers
        assert parse_qs(urlparse(self.path).query)["token"] == ["fixture-torbox"]
        assert "torrent_id=42" in self.path and "file_id=7" in self.path
        calls["resolved"] += 1
        return self.reply(fake_cdn.link(self.server.server_port, "fixture-torbox"))


class Jellyfin(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        assert self.headers["Authorization"] == 'MediaBrowser Token="fixture-jellyfin"'
        assert "X-Emby-Token" not in self.headers
        assert self.path == "/Library/Refresh", self.path
        calls["refreshed"] += 1
        self.send_response(204)
        self.end_headers()

    def do_GET(self):
        assert self.headers["Authorization"] == 'MediaBrowser Token="fixture-jellyfin"'
        assert "X-Emby-Token" not in self.headers
        assert self.path.startswith("/Items?"), self.path
        if jelly_mode == ["down"]:
            self.send_response(503)
            self.end_headers()
            return
        matches = list(self.server.movies.rglob("*.strm"))
        items = ([{"Id": "fixture-movie", "Path": str(Path("/data/media/streams/movies") / matches[0].relative_to(self.server.movies))}]
                 if matches and calls["refreshed"] > 0 and jelly_mode != ["scanning"] else [])
        body = json.dumps({"Items": items, "TotalRecordCount": len(items)}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(body)


def api(base, path, method="GET", payload=None, status=200):
    request = urllib.request.Request(base + path, method=method,
        data=json.dumps(payload).encode() if payload is not None else
            (b"" if method == "POST" else None))
    if payload is not None:
        request.add_header("Content-Type", "application/json")
    try:
        with urllib.request.urlopen(request, timeout=10) as response:
            code, data = response.status, response.read()
    except urllib.error.HTTPError as err:
        code, data = err.code, err.read()
    assert code == status, (path,code,status,data[:300])
    return json.loads(data) if data else None


def play(host, path, method="GET", extra=None, expected=206):
    conn = http.client.HTTPConnection(host, timeout=10)
    conn.request(method,path,headers=extra or {})
    response = conn.getresponse()
    assert response.status == expected, (path,response.status,expected)
    body = response.read()
    conn.close()
    assert response.getheader("Location") is None
    assert "fixture-torbox" not in str(response.getheaders())
    return body, dict(response.getheaders())


with tempfile.TemporaryDirectory() as temp:
    movies = Path(temp,"movies").resolve()
    movies.mkdir()
    unrelated = movies / "existing-library-file.txt"
    unrelated.write_text("leave unchanged")
    torbox = ThreadingHTTPServer(("127.0.0.1",0),TorBox)
    jellyfin = ThreadingHTTPServer(("127.0.0.1",0),Jellyfin)
    jellyfin.movies = movies
    threading.Thread(target=torbox.serve_forever,daemon=True).start()
    threading.Thread(target=jellyfin.serve_forever,daemon=True).start()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        bind = "127.0.0.1:%d" % sock.getsockname()[1]
    base = "http://" + bind
    env = dict(os.environ,REQUEST_BIND=bind,REQUEST_AUTH="off",
        REQUEST_DATA_DIR=str(Path(temp,"db")),
        REQUEST_ENABLE_TORBOX="true",REQUEST_TORBOX_API_KEY="fixture-torbox",
        REQUEST_TORBOX_API_URL="http://127.0.0.1:%d/" % torbox.server_port,
        REQUEST_ENABLE_STREAM_POC="true",REQUEST_STREAM_MOVIES_DIR=str(movies),
        REQUEST_STREAM_BASE_URL=base + "/",
        REQUEST_JELLYFIN_URL="http://127.0.0.1:%d/" % jellyfin.server_port,
        REQUEST_JELLYFIN_API_KEY="fixture-jellyfin",
        REQUEST_JELLYFIN_MOVIES_PATH="/data/media/streams/movies")
    process = subprocess.Popen(["target/debug/request"],env=env,
        stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
    try:
        for _ in range(150):
            try:
                with urllib.request.urlopen(base + "/readyz",timeout=1):
                    break
            except urllib.error.URLError:
                if process.poll() is not None:
                    raise AssertionError(process.stderr.read().decode())
                time.sleep(.06)
        else:
            raise AssertionError("Request not ready")
        path = "/api/v1/debrid/transfers"
        media = dict(title="Fixture torrent",media_type="movie",hash=HASH,
                     rights="Self-generated test",authorized=True)
        transfer = api(base,path,"POST",media,201)
        assert transfer["state"] == "queued"
        ready = api(base,path + "/%d" % transfer["id"])
        assert ready["transfer"]["state"] == "ready"
        publish = "/api/v1/stream-poc/movies"
        assert api(base,"/api/v1/debrid/capabilities")["stream_poc"]
        assert api(base,publish) == []
        movie = dict(transfer_id=transfer["id"],file_id=7,title="Sample Movie",
                     year=2024,authorized=True)
        api(base,publish,"POST",dict(movie,authorized=False),403)
        api(base,publish,"POST",dict(movie,title="Different Movie"),422)
        added = api(base,publish,"POST",movie,201)
        assert added["state"] in ("preparing","repairing")
        api(base,publish,"POST",movie,409)
        files = list(movies.rglob("*.strm"))
        assert len(files) == 1,files
        url = files[0].read_text().strip()
        parsed = urlparse(url)
        assert parsed.netloc == bind and parsed.path.startswith("/stream/")
        assert "fixture-torbox" not in url
        size = fake_cdn.SIZE
        body, head = play(bind,parsed.path,extra={"Range":"bytes=0-1023"})
        assert body == fake_cdn.DATA[:1024]
        assert head["content-range"] == "bytes 0-1023/%d" % size
        body, head = play(bind,parsed.path,method="HEAD",expected=200)
        assert head["content-length"] == str(size) and head["accept-ranges"] == "bytes"
        assert play(bind,parsed.path,extra={"Range":"bytes=-500"})[0] == fake_cdn.DATA[-500:]
        play(bind,parsed.path,extra={"Range":"bytes=%d-" % size},expected=416)
        # Seeking reuses the link instead of asking TorBox every time.
        assert calls["resolved"] == 1, calls
        # A connection that drops halfway carries on from the same byte.
        fake_cdn.cut_next.append(70_000)
        assert play(bind,parsed.path,expected=200)[0] == fake_cdn.DATA
        assert fake_cdn.seen[-1] == "bytes=70000-%d" % (size - 1), fake_cdn.seen[-1]
        where = publish + "/%d" % added["id"]
        # Neither a slow scan, a Jellyfin outage nor a TorBox failure may stick to the movie.
        jelly_mode.append("scanning")
        assert api(base,where)["state"] == "preparing"
        fake_cdn.broken.append(1)
        play(bind,parsed.path,expected=502)
        assert api(base,where)["state"] == "preparing"
        fake_cdn.broken.clear()
        jelly_mode[:] = ["down"]
        assert api(base,where)["state"] == "repairing"
        jelly_mode[:] = ["scanning"]
        assert api(base,where)["state"] == "preparing"
        jelly_mode.clear()
        status = api(base,where)
        assert status["state"] == "available" and status["jellyfin_item_id"] == "fixture-movie"
        assert api(base,publish) == [dict(id=added["id"],title="Sample Movie",year=2024,state="available")]
        assert calls["refreshed"] >= 1
        api(base,publish + "/%d" % added["id"],"DELETE",status=204)
        assert api(base,publish) == []
        assert not list(movies.rglob("*.strm"))
        assert unrelated.read_text() == "leave unchanged"
        play(bind,parsed.path,expected=404)
        assert api(base,publish + "/%d" % added["id"],status=410) is None
        # A removed entry must not block a subsequent authorized re-request.
        again = api(base,publish,"POST",movie,201)
        assert again["id"] != added["id"]
        assert len(list(movies.rglob("*.strm"))) == 1
        api(base,publish + "/%d" % again["id"],"DELETE",status=204)
        assert unrelated.read_text() == "leave unchanged"
        print("STRM POC smoke passed: matching, dedupe, file scope, ranges, resumed stream, recovery, refresh, Jellyfin match, removal")
    finally:
        process.terminate()
        process.wait(timeout=9)
        torbox.shutdown()
        jellyfin.shutdown()
