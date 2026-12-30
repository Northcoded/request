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
            p.wait_for_url("**/audiobooks")
            p.get_by_role("heading",name="Continue listening").wait_for()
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
        # What someone is in the middle of comes first, in the banner and on the first shelf.
        p.locator(".slide.live .fnwhy").get_by_text("Keep listening").wait_for()
        going = p.locator(".fnrail[data-row='Continue listening'] .fntile").first
        # Progress is a real <progress> bar now, so read its value.
        assert abs(going.locator("progress").evaluate("e => e.value") - 0.42) < 0.005
        going.click()
        dialog = p.locator("dialog")
        for label in ("Read by Sam Reader","2 hours 4 min","Chronicles · Book 1","A remarkable adventure."):
            dialog.get_by_text(label,exact=True).wait_for()
        dialog.get_by_role("heading",name="Also on your shelves").wait_for()
        p.wait_for_function("document.querySelector('dialog .preview-art img')?.naturalWidth>0")
        dialog.get_by_text("All recordings (2)").click()
        dialog.get_by_text("Alternate Reader · 135 min",exact=True).click()
        dialog.get_by_text("Read by Alternate Reader",exact=True).wait_for()
        # Books and movies share one list.
        dialog.get_by_role("button",name="My list",exact=True).click()
        dialog.get_by_role("button",name="Saved",exact=True).wait_for()
        assert len(p.request.get(root+"/api/v1/bookmarks").json()) == 1
        q = client(360)
        q.get_by_role("button",name="All 100",exact=True).click()
        q.wait_for_url("**/library")
        tiles = q.locator(".fnrail[data-row='On your shelves'] .fntile")
        assert tiles.count() == 48
        q.get_by_role("button",name="Show more books").click()
        assert tiles.count() == 96
        # By voice, by length, or by whatever someone types.
        q.get_by_role("radio",name="Sam Reader").check(force=True)
        q.get_by_role("heading",name="Sam Reader").wait_for()
        assert q.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
        q.get_by_role("radio",name="Long journeys").check(force=True)
        q.get_by_text("Nothing like that on your shelves yet.").wait_for()
        q.get_by_role("button",name="Show all of them").click()
        q.get_by_label("Filter library").fill("Unknown fixture")
        q.get_by_text("No books match “Unknown fixture”.").wait_for()
        q.get_by_role("button",name="Show all of them").click()
        q.get_by_label("Filter library").fill("Alternate Reader")
        tiles.filter(has_text="A Writer - Story 0").first.wait_for()
        assert tiles.count() == 1
        q.get_by_label("Filter library").fill("Story 100")
        tiles.filter(has_text="Story 100").first.wait_for()
        assert tiles.count() == 1
        assert q.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
        # One search for everything. What someone describes in words goes on to every source.
        q.get_by_role("button",name="Search everything").click()
        q.get_by_label("Find a title").fill("horror books narrated by Sam Reader under 3 hours")
        q.get_by_role("button",name="Look for the audiobook in every source").click()
        q.wait_for_url("**/audiobooks/search?q=horror*")
        q.get_by_text("Book details",exact=True).first.wait_for()
        assert q.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
        # An author's page, and Back leads through all of it again.
        q.locator(".recording .writer").first.click()
        q.wait_for_url("**/audiobooks/author/A%20Writer")
        q.locator("h1").filter(has_text="A Writer").wait_for()
        q.go_back()
        q.wait_for_url("**/audiobooks/search?q=horror*")
        q.get_by_text("Book details",exact=True).first.wait_for()
        # The saved book is on the list, and leaves it again from its own page.
        q.get_by_role("button",name="My list",exact=True).first.click()
        q.locator(".fnrail[data-row='On the list'] .fntile").first.click()
        q.locator("dialog").get_by_role("button",name="Saved",exact=True).click()
        q.locator("dialog").get_by_role("button",name="My list",exact=True).wait_for()
        assert not p.request.get(root+"/api/v1/bookmarks").json()
        q.goto(root+"/library",wait_until="domcontentloaded")
        tiles.first.wait_for()
        Shelf.offline = True
        time.sleep(10.1)
        q.get_by_role("button",name="Refresh",exact=True).click()
        q.get_by_text("Sync failed.",exact=False).wait_for()
        assert tiles.count() == 48
        browser.close()
    finally:
        proc.terminate()
        proc.wait(timeout=5)
        server.shutdown()
print("Collection smoke test passed")
