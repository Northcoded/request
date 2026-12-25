"""Run after cargo build. Synthetic listing, real MP3s, loopback clients only."""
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
import urllib.error
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

torrent = "e" * 40
other = "b" * 40
save = "/data/request-audio"
sent = []
logins = []
metadata = []
scans = []
partial="c"*40
mixed="d"*40
stalled="a"*40
replacement="f"*40
stopped=set()
removed={}


class Fixture(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def answer(self, value, cookie=False):
        self.send_response(200)
        if cookie:
            self.send_header("Set-Cookie", "SID=test; HttpOnly")
        self.end_headers()
        self.wfile.write(value if isinstance(value, bytes) else json.dumps(value).encode())

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if self.path == "/api/v2/auth/login":
            assert urllib.parse.parse_qs(body.decode())=={"username":["test"],"password":["test"]}
            assert self.headers["Origin"]==upstream and self.headers["Referer"]==upstream+"/"
            logins.append(True)
            self.send_response(204)
            self.send_header("Set-Cookie","proxy=fixture; Path=/")
            self.send_header("Set-Cookie",f"QBT_SID_8080=test{len(logins)}; HttpOnly; Path=/")
            self.end_headers()
            return
        if self.path in ("/api/v2/torrents/stop","/api/v2/torrents/start","/api/v2/torrents/delete"):
            args=urllib.parse.parse_qs(body.decode())
            h=args["hashes"][0]
            assert h in (partial,mixed,stalled)
            if self.path.endswith("stop"):
                stopped.add(h)
            elif self.path.endswith("start"):
                stopped.remove(h)
            else:
                assert h in stopped or h==stalled
                removed[h]=args["deleteFiles"][0]
            return self.answer(b"Ok.")
        if self.path == "/api/v2/torrents/add":
            assert self.headers["Cookie"] == "QBT_SID_8080=test2"
            h = replacement if replacement.encode() in body else torrent
            assert ("magnet:?xt=urn:btih:" + h).encode() in body
            assert save.encode() in body and b'autoTMM' in body
            sent.append(h)
            return self.answer(b"Ok.")
        assert self.path == "/api/libraries/books/scan"
        scans.append(True)
        self.answer({})

    def do_GET(self):
        if self.path=="/api/v2/app/version":
            assert self.headers["Cookie"]=="QBT_SID_8080=test1"
            return self.answer(b"v5.2.0")
        if self.path.startswith("/api/libraries/books/items?"):
            assert self.headers["Authorization"] == "Bearer test"
            return self.answer({"results": [
                dict(id="recovered" if p.name=="Fixture" else "added", path=str(p), mediaType="book",
                     media=dict(numAudioFiles=2,metadata=dict(title=p.name)))
                for p in (output.glob("Fixture *") if len(scans)<2 else
                          [*output.glob("Fixture *"),output/"Author"/"Fixture"]) if scans]})
        if self.path.startswith("/api/v2/torrents/info?hashes="):
            if len(logins)==1:
                assert self.headers["Cookie"]=="QBT_SID_8080=test1"
                self.send_response(403)
                self.end_headers()
                return
            assert self.headers["Cookie"]=="QBT_SID_8080=test2"
            h = self.path.split("=")[1]
            if h in (mixed,partial,stalled):
                return self.answer([dict(hash=h,state="stoppedDL" if h in stopped else "downloading",
                    progress=.5,save_path=save,size=100,amount_left=50)])
            if h in (torrent,replacement) and h not in sent:
                return self.answer([])
            if h == torrent and not metadata:
                metadata.append(True)
                return self.answer([dict(hash=h,size=0,state="metaDL",progress=0,amount_left=0,
                                         num_seeds=0,save_path=save)])
            return self.answer([dict(hash=h, size=total, state="uploading", progress=1,
                amount_left=0, save_path=save if h in (torrent,replacement) else "/data/unrelated")])
        if self.path.endswith(partial) or self.path.endswith(mixed):
            return self.answer([dict(progress=.5),dict(progress=1 if self.path.endswith(mixed) else .4)])
        assert self.path in ["/api/v2/torrents/files?hash=" + h for h in (torrent,replacement)]
        self.answer([dict(name=p.name, size=p.stat().st_size, progress=1, priority=1)
                     for p in inbox.iterdir()])


with tempfile.TemporaryDirectory() as directory:
    root = Path(directory).resolve()
    inbox, output, staging = [root / n for n in ["inbox", "books", "stage"]]
    for entry in (inbox, output, staging):
        entry.mkdir()
    for n in (10, 2):
        subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i",
                        f"sine=frequency={n*100}:duration=1", str(inbox / f"{n}.mp3")], check=True)
    (inbox / "cover.jpg").write_bytes(b"Not audio")
    total = sum(p.stat().st_size for p in inbox.iterdir())
    fixture = ThreadingHTTPServer(("127.0.0.1", 0), Fixture)
    threading.Thread(target=fixture.serve_forever, daemon=True).start()
    upstream = f"http://127.0.0.1:{fixture.server_port}"
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        addr = f"127.0.0.1:{sock.getsockname()[1]}"
    opts = dict(BIND=addr, DATA_DIR=root, ENABLE_LAN_QUEUE="true", ENABLE_ACQUISITION="true", ENABLE_LIBRIVOX="false",
                ENABLE_SOURCE_FALLBACK="true",ENABLE_AUDIOBOOKBAY_SEARCH="true", ENABLE_BAY_DOWNLOADS="true", INBOX=inbox,
                IMPORT_DIR=output, STAGING_DIR=staging, QBIT_URL=upstream, QBIT_SAVE_PATH=save,
                QBIT_USERNAME="test", QBIT_PASSWORD="test", ABS_URL=upstream, ABS_TOKEN="test",
                ABS_LIBRARY_ID="books")
    env = {k:v for k,v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update({"REQUEST_"+k:str(v) for k,v in opts.items()}, REQUEST_AUTH="off")
    process = subprocess.Popen(["target/debug/request"], env=env)
    base = f"http://{addr}/api/v1/"
    try:
        ready.wait(addr)
        with urllib.request.urlopen(base+"providers") as r:
            assert any(v["id"] == "bay-download" for v in json.load(r))
        with urllib.request.urlopen(urllib.request.Request(base+"integrations/REQUEST_QBIT_URL/test",data=b"")) as r:
            check=json.load(r)
            assert check["reachable"] and "Signed in" in check["message"] and "test1" not in str(check)
        assert not sent and len(logins)==1
        for url in ("https://example.com/abc", "https://audiobookbay.lu/not-seen/"):
            req = urllib.request.Request(base+"audiobooks/audiobookbay/select",
                data=json.dumps(dict(url=url, authorized=True)).encode(),
                headers={"Content-Type":"application/json"})
            try:
                urllib.request.urlopen(req)
                raise AssertionError("Unseen listing accepted")
            except urllib.error.HTTPError as exc:
                assert exc.code in (400,409)
        # Insert the selection after provider resolution, without using a live site.
        with sqlite3.connect(root/"request.db") as db:
            for h in [torrent, other]:
                key = "bay:"+hashlib.sha256(h.encode()).hexdigest()
                rid = db.execute("INSERT INTO media_requests(provider,external_id,title) VALUES('audiobookbay',?,'Fixture')",(key,)).lastrowid
                db.execute("INSERT INTO acquisition_jobs(request_id,fingerprint,manual_selection) VALUES(?,?,1)",(rid,"bt:"+h))
        saw_metadata=False
        for _ in range(60):
            with urllib.request.urlopen(base+"queue/jobs") as r:
                wrong, right = json.load(r)
            if right["state"]=="transferring" and right["client_state"]=="metadata":
                saw_metadata=True
                assert right["seed_count"]==0 and right["bytes_total"]==0
            if right["state"]=="completed":
                break
            time.sleep(.5)
        assert saw_metadata
        assert right["item_id"]=="added" and right["bytes_done"]==total, right
        assert "save path" in wrong["error"], wrong
        assert len(sent)==len(scans)==len(list(output.iterdir()))==1
        dest = next(output.iterdir())
        assert [p.read_bytes() for p in sorted(dest.iterdir())] == [(inbox/f"{n}.mp3").read_bytes() for n in (2,10)]
        (inbox/"10.mp3").rename(inbox/"1.mp3")
        with sqlite3.connect(root/"request.db") as db:
            for h in (partial,mixed,stalled):
                rid=db.execute("INSERT INTO media_requests(provider,external_id,title,book_author) VALUES('audiobookbay',?,'Fixture','Author')",("bay:"+hashlib.sha256(h.encode()).hexdigest(),)).lastrowid
                job=db.execute("INSERT INTO acquisition_jobs(request_id,fingerprint,managed,sent,state,command,progress_at,bytes_done) VALUES(?,?,1,1,'transferring',?,unixepoch()-901,50)",(rid,"bt:"+h,"remove" if h==mixed else None)).lastrowid
                if h==partial: control=job
                if h==stalled:
                    db.execute("INSERT INTO book_alternatives VALUES(?,0,?,?,?)",(job,"bt:"+replacement,"https://audiobookbay.lu/fixture","bay:"+hashlib.sha256(replacement.encode()).hexdigest()))
        for cmd in ("pause","resume","remove"):
            req=urllib.request.Request(base+f"queue/jobs/{control}/{cmd}",data=b"{}",headers={"Content-Type":"application/json"})
            with urllib.request.urlopen(req) as r: assert r.status==204
            for _ in range(20):
                time.sleep(.5)
                with urllib.request.urlopen(base+"queue/jobs") as r:
                    jobs=json.load(r)
                current=next((j for j in jobs if j["job_id"]==control),None)
                if current is None or not current["command"]: break
            if cmd!="remove":
                assert current["paused"]==(cmd=="pause") and (partial in stopped)==current["paused"],current
        assert any(j["fallback_from"]==job for j in jobs),jobs
        assert removed=={partial:"true",mixed:"false",stalled:"false"},removed
        assert len(logins)==2
        for _ in range(60):
            with urllib.request.urlopen(base+"queue/jobs") as r:
                rows=json.load(r)
            retry=next(j for j in rows if j["fallback_from"]==job)
            if retry["state"] in ("completed","failed"): break
            time.sleep(.5)
        assert retry["state"]=="completed" and retry["item_id"]=="recovered", retry
        assert sent==[torrent,replacement] and len(scans)==2
        recovered=output/"Author"/"Fixture"
        assert [p.read_bytes() for p in sorted(recovered.iterdir())]==[(inbox/f"{n}.mp3").read_bytes() for n in (1,2)]
        with urllib.request.urlopen(base+f"activity/{retry['job_id']}/history") as r:
            states=[event["state"] for event in reversed(json.load(r))]
        assert states==["requested","queued","verifying","importing","completed"], states
        print("Bay transfer, automatic stall recovery and verified import passed")
    finally:
        process.terminate()
        process.wait()
        fixture.shutdown()
