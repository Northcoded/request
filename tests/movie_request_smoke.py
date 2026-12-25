"""One-click movie flow against isolated Jellyfin, Prowlarr and TorBox doubles."""
import fake_cdn
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit
from urllib.request import Request, urlopen
from urllib.error import HTTPError

cloud = "a"*40
cached = "b"*40
uncached = "c"*40
submits = []
scans = []
ranges = []
inspections = []
removed = []


def torrent(n, title, fingerprint):
    return dict(id=n, hash=fingerprint, download_present=True, files=[
        dict(id=0, size=4000000000, name=title+".2024.1080p.mkv"),
        dict(id=1, size=30000000, name=title+".2024.sample.mp4")])


class Fake(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, value):
        self.send_response(200)
        self.send_header("Content-Type","application/json")
        self.end_headers()
        self.wfile.write(json.dumps(value).encode())

    def do_GET(self):
        if fake_cdn.serve(self):
            return
        url=urlsplit(self.path)
        q=parse_qs(url.query)
        if url.path=="/Sessions":
            return self.reply([])
        if url.path=="/Items":
            assert self.headers["Authorization"] == 'MediaBrowser Token="jelly"'
            assert "X-Emby-Token" not in self.headers
            items=[dict(Name=f.stem,Id=str(i+1)*32,Type="Movie",Path=str(f)) for i,f in enumerate(sorted(root.glob("*/*.strm")))]
            return self.reply(dict(Items=items,TotalRecordCount=len(items)))
        if url.path.startswith("/Videos/"):
            assert self.headers["Authorization"] == 'MediaBrowser Token="jelly"'
            assert "X-Emby-Token" not in self.headers
            assert self.headers["Range"]=="bytes=0-4095"
            ranges.append(url.path)
            self.send_response(206)
            self.send_header("Content-Type","video/mp4")
            self.end_headers()
            self.wfile.write(b"fixture video bytes")
            return
        if url.path=="/api/v1/indexer":
            return self.reply([dict(id=i,name="Indexer %d"%i,enable=True,protocol="torrent",supportsSearch=True,
                capabilities=dict(movieSearchParams=["q"],categories=[dict(id=2000)])) for i in (12,99)])
        if url.path=="/api/v1/indexerstatus":
            return self.reply([])
        if url.path=="/api/v1/search":
            assert q["indexerIds"]==["12"] and self.headers["X-Api-Key"]=="prowl"
            title=q["query"][0]
            return self.reply([dict(indexerId=i,protocol="torrent",title=title+" "+quality,infoHash=h)
                               for i,h,quality in [(99,cloud,"1080p"),(12,uncached,"1080p"),(12,cached,"720p")]])
        if url.path.endswith("/requestdl"):
            assert q["token"]==["fixture-key"] and q["file_id"]==["0"]
            return self.reply(dict(success=True,data=fake_cdn.link(self.server.server_port,"fixture-key")))
        assert self.headers["Authorization"]=="Bearer fixture-key"
        if url.path.endswith("/checkcached"):
            assert cloud not in q["hash"][0]
            return self.reply(dict(success=True,data=[dict(hash=cached,files=torrent(21,"Second.Film",cached)["files"])]))
        assert url.path.endswith("/mylist")
        first=torrent(20,"Garden.Film",cloud)
        second=torrent(21,"Second.Film",cached)
        item=first if q.get("id")==["20"] else second
        if q.get("id")==["21"] and not inspections:
            inspections.append(21)
            item["download_present"]=False
        self.reply(dict(success=True,data=item if "id" in q else [first]))

    def do_POST(self):
        if self.path=="/Library/Refresh":
            assert self.headers["Authorization"] == 'MediaBrowser Token="jelly"'
            assert "X-Emby-Token" not in self.headers
            scans.append(1)
            return self.reply({})
        raw=self.rfile.read(int(self.headers["Content-Length"]))
        if self.path.endswith("/controltorrent"):
            assert json.loads(raw)==dict(torrent_id=21,operation="delete")
            removed.append(21)
            return self.reply(dict(success=True,data=None))
        assert self.path.endswith("/createtorrent")
        assert cached.encode() in raw and b"add_only_if_cached" in raw and b"true" in raw
        submits.append(1)
        self.reply(dict(success=True,data=dict(torrent_id=21)))


def request(path, data):
    req=Request(base+path,data=json.dumps(data).encode(),headers={"Content-Type":"application/json","Origin":base})
    with urlopen(req,timeout=10) as res:
        return json.load(res)


with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1",0),Fake) as provider:
    root=Path(tmp).resolve()/"movies"
    root.mkdir()
    threading.Thread(target=provider.serve_forever,daemon=True).start()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        addr="127.0.0.1:%d"%sock.getsockname()[1]
    host="http://127.0.0.1:%d"%provider.server_port
    base="http://"+addr
    env={k:v for k,v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_AUTH="off",REQUEST_BIND=addr,REQUEST_DATA_DIR=tmp,
               REQUEST_TORBOX_API_URL=host+"/",REQUEST_TORBOX_API_KEY="fixture-key",
               REQUEST_STREAM_MOVIES_DIR=str(root),REQUEST_JELLYFIN_MOVIES_PATH=str(root),
               REQUEST_STREAM_BASE_URL=base,REQUEST_JELLYFIN_URL=host,REQUEST_JELLYFIN_API_KEY="jelly",
               REQUEST_MOVIE_INDEXERS="12",REQUEST_PROWLARR_URL=host,REQUEST_PROWLARR_API_KEY="prowl")
    for name in ("CINEMA","MOVIE_REQUESTS","TORBOX","STREAM_POC"):
        env["REQUEST_ENABLE_"+name]="true"
    app=subprocess.Popen(["target/debug/request"],env=env)
    try:
        for _ in range(80):
            try:
                with urlopen(base+"/api/v1/debrid/capabilities",timeout=2) as r:
                    assert json.load(r)["movie_requests"]
                break
            except OSError:
                time.sleep(.1)
        try:
            request("/api/v1/movies/request",dict(title="Unknown Film",year=2024,poll=True))
        except HTTPError as e:
            assert e.code==409,e
        else:
            raise AssertionError("A poll must not start a new request")
        for n,title in enumerate(["Garden Film","Second Film"],1):
            for retry in range(2):
                row=request("/api/v1/movies/request",dict(title=title,year=2024))
                if n==2 and retry==0:
                    assert row["state"]=="waiting"
                    row=request("/api/v1/movies/request",dict(title=title,year=2024,poll=True))
                assert row["state"]=="available" and row["verified"],row
                assert row["link"].startswith(host+"/web/") and "fixture-key" not in str(row)
            assert len(submits)==n-1 and len(scans)==n
        assert len(ranges)==4
        links=list(root.glob("*/*.strm"))
        assert len(links)==2 and all(f.read_text().startswith(base+"/stream/") for f in links)
        try:
            request("/api/v1/debrid/transfers/1/delete",{})
        except HTTPError as e:
            assert e.code==403,e
        else:
            raise AssertionError("Existing cloud item must remain read-only")
        # Done watching. Files that were in the account before Request stay there.
        with urlopen(base+"/api/v1/watching",timeout=9) as r:
            rows={w["title"]:w for w in json.load(r)}
        assert rows["Second Film"]["key"]=="secondfilm" and rows["Second Film"]["link"].startswith(host)
        done=lambda title:request("/api/v1/watching/movie/%d/done"%rows[title]["id"],{})["message"]
        assert "stays there" in done("Garden Film") and not removed
        assert done("Second Film")=="Removed from Jellyfin and TorBox." and removed==[21]
        assert not list(root.iterdir())
        with urlopen(base+"/api/v1/watching",timeout=9) as r:
            assert json.load(r)==[]
    finally:
        app.terminate()
        app.wait(timeout=10)
        provider.shutdown()
