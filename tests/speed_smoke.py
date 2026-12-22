"""Audiobook pages answer from what Request already has. Run after cargo build and web build."""
import gzip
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

from ready import wait

ART = Path("web/static/covers/dracula.webp").read_bytes()


class Shelf(BaseHTTPRequestHandler):
    offline, slow, covers = False, 0, 0

    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path.startswith("/api/items/"):
            Shelf.covers += 1
            data = ART
        elif Shelf.offline:
            return self.send_error(503)
        elif self.path == "/api/me":
            data = json.dumps(dict(mediaProgress=[])).encode()
        else:
            time.sleep(Shelf.slow)
            data = json.dumps(dict(total=30, results=[dict(id=str(n), mediaType="book", addedAt=n, media=dict(
                duration=7450, metadata=dict(title=f"Story {n}", authorName="A Writer")))
                for n in range(30)])).encode()
        self.send_response(200)
        self.end_headers()
        self.wfile.write(data)


with tempfile.TemporaryDirectory() as d, ThreadingHTTPServer(("127.0.0.1", 0), Shelf) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    # Left behind by an earlier run: a shelf from long ago, and one cover.
    book = dict(key="/works/OL1W", title="Kept", author_name=["A Writer"], first_publish_year=2024, cover_i=42)
    (Path(d) / "shelves.json").write_text(json.dumps(dict(trending=[1000, [book]])))
    (Path(d) / "covers").mkdir()
    (Path(d) / "covers" / "ol-id-42").write_bytes(ART)
    (Path(d) / "covers" / "ol-id-43").write_bytes(b"<html>not a picture</html>")
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=d, REQUEST_ENABLE_LAN_QUEUE="true",
               REQUEST_ABS_URL="http://127.0.0.1:%d" % server.server_port,
               REQUEST_ABS_TOKEN="private-test-token", REQUEST_ABS_LIBRARY_ID="home")
    proc = subprocess.Popen(["target/debug/request"], env=env)

    def get(path, **headers):
        started = time.monotonic()
        with urllib.request.urlopen(urllib.request.Request(f"http://{address}{path}", headers=headers), timeout=20) as r:
            return r.read(), r.headers, time.monotonic() - started

    def refused(path):
        try:
            get(path)
        except urllib.error.HTTPError as e:
            return e.code

    try:
        wait(address)
        # A shelf from before the restart shows at once, however old.
        body, _, took = get("/api/v1/books/browse?shelf=trending")
        assert json.loads(body)[0]["title"] == "Kept" and took < 1, took
        # Its cover comes from the data folder and stays in the browser.
        body, headers, took = get("/api/v1/books/cover/id/42")
        assert body == ART and headers["Content-Type"] == "image/webp" and took < 1
        assert "immutable" in headers["Cache-Control"] and "Content-Encoding" not in headers
        for bad in ("id/0", "id/x", "isbn/42", "olid/7", "id/..%2F..%2Frequest"):
            assert refused("/api/v1/books/cover/" + bad) == 400, bad

        # Pages and lists are compressed for browsers that accept it. Others get them plain.
        plain, headers, _ = get("/api/v1/library/books")
        assert "Content-Encoding" not in headers
        packed, headers, _ = get("/api/v1/library/books", **{"Accept-Encoding": "gzip"})
        assert headers["Content-Encoding"] == "gzip" and len(packed) < len(plain) / 3
        assert json.loads(gzip.decompress(packed)) == json.loads(plain)
        assert get("/", **{"Accept-Encoding": "gzip"})[1]["Content-Encoding"] == "gzip"
        assert "Content-Encoding" not in get("/covers/dracula.webp", **{"Accept-Encoding": "gzip"})[1]

        # A household cover is asked for once.
        for _ in range(3):
            assert get("/api/v1/library/books/7/cover")[0] == ART
        assert Shelf.covers == 1

        # After trouble, the last copy still shows at once, and the new one follows by itself.
        time.sleep(10.2)
        Shelf.offline = True
        assert json.loads(get("/api/v1/library/books?refresh=true")[0])["stale"]
        time.sleep(10.2)
        Shelf.offline, Shelf.slow = False, 3
        body, _, took = get("/api/v1/library/books")
        assert took < 1 and json.loads(body)["refreshing"] and len(json.loads(body)["items"]) == 30, took
        time.sleep(4)
        now = json.loads(get("/api/v1/library/books")[0])
        assert not now["stale"] and not now["refreshing"], now
    finally:
        proc.terminate()
        proc.wait(timeout=8)
        server.shutdown()
print("Speed smoke test passed")
