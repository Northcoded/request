"""Run after cargo build. Outages, slow scans, deletions, missing folders and shutdown.

Loopback fixtures and generated audio only. Takes about two minutes because it
waits out the old 38 second failure window.
"""
import hashlib
import json
import os
import ready
import shutil
import signal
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

save = "/data/request-audio"
down = set()
indexed = False
done, added, scans = set(), [], []
OUTAGE, SLOW, BUSY, HUGE = "a" * 40, "b" * 40, "c" * 40, "d" * 40


class Fixture(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def answer(self, value, code=200, cookie=False):
        self.send_response(code)
        if cookie:
            self.send_header("Set-Cookie", "SID=test; HttpOnly")
        self.end_headers()
        self.wfile.write(value if isinstance(value, bytes) else json.dumps(value).encode())

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if self.path.startswith("/api/v2/"):
            if "qbit" in down:
                return self.answer(b"", 502)
            if self.path.endswith("/add"):
                added.extend(h for h in (OUTAGE, SLOW, BUSY, HUGE) if h.encode() in body)
            return self.answer(b"Ok.", cookie=self.path.endswith("/login"))
        assert self.path == "/api/libraries/books/scan"
        scans.append(time.time())
        self.answer({})

    def do_GET(self):
        if self.path.startswith("/api/v2/") and "qbit" in down:
            return self.answer(b"", 502)
        if "/torrents/info" in self.path:
            h = self.path.split("=")[1]
            if h not in added:
                return self.answer([])
            full = h in done
            size = files[h].stat().st_size
            return self.answer([dict(hash=h, size=size, state="uploading" if full else "downloading",
                                     progress=1 if full else .5, amount_left=0 if full else size // 2,
                                     save_path=save)])
        if "/torrents/files" in self.path:
            part = files[self.path.split("=")[1]]
            return self.answer([dict(name=part.name, size=part.stat().st_size, progress=1, priority=1)])
        books = {"-".join(p.relative_to(output).parts): p for p in output.glob("*/*")}
        if self.path.startswith("/api/libraries/books/items?"):
            return self.answer({"results": [
                dict(id=k, path=str(p), mediaType="book",
                     media=dict(numAudioFiles=1, metadata=dict(title=p.name, authorName=p.parent.name)))
                for k, p in books.items()] if indexed else []})
        if self.path.startswith("/api/items/"):
            return self.answer({}, 200 if self.path.split("/")[-1] in books else 404)
        self.answer({}, 404)


def call(path, data=None):
    body = None if data is None else json.dumps(data).encode()
    request = urllib.request.Request(base + path, data=body, headers={"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(request, timeout=10) as r:
            raw = r.read()
            return r.status, json.loads(raw) if raw else None
    except urllib.error.HTTPError as e:
        return e.code, None


def rows():
    return call("queue/jobs")[1]


def job(n):
    return next(j for j in rows() if j["job_id"] == n)


def until(check, seconds=40):
    end = time.time() + seconds
    while time.time() < end:
        if found := check():
            return found
        time.sleep(.3)
    raise AssertionError("Timed out: " + json.dumps(rows()))


def reaches(n, state, seconds=40):
    return until(lambda: (j := job(n))["state"] == state and j, seconds)


def insert(h, title):
    with sqlite3.connect(root / "request.db", timeout=10) as db:
        rid = db.execute("INSERT INTO media_requests(provider,external_id,title,book_author) VALUES('audiobookbay',?,?,'Author')",
                         ("bay:" + hashlib.sha256(h.encode()).hexdigest(), title)).lastrowid
        return db.execute("INSERT INTO acquisition_jobs(request_id,fingerprint,manual_selection) VALUES(?,?,1)",
                          (rid, "bt:" + h)).lastrowid


with tempfile.TemporaryDirectory() as directory:
    root = Path(directory).resolve()
    inbox, output, staging = [root / n for n in ["inbox", "books", "stage"]]
    for entry in (output, staging):
        entry.mkdir()
    audio = root / "1.mp3"
    subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i", "sine=duration=1", str(audio)], check=True)
    files = {h: audio for h in (OUTAGE, SLOW, BUSY)}
    fixture = ThreadingHTTPServer(("127.0.0.1", 0), Fixture)
    threading.Thread(target=fixture.serve_forever, daemon=True).start()
    upstream = f"http://127.0.0.1:{fixture.server_port}"
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        addr = f"127.0.0.1:{sock.getsockname()[1]}"
    opts = dict(BIND=addr, DATA_DIR=root, ENABLE_LAN_QUEUE="true", ENABLE_ACQUISITION="true", ENABLE_LIBRIVOX="false",
                ENABLE_AUDIOBOOKBAY_SEARCH="true", ENABLE_BAY_DOWNLOADS="true", INBOX=inbox,
                IMPORT_DIR=output, STAGING_DIR=staging, QBIT_URL=upstream, QBIT_SAVE_PATH=save,
                QBIT_USERNAME="test", QBIT_PASSWORD="test", ABS_URL=upstream, ABS_TOKEN="private-token",
                ABS_LIBRARY_ID="books")
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update({"REQUEST_" + k: str(v) for k, v in opts.items()}, REQUEST_AUTH="off")
    process = subprocess.Popen(["target/debug/request"], env=env)
    base = f"http://{addr}/api/v1/"
    try:
        # A missing folder turns downloads off and nothing else. It heals alone.
        ready.wait(addr)
        assert process.poll() is None
        snapshot = call("queue")[1]
        assert "REQUEST_INBOX" in snapshot["problem"] and str(root) not in snapshot["problem"], snapshot
        bay = lambda: any(p["id"] == "bay-download" for p in call("providers")[1])
        assert not bay() and call("bookmarks")[0] == 200
        inbox.mkdir()
        shutil.copy(audio, inbox / "1.mp3")
        until(lambda: "problem" not in call("queue")[1], 45)
        assert bay()

        # qBittorrent and the library index both stay away past the old limit.
        one = insert(OUTAGE, "Outage")
        reaches(one, "transferring")
        done.add(SLOW)
        two = insert(SLOW, "Slow scan")
        reaches(two, "importing")
        down.add("qbit")
        time.sleep(50)
        assert job(one)["state"] == "transferring" and job(one)["error"], job(one)
        assert job(two)["state"] == "importing" and job(two)["error"], job(two)
        assert len(scans) == 1, scans
        down.clear()
        done.add(OUTAGE)
        indexed = True
        first = reaches(one, "completed", 70)
        assert reaches(two, "completed", 70)["error"] is None and added.count(OUTAGE) == 1

        # A finished book blocks a copy until the library confirms it is gone.
        assert call(f"activity/{one}/retry", {})[0] == 409
        shutil.rmtree(output / "Author" / "Outage")
        assert call(f"activity/{one}/retry", {})[0] == 204
        again = until(lambda: next((j for j in rows() if j["title"] == "Outage" and j["job_id"] != one
                                    and j["state"] == "completed"), None))
        assert again["attempt"] == 1 and (output / "Author" / "Outage").is_dir()
        assert not any(j["job_id"] == one for j in rows())

        # A long check must not hold up commands for another download. A real
        # large file, mostly empty space on disk, keeps the checksum busy.
        three = insert(BUSY, "Busy")
        reaches(three, "transferring")
        files[HUGE] = inbox / "2.mp3"
        shutil.copy(audio, files[HUGE])
        os.truncate(files[HUGE], 3_000_000_000)
        done.add(HUGE)
        four = insert(HUGE, "Huge")
        reaches(four, "verifying")
        time.sleep(3)
        assert call(f"queue/jobs/{three}/pause", {})[0] == 204
        until(lambda: job(three)["paused"], 8)
        assert job(four)["state"] == "verifying", job(four)

        # Stop promptly during that check, then finish it after a restart.
        started = time.time()
        process.send_signal(signal.SIGTERM)
        assert process.wait(timeout=9) == 0
        print("Stopped in %.1f seconds during a file check" % (time.time() - started))
        assert not (output / "Author" / "Huge").exists()
        with sqlite3.connect(root / "request.db", timeout=10) as db:
            assert db.execute("SELECT state FROM acquisition_jobs WHERE id=?", (four,)).fetchone() == ("verifying",)
        os.truncate(files[HUGE], audio.stat().st_size)
        process = subprocess.Popen(["target/debug/request"], env=env)
        time.sleep(1)
        reaches(four, "completed")
        assert not list(staging.iterdir())
        print("Outage, slow scan, deletion, missing folder, parallel check and shutdown passed")
    finally:
        process.kill()
        process.wait()
        fixture.shutdown()
