"""All upstream services are loopback fixtures. Requires ffmpeg and ffprobe."""
import hashlib
import json
import ready
import os
import socket
import sqlite3
import subprocess
import tempfile
import threading
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

submitted = set()
polls = {"qbittorrent": 0, "slskd": 0}
scans = []
torrent = "a" * 40


class Fixture(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, data, cookie=False):
        self.send_response(200)
        if cookie:
            self.send_header("Set-Cookie", "SID=fixture; HttpOnly")
        self.end_headers()
        self.wfile.write(data if isinstance(data, bytes) else json.dumps(data).encode())

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if self.path == "/api/v2/auth/login":
            assert b"username=test" in body
            return self.reply(b"Ok.", True)
        if self.path == "/api/v2/torrents/add":
            assert self.headers["Cookie"] == "SID=fixture"
            assert ("magnet:?xt=urn:btih:" + torrent).encode() in body
            assert "qbittorrent" not in submitted
            submitted.add("qbittorrent")
            return self.reply(b"Ok.")
        if self.path == "/api/v0/transfers/downloads/owner":
            assert self.headers["X-API-Key"] == "test"
            assert json.loads(body) == [{"filename": "test.mp3", "size": size}]
            assert "slskd" not in submitted
            submitted.add("slskd")
            return self.reply(True)
        assert self.path == "/api/libraries/books/scan"
        assert self.headers["Authorization"] == "Bearer test"
        scans.append(True)
        self.reply({})

    def do_GET(self):
        if self.path.startswith("/api/items/item-"):
            assert self.headers["Authorization"] == "Bearer test"
            assert self.path.endswith("/cover?width=480")
            return self.reply(Path("web/static/covers/dracula.webp").read_bytes())
        if self.path.startswith("/api/v1/search?"):
            return self.reply([dict(indexerId=1,protocol="torrent",title="Book 2",infoHash=torrent,seeders=3)])
        if self.path == "/api/v1/indexer":
            return self.reply([dict(id=1,name="Books",enable=True,protocol="torrent",supportsSearch=True)])
        if self.path == "/api/v1/indexerstatus":
            return self.reply([])
        if self.path.startswith("/api/v2/torrents/info?hashes=" + torrent):
            if "qbittorrent" not in submitted:
                return self.reply([])
            polls["qbittorrent"] += 1
            partial = polls["qbittorrent"] < 3
            return self.reply([dict(hash=torrent, size=size, state="downloading" if partial else "uploading",
                                    progress=.5 if partial else 1, amount_left=size//2 if partial else 0, dlspeed=42)])
        if self.path == "/api/v0/transfers/downloads/owner":
            if "slskd" not in submitted:
                return self.reply({"directories": []})
            polls["slskd"] += 1
            partial = polls["slskd"] < 3
            return self.reply({"directories": [{"files": [dict(filename="test.mp3", size=size,
                bytesTransferred=size//2 if partial else size, averageSpeed=33,
                state="InProgress" if partial else "Completed, Succeeded")]}]})
        assert self.path.startswith("/api/libraries/books/items?")
        self.reply({"results": [dict(id="item-"+str(i), path=str(p), mediaType="book", media=dict(numAudioFiles=len(list(p.glob("*.mp3")))+len(list(p.glob("*.m4b")))))
                                for i,p in enumerate(library.iterdir())] + [
                dict(id="owned", mediaType="book", path="/other/Owned",
                     media=dict(numAudioFiles=1, metadata=dict(asin="B012345678"))),
                dict(id="missing", mediaType="book", isMissing=True,
                     media=dict(numAudioFiles=1, metadata=dict(asin="B012345678")))]})


with tempfile.TemporaryDirectory() as temp:
    root = Path(temp).resolve()
    inbox, library, stage = (root / x for x in ("inbox", "library", "stage"))
    for folder in (inbox, library, stage):
        folder.mkdir()
    index = root / "exports"
    index.mkdir()
    audio = inbox / "test.mp3"
    subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i",
                    "sine=frequency=500:duration=1", str(audio)], check=True)
    size = audio.stat().st_size
    (inbox / "bad.mp3").write_bytes(b"not audio")
    (inbox / "link.mp3").symlink_to(audio)
    (library / "Book 6 [librivox:6]").mkdir()
    catalog = []
    for i, engine in enumerate(["local", "qbittorrent", "slskd", "local", "local", "local", "local"], 1):
        file = {4: inbox / "bad.mp3", 5: inbox / "link.mp3"}.get(i, audio)
        track = dict(path=file.name, bytes=file.stat().st_size, remote="test.mp3",
                     sha256="0"*64 if i == 7 else hashlib.sha256(file.read_bytes()).hexdigest())
        catalog.append(dict(engine=engine, key=f"librivox:{i}", title=f"Book {i}",
                            tracks=[track], rights="self-generated", hash=torrent, peer="owner"))
    catalog.insert(0, dict(catalog[0], engine="slskd"))
    catalog.extend([
        dict(catalog[2], key="librivox:9", hash="f"*40, asin="B012345678", title="Already owned"),
        dict(catalog[7], key="librivox:10", title="Fallback", priority=5),
        dict(catalog[1], key="librivox:10", title="Fallback")])
    listing="https://audiobookbay.lu/fixture/"
    catalog[2]["audiobookbay"]=listing
    catalog.append(dict(catalog[1],key="librivox:2",priority=80,title="Higher-ranked alternate"))
    meta=root/"chapter.txt"
    meta.write_text(";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=500\ntitle=Arrival\n"
                    "[CHAPTER]\nTIMEBASE=1/1000\nSTART=500\nEND=1000\ntitle=Home\n")
    second=inbox/"second.mp3"
    subprocess.run(["ffmpeg","-loglevel","error","-i",str(audio),"-i",str(meta),
                    "-map_chapters","1","-c","copy",str(second)],check=True)
    second_hash=hashlib.sha256(second.read_bytes()).hexdigest()
    first=catalog[1]["tracks"][0]
    catalog.append(dict(catalog[1],key="librivox:11",title="Merged",author="Fixture Author",
                        narrator="Reader",merge_m4b=True,tracks=[first,dict(first,path="second.mp3",bytes=second.stat().st_size,sha256=second_hash)]))
    manifest = root / "sources.json"
    manifest.write_text(json.dumps(catalog))
    server = ThreadingHTTPServer(("127.0.0.1", 0), Fixture)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    upstream = f"http://127.0.0.1:{server.server_port}"
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    settings = dict(BIND=address, DATA_DIR=root/"db", ENABLE_LAN_QUEUE="true", ENABLE_AUDIOBOOKBAY_SEARCH="true", ENABLE_SOURCE_FALLBACK="true", ENABLE_ACQUISITION="true", ENABLE_LIBRIVOX="false",
                    PROWLARR_URL=upstream, PROWLARR_API_KEY="test", SOURCES=manifest, EXPORT_INDEX=index, IMPORT_DIR=library, INBOX=inbox, STAGING_DIR=stage, ABS_URL=upstream,
                    ABS_TOKEN="test", ABS_LIBRARY_ID="books", QBIT_URL=upstream, QBIT_USERNAME="test",
                    QBIT_PASSWORD="test", SLSKD_URL=upstream, SLSKD_API_KEY="test")
    def start():
        return subprocess.Popen(["target/debug/request"], env=dict(os.environ, **{
            "REQUEST_"+k: str(v) for k,v in dict(settings, AUTH="off").items()}))
    def call(path, data=None):
        request = urllib.request.Request("http://"+address+"/api/v1/"+path,
            data=json.dumps(data).encode() if data else None, headers={"Content-Type":"application/json"})
        with urllib.request.urlopen(request, timeout=5) as response:
            return json.load(response)
    proc = start()
    try:
        ready.wait(address)
        assert call("sources?key=librivox:1")["results"][0]["engine"] == "local"
        route="audiobooks/audiobookbay/approved"
        approved=call(route)
        assert len(approved)==1 and "hash" not in approved[0] and "fingerprint" not in approved[0]
        for body,status in [({"url":listing+"other"},403),({"url":"https://example.org/fixture"},400),
                            ({"url":listing,"hash":torrent},422)]:
            try:
                call(route,body)
                raise AssertionError(body)
            except urllib.error.HTTPError as e:
                assert e.code==status, e
        hit=call("explore?q=Book%202")["hits"][0]
        assert hit["release"] and "Approved" in hit["reasons"]
        pinned=call(route,{"url":listing})
        assert call("explore/select",{"id":hit["release"]})["job_id"]==pinned["job_id"]
        assert call(route,{"url":listing})["job_id"]==pinned["job_id"]
        assert pinned["listing"]==listing.rstrip("/")
        for i in range(1,9):
            call("requests", dict(title="untrusted display label", key=f"librivox:{i}"))
        restarted = False
        for _ in range(80):
            rows = {int(j["external_id"]):j for j in call("activity")}
            if not restarted and all(rows[i]["speed"] for i in (2,3)):
                assert rows[2]["bytes_done"] == size-size//2
                proc.terminate()
                proc.wait()
                # Simulate an interrupted copy before restart.
                with sqlite3.connect(root/"db"/"request.db") as db:
                    job_id, fingerprint = db.execute("SELECT id, fingerprint FROM acquisition_jobs WHERE source='qbittorrent'").fetchone()
                partial = stage / f"request-{job_id}-{fingerprint}"
                partial.mkdir()
                (partial/"0001.mp3").write_bytes(b"interrupted")
                proc = start()
                restarted = True
            if all(rows[i]["state"]=="completed" for i in (1,2,3)):
                break
            time.sleep(.5)
        assert restarted and len(scans)==3, rows
        for i in (1,2,3):
            assert rows[i]["item_id"] and rows[i]["state"]=="completed", rows
            assert (library/f"Book {i} [librivox:{i}]"/"0001.mp3").read_bytes()==audio.read_bytes()
        def cover_url(i):
            return f"http://{address}/api/v1/activity/{rows[i]['job_id']}/cover"
        with urllib.request.urlopen(cover_url(1), timeout=5) as response:
            assert response.headers["Content-Type"] == "image/webp"
            assert response.read() == Path("web/static/covers/dracula.webp").read_bytes()
        try:
            urllib.request.urlopen(cover_url(8), timeout=5)
            raise AssertionError("Unconfirmed job exposed artwork")
        except urllib.error.HTTPError as error:
            assert error.code == 404
        assert all(rows[i]["state"]=="failed" for i in range(4,8)), rows
        assert rows[8]["state"]=="requested" and not list(stage.iterdir())
        assert not list((library/"Book 6 [librivox:6]").iterdir())
        subprocess.run(["python3", "tools/approve_audio.py", str(inbox), "librivox:8",
                        "Approved export", "test.mp3", "--rights", "fixture",
                        "--export-index", str(index)], check=True)
        for _ in range(85):
            row = next(j for j in call("activity") if j["external_id"]=="8")
            if row["state"]=="completed":
                break
            time.sleep(.5)
        assert row["source"]=="audiobook-dl" and row["item_id"], row
        assert call("sources?q=export")["results"][0]["key"]=="librivox:8"
        for n in (9,10):
            call("requests", dict(title="fixture", key=f"librivox:{n}"))
        for _ in range(50):
            jobs=call("activity")
            chain=[j for j in jobs if j["external_id"]=="10"]
            if chain[0]["state"]=="completed":
                break
            time.sleep(.5)
        owned=next(j for j in jobs if j["external_id"]=="9")
        assert owned["item_id"]=="owned" and owned["source"]=="Audiobookshelf", owned
        assert [j["state"] for j in chain]==["completed","failed"], chain
        assert chain[0]["fallback_from"]==chain[1]["job_id"]
        assert chain[1]["error"]=="Checksum mismatch"
        assert len(scans)==5
        call("requests",dict(title="Merged",key="librivox:11"))
        for _ in range(50):
            merged=next(j for j in call("activity") if j["external_id"]=="11")
            if merged["state"] in ("failed","completed"):
                break
            time.sleep(.5)
        assert merged["state"]=="completed",merged
        output=library/"Merged [librivox:11]"/"recording.m4b"
        probe=json.loads(subprocess.check_output(["ffprobe","-v","error","-show_chapters",
                         "-show_format","-of","json",str(output)]))
        tags=probe["format"]["tags"]
        assert [c["tags"]["title"] for c in probe["chapters"]]==["Chapter 1","Arrival","Home"] and tags["artist"]=="Fixture Author" and tags["composer"]=="Reader"
        assert hashlib.sha256(second.read_bytes()).hexdigest()==second_hash and audio.exists()
        print("Pipeline smoke test passed")
    finally:
        proc.terminate()
        proc.wait()
        server.shutdown()
