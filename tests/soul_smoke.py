"""Run after building Request. No external clients or peer connections."""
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

sent, scans, positions = [], [], []

class Fixture(BaseHTTPRequestHandler):
    def log_message(self,*args):
        pass

    def answer(self,value):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(json.dumps(value).encode())

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length",0)))
        if self.path=="/api/libraries/books/scan":
            scans.append(True)
            return self.answer({})
        assert self.headers["X-API-Key"]=="test"
        if self.path=="/api/v0/searches":
            return self.answer(dict(id="abcd"))
        assert self.path=="/api/v0/transfers/downloads/reader"
        assert json.loads(body)==tracks
        sent.append(True)
        self.answer({})

    def do_GET(self):
        if self.path.startswith("/api/libraries/books/items?"):
            return self.answer({"results":[dict(id="added",path=str(p),mediaType="book",
                media=dict(numAudioFiles=2)) for p in output.iterdir() if scans]})
        assert self.headers["X-API-Key"]=="test"
        if self.path=="/api/v0/server":
            return self.answer(dict(isLoggedIn=True))
        if self.path=="/api/v0/searches/abcd":
            return self.answer(dict(isComplete=True))
        if self.path.endswith("/responses"):
            noise = [dict(filename=f"Music\\Album{i}\\Remix.mp3",size=1000) for i in range(70)]
            unsafe = dict(filename="Audiobooks\\..\\escape.m4b",size=5)
            return self.answer([dict(username="reader",hasFreeUploadSlot=True,queueLength=2,
                uploadSpeed=3000,files=noise+[unsafe]+tracks[::-1])])
        if self.path.endswith("/position"):
            positions.append(True)
            return self.answer(4)
        assert self.path=="/api/v0/transfers/downloads/reader"
        if sent and not positions:
            return self.answer(dict(directories=[dict(files=[dict(t,state="Queued, Remotely",
                id="aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",bytesTransferred=0) for t in tracks])]))
        self.answer(dict(directories=[dict(files=[dict(t,state="Completed, Succeeded",
            bytesTransferred=t["size"]) for t in tracks])] if sent else []))

with tempfile.TemporaryDirectory() as directory:
    root=Path(directory).resolve()
    inbox,output,stage,soul=[root/s for s in ("inbox","books","stage","soul")]
    for entry in (inbox,output,stage,soul/"Dracula"):
        entry.mkdir(parents=True)
    tracks=[]
    for n in (2,10):
        path=soul/"Dracula"/f"{n}.mp3"
        subprocess.run(["ffmpeg","-loglevel","error","-f","lavfi","-i",
            f"sine=frequency={n*100}:duration=1",str(path)],check=True)
        tracks.append(dict(filename="Audiobooks\\Dracula\\"+path.name,size=path.stat().st_size))
    fixture=ThreadingHTTPServer(("127.0.0.1",0),Fixture)
    threading.Thread(target=fixture.serve_forever,daemon=True).start()
    upstream=f"http://127.0.0.1:{fixture.server_port}"
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        addr=f"127.0.0.1:{sock.getsockname()[1]}"
    opts=dict(BIND=addr,DATA_DIR=root,ENABLE_LAN_QUEUE="true",ENABLE_ACQUISITION="true",
        ENABLE_SLSKD_DOWNLOADS="true",SLSKD_INBOX=soul,INBOX=inbox,IMPORT_DIR=output,
        STAGING_DIR=stage,SLSKD_URL=upstream,SLSKD_API_KEY="test",ABS_URL=upstream,
        ABS_TOKEN="test",ABS_LIBRARY_ID="books")
    env={k:v for k,v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update({"REQUEST_"+k:str(v) for k,v in opts.items()})
    def api(path,data=None,status=200):
        req=urllib.request.Request(f"http://{addr}/api/v1/"+path,
            data=json.dumps(data).encode() if data else None,headers={"Content-Type":"application/json"})
        try:
            with urllib.request.urlopen(req) as r:
                assert r.status==status
                return json.load(r)
        except urllib.error.HTTPError as e:
            assert e.code==status,e
    process=subprocess.Popen(["target/debug/request"],env=env)
    try:
        time.sleep(.6)
        assert any(e["id"]=="soul-download" for e in api("providers"))
        assert any(e["name"]=="slskd" and e["reachable"] for e in api("engines"))
        folders=api("soulseek?q=Dracula")
        assert len(folders)==71
        top=folders[0]
        assert top["files"]==["2.mp3","10.mp3"] and top["likely"] and top["queue"]==2
        api("soulseek",dict(id="unknown",authorized=True),409)
        api("soulseek",dict(id=top["id"],authorized=False),403)
        body=dict(id=top["id"],authorized=True)
        assert api("soulseek",body)["job_id"]==api("soulseek",body)["job_id"]
        process.terminate()
        process.wait()
        process=subprocess.Popen(["target/debug/request"],env=env)
        queued=False
        for _ in range(45):
            time.sleep(.5)
            job,=api("queue/jobs")
            queued |= job["peer_position"]==4
            if job["state"] in ("completed","failed"):
                break
        assert queued and job["peer_position"] is None and len(positions)==1
        assert job["item_id"]=="added" and job["bytes_done"]==top["bytes"],job
        assert len(sent)==len(scans)==len(list(output.iterdir()))==1
        assert [p.read_bytes() for p in sorted(next(output.iterdir()).iterdir())]==[
            (soul/"Dracula"/name).read_bytes() for name in top["files"]]
        print("Soulseek grouping, confirmation, restart, transfer and verified import passed")
    finally:
        process.terminate()
        process.wait()
        fixture.shutdown()
