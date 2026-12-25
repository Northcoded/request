"""Free recordings from LibriVox: copied from archive.org in order, resumed, checked and imported. Loopback only.
Requires ffmpeg and ffprobe. The page is checked too, so it needs both builds and playwright."""
import hashlib
import json
import os
import re
import socket
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import parse_qs, unquote, urlsplit
from urllib.request import Request, urlopen

from playwright.sync_api import sync_playwright

asked, ranges, scans = [], [], []
broken, slow, quiet = threading.Event(), threading.Event(), threading.Event()
damaged, missing = set(), set()


def recording(number, title, author, sections=2, voices=1, **more):
    item = "book_%d_librivox" % number
    return dict(id=str(number), title=title, language="English", num_sections=str(sections), totaltime="1:00:00", copyright_year="1895",
                description="<p>A story.</p>", authors=[dict(id="1", first_name=author.rsplit(" ", 1)[0], last_name=author.rsplit(" ", 1)[1])],
                url_iarchive="https://www.archive.org/details/" + item, genres=[],
                sections=[dict(section_number=str(n), title="Chapter %d" % n, listen_url="https://www.archive.org/download/%s/part_%02d_64kb.mp3" % (item, n),
                               readers=[dict(reader_id=str(n % voices), display_name="Reader %d" % (n % voices))]) for n in range(sections, 0, -1)], **more)


BOOKS = [recording(817, "Time Machine", "H. G. Wells", voices=2), recording(900, "Time Machine (version 2)", "H. G. Wells"),
         recording(901, "Time Machine (version 3 dramatic reading)", "H. G. Wells"), recording(902, "Time Machine, Part 1", "H. G. Wells"),
         recording(5, "Damaged Book", "Ann Writer"), recording(6, "Missing Book", "Ann Writer"), recording(7, "Paused Book", "Ann Writer", 3),
         recording(8, "Small Book", "Ann Writer")]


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

    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if self.path.endswith("/scan"):
            scans.append(1)
        self.answer({})

    def do_GET(self):
        url, q = urlsplit(self.path), {k: v[0] for k, v in parse_qs(urlsplit(self.path).query).items()}
        if url.path == "/api/libraries/books/items":
            rows = [dict(id="item-" + re.sub(r"\W", "-", p.name), path=str(p), mediaType="book", media=dict(numAudioFiles=2, metadata=dict(title=p.name, authorName=p.parent.name)))
                    for p in output.glob("*/*") if p.is_dir()] if scans else []
            return self.answer(dict(results=rows))
        if url.path == "/api/feed/audiobooks/":
            asked.append(q)
            if quiet.is_set():
                return self.answer(b"", 503)
            assert q["format"] == "json" and q["extended"] == "1" and "github.com" in self.headers["User-Agent"]
            if "id" in q:
                found = [b for b in BOOKS if b["id"] == q["id"]]
            else:
                start = q["title"].lower()
                found = [b for b in BOOKS if (b["title"].lower().startswith(start[1:]) if start[0] == "^" else start in b["title"].lower())]
            return self.answer(dict(books=found)) if found else self.answer(dict(error="Audiobooks could not be found"), 404)
        if url.path.startswith("/metadata/"):
            item = url.path.split("/")[2]
            return self.answer(dict(result=[f for f in listing(item) if f["name"] not in missing]))
        if url.path.startswith("/download/"):
            # The archive hands every file over to a storage server.
            return self.answer(b"", 302, Location=host + "/7/items/" + url.path[len("/download/"):])
        if url.path.startswith("/api/"):
            # Audiobookshelf still has every book it was given.
            return self.answer({}, 200 if url.path.startswith("/api/items/") else 404)
        assert url.path.startswith("/7/items/"), url.path
        item, name = unquote(url.path).split("/")[3:]
        data = audio(item, name)
        start = int(re.fullmatch(r"bytes=(\d+)-", self.headers["Range"]).group(1))
        ranges.append((item, name, start))
        if name in damaged:
            data = b"x" * len(data)
        if slow.is_set() and name == "part_02.mp3":
            self.send_response(206)
            self.send_header("Content-Range", "bytes %d-%d/%d" % (start, len(data) - 1, len(data)))
            self.send_header("Content-Length", str(len(data) - start))
            self.end_headers()
            for n in range(start, len(data), 500):
                if not slow.is_set():
                    break
                self.wfile.write(data[n:n + 500])
                time.sleep(.4)
            self.close_connection = True
            return
        if broken.is_set():
            self.send_response(206)
            self.send_header("Content-Range", "bytes %d-%d/%d" % (start, len(data) - 1, len(data)))
            self.send_header("Content-Length", str(len(data) - start))
            self.end_headers()
            self.wfile.write(data[start:start + 3000])
            broken.clear()
            self.close_connection = True
            return
        self.answer(data[start:], 206, Content_Range="bytes %d-%d/%d" % (start, len(data) - 1, len(data)))


def audio(item, name):
    """Every section sounds different, and the smaller copies differ from the uploads."""
    n = int(re.match(r"part_(\d+)", name).group(1))
    return clips[(n, "64kb" in name)]


def listing(item):
    rows = [dict(name="cover.jpg", size="9", sha1="b" * 40, format="JPEG"), dict(name="book.m4b", size="99", sha1="c" * 40, format="Audiobook")]
    for n in (1, 2, 3):
        whole, small = "part_%02d.mp3" % n, "part_%02d_64kb.mp3" % n
        for name in (whole, small):
            data = audio(item, name)
            rows.append(dict(name=name, size=str(len(data)), sha1=hashlib.sha1(data).hexdigest(), **(dict(original=whole) if name == small else {})))
    # This one was only ever uploaded in the small size.
    return [r for r in rows if not (item == "book_8_librivox" and r["name"].endswith(("1.mp3", "2.mp3", "3.mp3")))]


with tempfile.TemporaryDirectory() as directory:
    root = Path(directory).resolve()
    inbox, output, staging = [root / n for n in ("inbox", "books", "stage")]
    for entry in (inbox, output, staging):
        entry.mkdir()
    clips = {}
    for n in (1, 2, 3):
        for small in (False, True):
            path = root / "clip.mp3"
            subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "lavfi", "-i", "sine=frequency=%d00:duration=2" % (n + 3 * small),
                            "-b:a", "32k" if small else "64k", str(path)], check=True)
            clips[(n, small)] = path.read_bytes()
    server = ThreadingHTTPServer(("127.0.0.1", 0), Fake)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    host = "http://127.0.0.1:%d" % server.server_port
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    # No other source and no key of any kind.
    opts = dict(BIND=address, DATA_DIR=root, AUTH="off", ENABLE_LAN_QUEUE="true", ENABLE_ACQUISITION="true", LIBRIVOX_URL=host, ARCHIVE_URL=host,
                INBOX=inbox, IMPORT_DIR=output, STAGING_DIR=staging, ABS_URL=host, ABS_TOKEN="test", ABS_LIBRARY_ID="books")
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update({"REQUEST_" + k: str(v) for k, v in opts.items()})
    for name in ("ALL_PROXY", "all_proxy", "HTTP_PROXY", "http_proxy", "NO_PROXY", "no_proxy"):
        env.pop(name, None)
    env["HTTPS_PROXY"] = env["https_proxy"] = "http://127.0.0.1:9"
    log = open(root / "log", "w")
    base = "http://" + address + "/api/v1/"

    def launch(**more):
        p = subprocess.Popen(["target/debug/request"], env=dict(env, **more), stdout=log, stderr=log)
        for _ in range(100):
            try:
                urlopen("http://" + address + "/readyz", timeout=2)
                return p
            except OSError:
                time.sleep(.1)
        raise RuntimeError("Request did not start")

    def halt(p):
        p.terminate()
        p.wait(timeout=12)

    def post(path, body):
        try:
            with urlopen(Request(base + path, data=json.dumps(body).encode(), headers={"Content-Type": "application/json"}), timeout=60) as r:
                raw = r.read()
                return r.status, json.loads(raw) if raw else None
        except HTTPError as e:
            return e.code, None

    def wait(test, limit=40):
        rows = []
        for _ in range(limit * 4):
            with urlopen(base + "queue/jobs", timeout=9) as r:
                rows = json.load(r)
            row = next((r for r in rows if test(r)), None)
            if row:
                return row
            time.sleep(.25)
        raise AssertionError(json.dumps(rows, indent=1) + (root / "log").read_text())

    def ask(number, title):
        code, row = post("requests", dict(key="librivox:%d" % number, title=title))
        assert code == 200, code
        return row["job_id"]

    def ended(job):
        return wait(lambda r: r["job_id"] == job and r["state"] in ("completed", "failed"))

    def names(folder):
        return [p.read_bytes() for p in sorted((output / folder).iterdir())]

    app = launch()
    try:
        with urlopen(base + "providers") as r:
            assert next(p for p in json.load(r) if p["id"] == "librivox")["acquisition"] is True
        # ---- One recording, chosen by hand ----
        broken.set()
        done = ended(ask(817, "Time Machine"))
        assert done["state"] == "completed" and done["source"] == "LibriVox" and done["item_id"] == "item-Time-Machine", done
        assert done["book_author"] == "H. G. Wells" and done["error"] is None, done
        # The uploads, not the smaller copies, in listening order, although LibriVox listed them backwards.
        assert [p.name for p in sorted((output / "H. G. Wells" / "Time Machine").iterdir())] == ["0001.mp3", "0002.mp3"]
        assert names("H. G. Wells/Time Machine") == [clips[(1, False)], clips[(2, False)]]
        # A dropped connection went on from the bytes on disk.
        assert any(start > 0 for _, _, start in ranges) and not list(staging.iterdir()) and not list(inbox.iterdir()), ranges
        # Some recordings only have the small files.
        assert ended(ask(8, "Small Book"))["state"] == "completed"
        assert names("Ann Writer/Small Book") == [clips[(1, True)], clips[(2, True)]]

        # ---- Files that don't add up never reach the library ----
        damaged.add("part_02.mp3")
        job = ask(5, "Damaged Book")
        row = ended(job)
        assert row["state"] == "failed" and row["error"] == "Checksum mismatch" and not (output / "Ann Writer" / "Damaged Book").exists(), row
        damaged.clear()
        assert post("queue/jobs/%d/restart" % job, {})[0] == 204
        assert wait(lambda r: r["job_id"] == job and r["state"] == "completed")["error"] is None
        assert names("Ann Writer/Damaged Book") == [clips[(1, False)], clips[(2, False)]] and not list(staging.iterdir())
        missing.add("part_02_64kb.mp3")
        row = ended(ask(6, "Missing Book"))
        assert row["state"] == "failed" and "no complete set" in row["error"] and not list(staging.iterdir()), row
        missing.clear()

        # ---- Pause, restart Request, go on, remove ----
        slow.set()
        job = ask(7, "Paused Book")
        row = wait(lambda r: r["job_id"] == job and r["state"] == "transferring" and (r["bytes_done"] or 0) > len(clips[(1, False)]))
        assert row["client_state"] == "copying" and row["managed"] and row["bytes_total"] == sum(len(clips[(n, False)]) for n in (1, 2, 3)), row
        assert post("queue/jobs/%d/pause" % job, {})[0] == 204
        held = wait(lambda r: r["job_id"] == job and r["paused"] and not r["command"])["bytes_done"]
        halt(app)
        app = launch()
        assert wait(lambda r: r["job_id"] == job)["paused"]
        before = len(ranges)
        slow.clear()
        assert post("queue/jobs/%d/resume" % job, {})[0] == 204
        assert ended(job)["state"] == "completed" and held > 0
        assert all(name != "part_01.mp3" for _, name, _ in ranges[before:]), "The finished part stays"
        assert len(names("Ann Writer/Paused Book")) == 3

        # ---- LibriVox is away for a moment ----
        quiet.set()
        job = ask(902, "Time Machine, Part 1")
        assert wait(lambda r: r["job_id"] == job and r["error"])["error"] == "LibriVox isn’t responding"
        assert post("activity/%d/cancel" % job, {})[0] == 204
        quiet.clear()

        # ---- One tap, with nothing else to ask ----
        def tap(title, author):
            return post("books/download", dict(title=title, author=author, authorized=True, soul=False, bay=False))
        code, row = tap("Time Machine", "H. G. Wells")
        # It is in the library already.
        assert code == 200 and row["job_id"] and ended(row["job_id"])["state"] == "completed" and row["external_id"] == "817", row
        assert tap("The Unknown Book", "Ann Writer")[0] == 404
        assert not any("part_1" in str(a) for a in asked)

        # ---- The page ----
        with sync_playwright() as pw:
            browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"))
            page = browser.new_context(service_workers="block", viewport=dict(width=390, height=844), base_url="http://" + address).new_page()
            page.set_default_timeout(12000)
            errors = []
            page.on("pageerror", lambda e: errors.append(str(e)))
            page.route("https://**", lambda r: r.abort())
            page.goto("/audiobooks/find", wait_until="domcontentloaded")
            page.get_by_role("button", name="Browse books", exact=True).click()
            page.get_by_label("Search catalog").fill("time machine")
            page.get_by_label("Search catalog").press("Enter")
            page.get_by_text("Time Machine (version 2)", exact=True).first.click()
            dialog = page.locator("dialog[open]")
            dialog.get_by_text("Read by volunteers, and free to use in the USA", exact=False).wait_for()
            page.screenshot(path=os.environ.get("SHOT", str(root / "shot.png")))
            slow.set()
            dialog.get_by_role("button", name="Download recording").click()
            dialog.get_by_role("button", name="View activity").click()
            job = page.locator(".job").filter(has_text="Time Machine (version 2)")
            job.locator("b").filter(has_text="Downloading").wait_for()
            job.get_by_text("% · ", exact=False).first.wait_for()
            job.get_by_text("Manage download").click()
            job.get_by_role("button", name="Pause").wait_for()
            page.screenshot(path=os.environ.get("SHOT2", str(root / "shot2.png")))
            slow.clear()
            assert wait(lambda r: r["external_id"] == "900" and r["state"] == "completed")["source"] == "LibriVox"
            assert (output / "H. G. Wells" / "Time Machine (version 2)").is_dir()
            assert page.evaluate("document.documentElement.scrollWidth <= innerWidth") and not errors, errors
            # Nothing found is an answer, not a fault.
            with urlopen(base + "audiobooks/public-domain?q=zzzz") as r:
                assert json.load(r) == []
            browser.close()

        # ---- Turned off ----
        halt(app)
        app = launch(REQUEST_ENABLE_LIBRIVOX="false", REQUEST_SOURCES=str(root / "none.json")) if (root / "none.json").write_text("[]") else None
        with urlopen(base + "providers") as r:
            assert next(p for p in json.load(r) if p["id"] == "librivox")["acquisition"] is False
        assert post("books/download", dict(title="Time Machine", author="H. G. Wells", authorized=True, soul=False, bay=False))[0] == 403
        print("LibriVox smoke passed: order, resume, redirect, small copies, checksum, gaps, pause, restart, outage, one tap, page, off")
    finally:
        halt(app)
        server.shutdown()
