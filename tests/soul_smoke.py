"""Run after building Request. No external clients or peer connections."""
import json
import ready
import base64
import urllib.parse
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
deletes=[]
partial=False
backup=False

class Fixture(BaseHTTPRequestHandler):
    def log_message(self,*args):
        pass

    def answer(self,value):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(json.dumps(value).encode())

    def do_DELETE(self):
        assert self.headers["X-API-Key"]=="test"
        if "/incomplete/files/" in self.path:
            name=base64.b64decode(urllib.parse.unquote(self.path.split("/")[-1])).decode()
            assert name=="reader/Audiobooks/Bram Stoker/Dracula/2.mp3",name
            deletes.append("partial")
        else:
            assert self.path in ["/api/v0/transfers/downloads/reader/aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee?remove="+s for s in ("true","false")]
            deletes.append("transfer")
        self.send_response(204)
        self.end_headers()

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length",0)))
        if self.path=="/api/libraries/books/scan":
            scans.append(True)
            return self.answer({})
        assert self.headers["X-API-Key"]=="test"
        if self.path=="/api/v0/searches":
            return self.answer(dict(id="abcd"))
        if self.path=="/api/v0/transfers/downloads/backup":
            return self.answer(dict(directories=[]))
        assert self.path=="/api/v0/transfers/downloads/reader"
        assert json.loads(body)==(tracks[1:] if partial and sent else tracks)
        sent.append(True)
        self.answer({})

    def do_GET(self):
        if self.path.startswith("/api/libraries/books/items?"):
            return self.answer({"results":[dict(id="added",path=str(p),mediaType="book",
                media=dict(numAudioFiles=2)) for p in output.glob("*/*") if scans]})
        assert self.headers["X-API-Key"]=="test"
        if self.path=="/api/v0/server":
            if self.server.status_code!=200:
                self.send_error(self.server.status_code,"private response")
                return
            return self.answer(dict(isLoggedIn=True))
        if self.path=="/api/v0/searches/abcd":
            return self.answer(dict(isComplete=True))
        if self.path.endswith("/responses"):
            noise = [dict(filename=f"Music\\Album{i}\\Remix.mp3",size=1000) for i in range(70)]
            unsafe = dict(filename="Audiobooks\\..\\escape.m4b",size=5)
            return self.answer([dict(username="reader",hasFreeUploadSlot=True,queueLength=2,
                uploadSpeed=3000,files=noise+[unsafe]+tracks[::-1])]+([dict(username="backup",files=tracks)] if backup else []))
        if self.path.endswith("/position"):
            positions.append(True)
            return self.answer(4)
        if self.path=="/api/v0/transfers/downloads/backup":
            return self.answer(dict(directories=[]))
        assert self.path=="/api/v0/transfers/downloads/reader"
        if sent and partial:
            return self.answer(dict(directories=[dict(files=[
                dict(tracks[0],state="Completed, Succeeded",bytesTransferred=tracks[0]["size"]),
                dict(tracks[1],state="InProgress",bytesTransferred=10,id="aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee")])]))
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
    for n in (1,2):
        path=soul/"Dracula"/f"{n}.mp3"
        subprocess.run(["ffmpeg","-loglevel","error","-f","lavfi","-i",
            f"sine=frequency={n*100}:duration=1",str(path)],check=True)
        tracks.append(dict(filename="Audiobooks\\Bram Stoker\\Dracula\\"+path.name,size=path.stat().st_size))
    fixture=ThreadingHTTPServer(("127.0.0.1",0),Fixture)
    threading.Thread(target=fixture.serve_forever,daemon=True).start()
    upstream=f"http://127.0.0.1:{fixture.server_port}"
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        addr=f"127.0.0.1:{sock.getsockname()[1]}"
    opts=dict(BIND=addr,DATA_DIR=root,ENABLE_LAN_QUEUE="true",ENABLE_ACQUISITION="true",ENABLE_LIBRIVOX="false",
        ENABLE_SLSKD_DOWNLOADS="true",SLSKD_INBOX=soul,INBOX=inbox,IMPORT_DIR=output,
        STAGING_DIR=stage,SLSKD_URL=upstream,SLSKD_API_KEY="test",ABS_URL=upstream,
        ENABLE_SOURCE_FALLBACK="true",ABS_TOKEN="test",ABS_LIBRARY_ID="books")
    env={k:v for k,v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update({"REQUEST_"+k:str(v) for k,v in opts.items()}, REQUEST_AUTH="off")
    def api(path,data=None,status=200):
        req=urllib.request.Request(f"http://{addr}/api/v1/"+path,
            data=json.dumps(data).encode() if data is not None else None,headers={"Content-Type":"application/json"})
        try:
            with urllib.request.urlopen(req) as r:
                assert r.status==status
                return None if status==204 else json.load(r)
        except urllib.error.HTTPError as e:
            assert e.code==status,e
    process=subprocess.Popen(["target/debug/request"],env=env)
    try:
        ready.wait(addr)
        assert any(e["id"]=="soul-download" for e in api("providers"))
        for code,hint in [(401,"SLSKD_API_KEY"),(403,"permissions"),(404,"base URL"),(502,"proxy logs")]:
            fixture.status_code=code
            result=next(e for e in api("engines") if e["name"]=="slskd")
            assert not result["reachable"] and f"HTTP {code}" in result["message"] and hint in result["message"],result
            assert "private response" not in result["message"]
        fixture.status_code=200
        assert any(e["name"]=="slskd" and e["reachable"] for e in api("engines"))
        folders=api("soulseek?q=Dracula")
        assert len(folders)==71
        top=folders[0]
        assert top["files"]==["1.mp3","2.mp3"] and top["likely"] and top["queue"]==2
        api("soulseek",dict(id="unknown",authorized=True),409)
        api("soulseek",dict(id=top["id"],authorized=False),403)
        request=dict(title="Dracula",author="Bram Stoker",authorized=True,soul=True,bay=False)
        api("books/download",dict(request,author="Unknown"),404)
        row=api("books/download",request)
        assert row["book_author"]=="Bram Stoker"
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
        assert [p.read_bytes() for p in sorted((output/"Bram Stoker"/"Dracula").iterdir())]==[
            (soul/"Dracula"/name).read_bytes() for name in top["files"]]
        api(f"queue/jobs/{job['job_id']}/remove",{},204)
        assert not api("queue/jobs") and (output/"Bram Stoker"/"Dracula"/"0001.mp3").exists()
        partial=True
        sent.clear()
        scans.clear()
        # Exercise cancellation in a fresh fixture directory without a matching library item.
        (output/"Bram Stoker").rename(root/"verified")
        import sqlite3
        with sqlite3.connect(root/"request.db") as db:
            db.execute("UPDATE acquisition_jobs SET state='cancelled' WHERE removed=1")
        second=api("books/download",request)
        for command in ("pause","resume","restart","remove"):
            for _ in range(32):
                time.sleep(.5)
                row,=api("queue/jobs")
                if row["state"]=="transferring" and not row["command"]:
                    break
            assert row["state"]=="transferring",row
            assert row["paused"]==(command=="resume"),row
            api(f"queue/jobs/{second['job_id']}/{command}",{},204)
        for _ in range(15):
            time.sleep(.5)
            if not api("queue/jobs"):
                break
        assert not api("queue/jobs")
        assert deletes==["transfer"]*4+["partial"],deletes
        assert len(sent)==3
        backup=True
        sent.clear()
        third=api("books/download",request)
        for _ in range(30):
            time.sleep(.5)
            row,=api("queue/jobs")
            if row["state"]=="transferring": break
        with sqlite3.connect(root/"request.db") as db:
            db.execute("UPDATE acquisition_jobs SET progress_at=unixepoch()-901 WHERE id=?",(third["job_id"],))
        for _ in range(20):
            time.sleep(.5)
            jobs=api("queue/jobs")
            if any(j["fallback_from"]==third["job_id"] for j in jobs): break
        assert any(j["fallback_from"]==third["job_id"] for j in jobs),jobs
        print("Soulseek grouping, confirmation, restart, transfer and verified import passed")
    finally:
        process.terminate()
        process.wait()
        fixture.shutdown()
