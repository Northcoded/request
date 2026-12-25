"""Run after cargo build and web build. No external accounts or downloads."""
import json
import os
import socket
import subprocess
import tempfile
import threading
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit
from playwright.sync_api import sync_playwright

class Shelf(BaseHTTPRequestHandler):
    offline = False
    def log_message(self, *args):
        pass

    def do_GET(self):
        assert self.headers["Authorization"] == "Bearer private-test-token"
        url = urlsplit(self.path)
        if url.path == "/api/libraries/home/items":
            page = int(parse_qs(url.query)["page"][0])
            if page and self.offline:
                return self.send_error(503)
            rows = [dict(id=str(n), mediaType="book", addedAt=101-n, isInvalid=n == 99,
                         media=dict(duration=7450, metadata=dict(
                             genres=["Horror"], title=f"Story {n}", authorName="A Writer", narratorName="Sam Reader",
                             series=[dict(name="Chronicles", sequence=str(n+1))],
                             description="<b>A remarkable adventure.</b>")))
                    for n in range(100*page, min(100*page+100,101))]
            if page:
                rows.append(dict(id="101",mediaType="book",addedAt=150,media=dict(duration=8100,
                    metadata=dict(title="A Writer - Story 0",authorName="A Writer",narratorName="Alternate Reader"))))
            data = dict(total=102, results=rows)
        elif url.path == "/api/me":
            data = dict(token="private-test-token", mediaProgress=[
                dict(libraryItemId="0", progress=.42, lastUpdate=2000),
                dict(libraryItemId="1", progress=1, isFinished=True)])
        elif url.path.startswith("/api/items/") and url.path.endswith("/cover"):
            self.send_response(200)
            self.end_headers()
            self.wfile.write(Path("web/static/covers/dracula.webp").read_bytes())
            return
        else:
            return self.send_error(404)
        self.send_response(200)
        self.end_headers()
        self.wfile.write(json.dumps(data).encode())

with tempfile.TemporaryDirectory() as d, sync_playwright() as pw, ThreadingHTTPServer(("127.0.0.1",0),Shelf) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    env = {k:v for k,v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=d, REQUEST_ENABLE_LAN_QUEUE="true",
               REQUEST_ABS_URL="http://127.0.0.1:%d" % server.server_port,
               REQUEST_ABS_TOKEN="private-test-token", REQUEST_ABS_LIBRARY_ID="home")
    proc = subprocess.Popen(["target/debug/request"],env=env)
    try:
        for _ in range(100):
            try:
                urllib.request.urlopen("http://"+address+"/readyz",timeout=2)
                break
            except OSError:
                time.sleep(.1)
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"))
        root = "http://" + address
        def client(width):
            p = browser.new_page(viewport=dict(width=width,height=850))
            p.set_default_timeout(8000)
            p.route("**/api/v1/books/browse?*",lambda r:r.fulfill(json=[]))
            p.route("**/api/v1/providers",lambda r:r.fulfill(json=[]))
            p.goto(root+"/?view=books",wait_until="domcontentloaded")
            p.locator("main").get_by_text("Continue listening",exact=True).wait_for()
            assert p.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
            return p
        p = client(1280)
        assert p.request.get(root+"/request.webmanifest").json()["display"]=="standalone"
        assert p.evaluate("navigator.serviceWorker.ready.then(r=>r.scope)") == root+"/"
        assert p.request.get(root+"/api/v1/books/author?name=a&page=0").status==400
        assert p.request.get(root+"/api/v1/books/browse?shelf=genre&genre=invalid").status==400
        data = p.request.get(root+"/api/v1/library/books")
        assert "private-test-token" not in data.text()
        assert len(data.json()["items"]) == 101
        assert p.request.get(root+"/api/v1/library/books/unknown/cover").status == 404
        p.get_by_text("Resume · 42%",exact=False).first.wait_for()
        p.locator(".collection-item button").first.click()
        dialog = p.locator("dialog")
        for label in ("Read by Sam Reader","2 hours 4 min","Chronicles · Book 1","A remarkable adventure.","Related in your library"):
            dialog.get_by_text(label,exact=True).wait_for()
        p.wait_for_function("document.querySelector('dialog .preview-art img')?.naturalWidth>0")
        dialog.get_by_text("All recordings (2)").click()
        dialog.get_by_text("Alternate Reader · 135 min",exact=True).click()
        dialog.get_by_text("Read by Alternate Reader",exact=True).wait_for()
        dialog.get_by_text("Save for later",exact=True).click()
        dialog.get_by_text("Saved for later",exact=True).wait_for()
        q = client(360)
        q.get_by_text("Browse by length, series or narrator").click()
        q.get_by_text("Sam Reader · 100",exact=True).click()
        q.locator("#browse h2").filter(has_text="Read by Sam Reader").wait_for()
        assert q.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
        q.get_by_label("Search catalog").fill("horror books narrated by Sam Reader under 3 hours")
        q.get_by_label("Search catalog").press("Enter")
        q.get_by_text("Book details",exact=True).first.wait_for()
        q.locator("nav").get_by_text("Library").click()
        q.get_by_text("Remove bookmark").wait_for()
        q.get_by_label("Filter library").fill("Unknown fixture")
        q.get_by_text("Clear filter").click()
        q.get_by_label("Filter library").fill("Alternate Reader")
        q.locator(".collection-item strong").filter(has_text="A Writer - Story 0").first.wait_for()
        assert q.locator(".collection-item .album").count()==1
        q.get_by_label("Filter library").fill("Story 100")
        q.locator(".album").first.wait_for()
        assert q.locator(".collection-item .album").count()==1
        assert q.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
        q.get_by_text("Remove bookmark").click()
        q.get_by_text("Remove bookmark").wait_for(state="hidden")
        assert not p.request.get(root+"/api/v1/bookmarks").json()
        Shelf.offline = True
        time.sleep(10.1)
        q.get_by_role("button",name="Refresh",exact=True).click()
        q.get_by_text("Sync failed.",exact=False).wait_for()
        q.get_by_text("Story 100",exact=True).last.wait_for()
        browser.close()
    finally:
        proc.terminate()
        proc.wait(timeout=5)
        server.shutdown()
print("Collection smoke test passed")
