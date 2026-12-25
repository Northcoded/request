"""Audiobooks through TorBox: submit once, resume copying, import only audio, clean up. Loopback only."""
import hashlib
import json
import os
import re
import socket
import sqlite3
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit
from urllib.request import Request, urlopen

GOOD, MINE, DEAD, SPARE, LOST, HOLD, TRICK, INDEXED = [c * 40 for c in "abcdef12"]
added, removed, ranges, scans = [], [], [], []
broken = threading.Event()
state = {}


class Fake(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def answer(self, value, code=200, **headers):
        body = value if isinstance(value, bytes) else json.dumps(value).encode()
        self.send_response(code)
        for k, v in headers.items():
            self.send_header(k.replace("_", "-"), v)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def ok(self, data):
        self.answer(dict(success=True, data=data))

    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if self.path.endswith("/scan"):
            scans.append(1)
            return self.answer({})
        if self.path == "/api/v0/searches":
            words = json.loads(raw)["searchText"]
            return self.answer(dict(id="ab" if "sea" in words else "cd"))
        if self.path.startswith("/api/v0/"):
            return self.answer({})
        assert self.headers["Authorization"] == "Bearer torbox-key"
        if self.path.endswith("/controltorrent"):
            body = json.loads(raw)
            assert body["operation"] == "delete"
            removed.append(body["torrent_id"])
            state.pop(body["torrent_id"], None)
            return self.ok(None)
        if self.path.endswith("/createusenetdownload"):
            assert b"</nzb>" in raw and b"Moon Story" in raw
            state[500] = dict(hash=GOOD, polls=0, usenet=True)
            return self.ok(dict(usenetdownload_id=500, hash="0" * 32))
        assert self.path.endswith("/createtorrent")
        assert b'name="add_only_if_cached"\r\n\r\nfalse' in raw and b'name="seed"\r\n\r\n3' in raw
        found = re.search(rb"btih:([0-9a-f]{40})", raw).group(1).decode()
        added.append(found)
        n = 10 + len(added)
        state[n] = dict(hash=found, polls=0)
        if found == LOST:
            # Accepted, but the answer never arrives.
            return self.answer(b"oops", 502)
        self.ok(dict(torrent_id=n))

    def item(self, n):
        s = state[n]
        s["polls"] += 1
        files = [dict(id=1, name="Book/2.mp3", size=len(audio["10"])), dict(id=2, name="Book/1.mp3", size=len(audio["2"])),
                 dict(id=3, name="Book/setup.exe", size=5), dict(id=4, name="Book/cover.jpg", size=5)]
        if s["hash"] == TRICK:
            files = [dict(id=3, name="Book/setup.exe", size=5), dict(id=5, name="Book/audio.zip", size=9)]
        if s["hash"] == DEAD:
            return dict(id=n, hash=DEAD, size=900, progress=.1, download_state="failed (dead)", download_present=False, files=[])
        ready = s["polls"] > 2 and s["hash"] != HOLD
        return dict(id=n, hash=s["hash"], size=1000, progress=1 if ready else .4, seeds=3, download_speed=50,
                    download_state="cached" if ready else "downloading", download_present=ready, files=files if ready else [])

    def do_GET(self):
        url, q = urlsplit(self.path), {k: v[0] for k, v in parse_qs(urlsplit(self.path).query).items()}
        if url.path == "/api/feed/audiobooks/":
            wanted = "Old Story" if q.get("title") == "^Old Story" or q.get("id") == "77" else None
            return self.answer(dict(books=[dict(id="77", title=wanted, language="English", num_sections="2", authors=[dict(first_name="Ann", last_name="Writer")], sections=[
                dict(section_number=str(n), listen_url="https://archive.org/download/old_story/%d_64kb.mp3" % n, readers=[dict(reader_id="1")]) for n in (1, 2)])]) if wanted
                else dict(error="Audiobooks could not be found"), 200 if wanted else 404)
        if url.path == "/metadata/old_story/files":
            return self.answer(dict(result=[dict(name="%s_64kb.mp3" % n, size=str(len(d)), sha1=hashlib.sha1(d).hexdigest()) for n, d in zip("12", audio.values())]))
        if url.path.startswith("/download/old_story/"):
            return self.answer(audio["10" if "/1_" in url.path else "2"])
        if url.path == "/api/libraries/books/items":
            rows = [dict(id="item-" + p.name, path=str(p), mediaType="book", media=dict(numAudioFiles=2, metadata=dict(title=p.name)))
                    for p in output.glob("*/*") if p.is_dir()] if scans else []
            return self.answer(dict(results=rows))
        if url.path == "/api/v1/indexer":
            return self.answer([dict(id=n, name="Books %d" % n, enable=True, protocol="usenet" if n == 3 else "torrent", supportsSearch=True) for n in (1, 2, 3)])
        if url.path == "/api/v1/indexerstatus":
            return self.answer([])
        if url.path == "/api/v1/search":
            assert q["indexerIds"] in ("1", "3") and q["categories"] == "3030", "Only approved indexers"
            if q["indexerIds"] == "3":
                return self.answer([dict(indexerId=3, protocol="usenet", title="Ann Writer - Moon Story M4B", size=5 * 10**8, grabs=4,
                                         downloadUrl=host + "/3/download?apikey=p&link=moon&file=F")] if "moon" in q["query"] else [])
            return self.answer([dict(indexerId=1, protocol="torrent", title=t, size=5 * 10**8, seeders=n, infoHash=x) for t, n, x in (
                ("Ann Writer - Sea Story m4b.exe", 999, "3" * 40), ("Ann Writer - Sea Story Two", 900, "4" * 40),
                ("Ann Writer - Sea Story M4B", 5, INDEXED))])
        if url.path == "/3/download":
            return self.answer(b'<nzb><file subject="x"><segments><segment bytes="9000000" number="1">a@b</segment></segments></file></nzb>')
        if url.path.startswith("/api/v0/searches/"):
            if not url.path.endswith("/responses"):
                return self.answer(dict(isComplete=True))
            title = "Sea Story" if "/ab/" in url.path else "Hill Story"
            return self.answer([dict(username="reader", hasFreeUploadSlot=True, queueLength=0, uploadSpeed=9, files=[
                dict(filename="Audiobooks\\Ann Writer\\%s\\%d.mp3" % (title, n), size=900) for n in (1, 2)])])
        if url.path.startswith("/api/v0/"):
            return self.answer(dict(directories=[]))
        if url.path.endswith("/checkcached"):
            return self.ok([])
        if url.path.startswith("/cdn/"):
            assert "Authorization" not in self.headers and "torbox-key" not in self.path
            _, _, n, f = url.path.split("/")
            assert f in ("1", "2"), "Only audio may be copied"
            data = audio["10" if f == "1" else "2"]
            start = int(re.fullmatch(r"bytes=(\d+)-", self.headers["Range"]).group(1))
            ranges.append((int(n), f, start))
            if broken.is_set():
                # Drops the connection halfway through the first file.
                self.send_response(206)
                self.send_header("Content-Range", "bytes %d-%d/%d" % (start, len(data) - 1, len(data)))
                self.send_header("Content-Length", str(len(data) - start))
                self.end_headers()
                self.wfile.write(data[start:start + 3000])
                broken.clear()
                self.close_connection = True
                return
            return self.answer(data[start:], 206, Content_Range="bytes %d-%d/%d" % (start, len(data) - 1, len(data)))
        if url.path.endswith("/requestdl"):
            assert q["token"] == "torbox-key"
            service = "usenet_id" if "/usenet/" in url.path else "torrent_id"
            return self.answer(dict(success=True, data="%s/moved/%s/%s" % (host, q[service], q["file_id"])))
        if url.path.startswith("/moved/"):
            return self.answer(b"", 302, Location=url.path.replace("/moved/", "/cdn/"))
        assert url.path.endswith("/mylist") and self.headers["Authorization"] == "Bearer torbox-key", url.path
        if "id" in q:
            n = int(q["id"])
            assert ("/usenet/" in url.path) == bool(state.get(n, {}).get("usenet"))
            return self.ok(self.item(n)) if n in state else self.answer(dict(success=False), 404)
        self.ok([dict(id=n, hash=s["hash"]) for n, s in state.items()] if q["offset"] == "0" else [])


with tempfile.TemporaryDirectory() as directory:
    root = Path(directory).resolve()
    inbox, output, staging = [root / n for n in ("inbox", "books", "stage")]
    soul = root / "soul"
    for entry in (inbox, output, staging, soul):
        entry.mkdir()
    audio = {}
    for n in ("10", "2"):
        path = root / (n + ".mp3")
        subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i", "sine=frequency=%s00:duration=2" % n, str(path)], check=True)
        audio[n] = path.read_bytes()
    server = ThreadingHTTPServer(("127.0.0.1", 0), Fake)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    host = "http://127.0.0.1:%d" % server.server_port
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    # No qBittorrent settings at all.
    opts = dict(BIND=address, DATA_DIR=root, AUTH="off", ENABLE_LAN_QUEUE="true", ENABLE_ACQUISITION="true",
                ENABLE_SOURCE_FALLBACK="true", ENABLE_AUDIOBOOKBAY_SEARCH="true", ENABLE_BAY_DOWNLOADS="true",
                ENABLE_TORBOX="true", ENABLE_TORBOX_AUDIOBOOKS="true", TORBOX_API_URL=host + "/", TORBOX_API_KEY="torbox-key",
                INBOX=inbox, IMPORT_DIR=output, STAGING_DIR=staging, ABS_URL=host, ABS_TOKEN="test", ABS_LIBRARY_ID="books")
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    opts.update(LIBRIVOX_URL=host, ARCHIVE_URL=host, PROWLARR_URL=host, PROWLARR_API_KEY="p", AUDIOBOOK_INDEXERS="1,3", ENABLE_TORBOX_USENET="true", SLSKD_URL=host, SLSKD_API_KEY="s",
                ENABLE_SLSKD_DOWNLOADS="true", SLSKD_INBOX=soul)
    env.update({"REQUEST_" + k: str(v) for k, v in opts.items()})
    # AudiobookBay has a fixed address. A dead proxy keeps this test off the live site.
    for name in ("ALL_PROXY", "all_proxy", "HTTP_PROXY", "http_proxy", "NO_PROXY", "no_proxy"):
        env.pop(name, None)
    env["HTTPS_PROXY"] = env["https_proxy"] = "http://127.0.0.1:9"
    log = open(root / "log", "w")
    base = "http://" + address + "/api/v1/"

    def launch():
        p = subprocess.Popen(["target/debug/request"], env=env, stdout=log, stderr=log)
        for _ in range(100):
            try:
                urlopen("http://" + address + "/readyz", timeout=2)
                return p
            except OSError:
                time.sleep(.1)
        raise RuntimeError("Request did not start")

    def key(h):
        return "bay:" + hashlib.sha256(h.encode()).hexdigest()

    def book(h, title, spare=None):
        with sqlite3.connect(root / "request.db", timeout=10) as db:
            rid = db.execute("INSERT INTO media_requests(provider,external_id,title,book_author) VALUES('audiobookbay',?,?,'Author')", (key(h), title)).lastrowid
            job = db.execute("INSERT INTO acquisition_jobs(request_id,fingerprint,manual_selection,one_click) VALUES(?,?,1,1)", (rid, "bt:" + h)).lastrowid
            if spare:
                db.execute("INSERT INTO book_alternatives VALUES(?,0,?,NULL,?)", (job, "bt:" + spare, key(spare)))
        return job

    def jobs():
        with urlopen(base + "queue/jobs", timeout=9) as r:
            return json.load(r)

    def wait(test, limit=50):
        for _ in range(limit * 2):
            rows = jobs()
            row = next((r for r in rows if test(r)), None)
            if row:
                return row
            time.sleep(.5)
        raise AssertionError(json.dumps(rows, indent=1) + (root / "log").read_text())

    def command(job, name):
        with urlopen(Request(base + "queue/jobs/%d/%s" % (job, name), data=b"{}", headers={"Content-Type": "application/json"}), timeout=9) as r:
            assert r.status == 204

    app = launch()
    try:
        with urlopen(base + "providers") as r:
            ids = {p["id"] for p in json.load(r)}
        assert {"bay-download", "bay-torbox"} <= ids

        # A dropped connection resumes from the bytes on disk. Only audio is copied and imported.
        broken.set()
        job = book(GOOD, "Good Book")
        done = wait(lambda r: r["job_id"] == job and r["state"] in ("completed", "failed"))
        assert done["state"] == "completed" and done["source"] == "TorBox" and done["item_id"] == "item-Good Book", done
        final = output / "Author" / "Good Book"
        assert [p.name for p in sorted(final.iterdir())] == ["0001.mp3", "0002.mp3"]
        assert [p.read_bytes() for p in sorted(final.iterdir())] == [audio["2"], audio["10"]]
        assert added == [GOOD] and any(start > 0 for _, _, start in ranges), ranges
        assert not list(staging.iterdir()) and not list(inbox.iterdir())

        # An item the person already had is used, never added again or deleted.
        state[5] = dict(hash=MINE, polls=9)
        job = book(MINE, "My Book")
        assert wait(lambda r: r["job_id"] == job and r["state"] in ("completed", "failed"))["state"] == "completed"
        assert MINE not in added and not removed

        # A dead torrent moves to the saved backup, and the dead one is cleaned up.
        job = book(DEAD, "Dead Book", SPARE)
        retry = wait(lambda r: r["fallback_from"] == job and r["state"] in ("completed", "failed"))
        assert retry["state"] == "completed" and added.count(DEAD) == added.count(SPARE) == 1, retry
        assert len(removed) == 1

        # A lost answer is looked up. The torrent is never sent twice.
        job = book(LOST, "Lost Book")
        assert wait(lambda r: r["job_id"] == job and r["state"] in ("completed", "failed"))["state"] == "completed"
        assert added.count(LOST) == 1

        # No audio means no import, and nothing is fetched.
        before = len(ranges)
        job = book(TRICK, "Trick Book")
        row = wait(lambda r: r["job_id"] == job and r["state"] == "failed")
        assert "No supported audio" in row["error"] and len(ranges) == before
        assert not (output / "Author" / "Trick Book").exists()
        with urlopen(base + "activity/%d/history" % job) as r:
            assert "verifying" not in [e["state"] for e in json.load(r)]

        # Pause, restart Request, resume, then remove only what Request added.
        job = book(HOLD, "Held Book")
        row = wait(lambda r: r["job_id"] == job and r["state"] == "transferring" and r["client_state"] == "cloud")
        assert row["bytes_done"] == 400 and row["bytes_total"] == 1000 and row["seed_count"] == 3
        command(job, "pause")
        wait(lambda r: r["job_id"] == job and r["paused"] and not r["command"])
        app.terminate()
        app.wait(timeout=12)
        app = launch()
        assert wait(lambda r: r["job_id"] == job)["paused"]
        command(job, "resume")
        wait(lambda r: r["job_id"] == job and not r["paused"] and not r["command"])
        assert added.count(HOLD) == 1
        command(job, "remove")
        for _ in range(40):
            if len(removed) == 2:
                break
            time.sleep(.5)
        assert len(removed) == 2 and 5 not in removed and 5 in state

        # One click: AudiobookBay is down, so an approved indexer supplies the torrent and Soulseek the backup.
        def click(title):
            body = json.dumps(dict(title=title, author="Ann Writer", authorized=True, soul=True, bay=True)).encode()
            with urlopen(Request(base + "books/download", data=body, headers={"Content-Type": "application/json"}), timeout=90) as r:
                return json.load(r)
        row = click("Sea Story")
        assert row["external_id"] == key(INDEXED), row
        for _ in range(60):
            with sqlite3.connect(root / "request.db", timeout=10) as db:
                spare = db.execute("SELECT priority,transfer_key FROM book_alternatives WHERE job_id=?", (row["job_id"],)).fetchall()
            if spare:
                break
            time.sleep(.5)
        assert len(spare) == 1 and spare[0][0] == 1 and spare[0][1].startswith("soul:"), spare
        assert wait(lambda r: r["job_id"] == row["job_id"] and r["state"] in ("completed", "failed"))["source"] == "TorBox"
        # Only a Usenet post matches. It takes the same road into the library.
        row = click("Moon Story")
        done = wait(lambda r: r["job_id"] == row["job_id"] and r["state"] in ("completed", "failed"))
        assert done["state"] == "completed" and done["source"] == "TorBox" and state[500]["polls"], done
        assert len(list((output / "Ann Writer" / "Moon Story").iterdir())) == 2
        # Nothing matches on Prowlarr, so Soulseek takes it.
        assert click("Hill Story")["external_id"].startswith("soul:")
        # Nobody has it but LibriVox's volunteers.
        row = click("Old Story")
        assert row["provider"] == "librivox" and row["external_id"] == "77", row
        done = wait(lambda r: r["job_id"] == row["job_id"] and r["state"] in ("completed", "failed"))
        assert done["state"] == "completed" and done["source"] == "LibriVox", done
        assert [p.read_bytes() for p in sorted((output / "Ann Writer" / "Old Story").iterdir())] == list(audio.values())
        log.flush()
        assert "torbox-key" not in (root / "log").read_text() and "/cdn/" not in (root / "log").read_text()
        print("TorBox audiobooks passed: resume, audio only, own items, backup, lost answer, pause, restart, remove, source order")
    finally:
        app.terminate()
        app.wait(timeout=12)
        server.shutdown()
