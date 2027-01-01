"""Authenticated direct-play boundary, fake Jellyfin only. Requires target/debug/request."""
import json
import os
import socket
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.error import HTTPError
from urllib.parse import parse_qs, urlsplit
from urllib.request import Request, urlopen

MOVIE = "a" * 32
SERIES = "b" * 32
REDIRECT = "c" * 32
SECRET = "fixture-playback-key"

class Jelly(BaseHTTPRequestHandler):
    def do_GET(self):
        self.answer(False)

    def do_HEAD(self):
        self.answer(True)

    def answer(self, head):
        assert self.headers["Authorization"] == f'MediaBrowser Token="{SECRET}"'
        path = urlsplit(self.path)
        if path.path == "/Items":
            id = parse_qs(path.query).get("Ids", [""])[0]
            rows = [dict(Id=id, Type="Series" if id == SERIES else "Movie",
                         Name="Fixture", RunTimeTicks=100000000,
                         MediaSources=[{"Path":"/secret/movie.mp4"}],
                         People=[dict(Name="Actor", Type="Actor", Role="Spoiler")],
                         Chapters=[dict(StartPositionTicks=0, Name="Spoiler")])] if id in (MOVIE, SERIES, REDIRECT) else []
            data = json.dumps(dict(Items=rows)).encode()
            self.send_response(200)
            self.send_header("Content-Type","application/json")
            self.send_header("Content-Length",str(len(data)))
            self.end_headers()
            if not head:
                self.wfile.write(data)
        elif path.path == f"/Videos/{REDIRECT}/stream":
            self.send_response(302)
            self.send_header("Location","http://127.0.0.1:1/should-not-follow")
            self.end_headers()
        elif path.path == f"/Videos/{MOVIE}/stream":
            assert parse_qs(path.query) == {"static":["true"]}
            data=b"fixture-video"
            partial=self.headers.get("Range") == "bytes=0-3"
            self.send_response(206 if partial else 200)
            self.send_header("Content-Type","video/mp4")
            self.send_header("Accept-Ranges","bytes")
            if partial:
                self.send_header("Content-Range",f"bytes 0-3/{len(data)}")
                data=data[:4]
            self.send_header("Content-Length",str(len(data)))
            self.end_headers()
            if not head:
                self.wfile.write(data)
        else:
            self.send_error(404)

def get(url, expected=200, **kwargs):
    try:
        with urlopen(Request(url, **kwargs), timeout=8) as r:
            assert r.status==expected, (r.status,expected)
            return r.read(), r.headers
    except HTTPError as e:
        assert e.code==expected, (e.code,expected)
        return e.read(), e.headers

with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1",0),Jelly) as jf:
    threading.Thread(target=jf.serve_forever,daemon=True).start()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        addr="127.0.0.1:%d"%sock.getsockname()[1]
    env={k:v for k,v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_BIND=addr,REQUEST_AUTH="off",REQUEST_DATA_DIR=tmp,
               REQUEST_ENABLE_CINEMA="true",REQUEST_ENABLE_ARCHIVE="false",
               REQUEST_ENABLE_IN_APP_PLAYBACK="true",REQUEST_JELLYFIN_API_KEY=SECRET,
               REQUEST_JELLYFIN_URL=f"http://127.0.0.1:{jf.server_port}")
    app=subprocess.Popen(["target/debug/request"],env=env)
    try:
        base="http://"+addr
        for _ in range(80):
            try:
                get(base+"/healthz")
                break
            except OSError:
                time.sleep(.1)
        else:
            raise RuntimeError("Request did not start")
        endpoint=base+"/api/v1/playback/jellyfin/"
        raw,_=get(endpoint+MOVIE)
        assert SECRET.encode() not in raw and b"/secret/" not in raw and b"Spoiler" not in raw
        info=json.loads(raw)
        assert info["chapterStartsMs"]==[0] and info["sceneFacts"]==[]
        assert info["credits"]==[{"name":"Actor","type":"Actor"}]
        assert info["mediaPath"]=="/api/v1/playback/jellyfin/"+MOVIE+"/media"
        payload,headers=get(base+info["mediaPath"],206,headers={"Range":"bytes=0-3"})
        assert payload==b"fixt" and headers["Content-Range"].startswith("bytes 0-3/")
        assert headers["Cache-Control"]=="private, no-store"
        payload,_=get(base+info["mediaPath"],method="HEAD")
        assert payload==b""
        get(base+info["mediaPath"],400,headers={"Range":"bytes=0-3,8-9"})
        get(endpoint+SERIES,404)
        get(endpoint+SERIES+"/media",404)
        get(endpoint+REDIRECT+"/media",502)
        get(endpoint+"invalid",400)
    finally:
        app.terminate()
        app.wait(timeout=15)
print("Playback HTTP contract passed")
