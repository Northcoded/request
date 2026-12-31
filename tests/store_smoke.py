"""The Video Store from the inside: walk in, take a tape, look at it, come back, and work a shift.
Run from the repository root after both builds. Titles are made up in the browser."""
import os
import re
import socket
import subprocess
import tempfile
import time
from urllib.parse import urlsplit
from urllib.request import urlopen

from playwright.sync_api import expect, sync_playwright

with socket.socket() as s:
    s.bind(("127.0.0.1", 0))
    address = "127.0.0.1:%d" % s.getsockname()[1]
SVG = "<svg xmlns='http://www.w3.org/2000/svg' width='160' height='240'><rect width='160' height='240' fill='teal'/></svg>"


def card(n):
    return dict(id="tmdb:movie:%d" % n, tmdb=str(n), kind="movie", title="Film %d" % n, year=1980 + n % 40, overview="A story.",
                poster="https://image.tmdb.org/t/p/w500/%d.jpg" % n, genreIds=[(35, 27, 878, 28)[n % 4]])


def answer(route):
    path = urlsplit(route.request.url).path.removeprefix("/api/v1/")
    if path.startswith("art/"):
        return route.fulfill(content_type="image/svg+xml", body=SVG)
    if path in ("hidden", "cinema/for-you"):
        return route.continue_()
    if path == "cinema/discover/movies":
        return route.fulfill(json=[card(n) for n in range(1, 100)])
    if path.startswith("cinema/title/"):
        c = card(int(path.split("/")[-1]))
        return route.fulfill(json=dict(card=c, genres=[], makers=[], cast=[], related=[], crew=[], season_list=[], facts={}, minutes=100))
    if path in ("cinema/local", "my-list", "watching", "books/browse", "asks"):
        return route.fulfill(json=[])
    route.fulfill(status=404)


with tempfile.TemporaryDirectory() as tmp, sync_playwright() as pw:
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_BIND=address, REQUEST_AUTH="off", REQUEST_DATA_DIR=tmp, REQUEST_ENABLE_CINEMA="true", REQUEST_ENABLE_ARCHIVE="false")
    app = subprocess.Popen(["target/debug/request"], env=env)
    browser = pw.chromium.launch(channel="chromium", args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    try:
        for _ in range(80):
            try:
                urlopen("http://" + address + "/readyz", timeout=2).close()
                break
            except OSError:
                time.sleep(.1)
        assert urlopen("http://" + address + "/video-store/inside").status == 200
        # Drawn without a graphics card, so everything small and still.
        page = browser.new_page(viewport=dict(width=480, height=360), base_url="http://" + address, reduced_motion="reduce")
        errors, heavy = [], []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route("https://**", lambda r: r.abort())
        page.route("**/api/v1/**", answer)
        page.on("request", lambda r: heavy.append(r.url) if "/chunks/" in r.url else None)
        page.goto("/video-store", wait_until="domcontentloaded")
        page.get_by_role("button", name="Walk in").wait_for()
        page.wait_for_timeout(1500)
        outside = len(heavy)
        page.get_by_role("button", name="Walk in").click()
        page.wait_for_url("**/video-store/inside")
        shift = page.get_by_role("button", name="Work a shift")
        shift.wait_for(timeout=60000)
        assert len(heavy) > outside, "The 3D part is only loaded by someone who walks in"

        page.wait_for_timeout(1500)  # the page has slid in

        # Straight ahead stands a full shelf. A tap walks up to a tape and takes it.
        page.locator("canvas").click(position=dict(x=240, y=205))
        take = page.get_by_role("button", name="Take it home")
        take.wait_for(timeout=60000)
        title = page.locator(".taken h2").inner_text()
        assert re.fullmatch(r"FILM \d+", title), title
        take.click()
        page.wait_for_url(re.compile(r"/movie/%s/" % title.split()[1]))
        page.go_back()
        page.wait_for_url("**/video-store/inside")

        # A shift: somebody comes in and asks, and the clock runs.
        shift.wait_for(timeout=60000)
        shift.click()
        page.get_by_text("Day 1", exact=True).wait_for()
        order = page.locator(".orders button").first
        order.wait_for(timeout=60000)
        order.click()
        expect(page.locator(".orders .lit")).to_have_count(1)
        # Whatever is taken fills a hand, and can go back.
        page.wait_for_timeout(6000)
        page.keyboard.down("ArrowLeft")
        page.wait_for_timeout(1600)
        page.keyboard.up("ArrowLeft")
        hand = page.locator(".bag").get_by_role("button", name="Put back")
        for y in (190, 215, 175, 235):
            page.mouse.click(240, y)
            try:
                hand.first.wait_for(timeout=9000)
                break
            except Exception:
                continue
        hand.first.click()
        expect(hand).to_have_count(0, timeout=30000)
        clock = page.locator(".time")
        before = clock.inner_text()
        expect(clock).not_to_have_text(before)
        page.get_by_role("button", name="Leave the shift").click()
        shift.wait_for()
        page.get_by_role("button", name="Outside").click()
        page.wait_for_url("**/video-store")
        page.locator(".aisle").first.wait_for()
        assert page.evaluate("document.documentElement.style.overflow") == "", "The page scrolls again"

        # Where nothing can be drawn, it says so, and the shelves outside are still there.
        page.add_init_script("HTMLCanvasElement.prototype.getContext = new Proxy(HTMLCanvasElement.prototype.getContext, {apply: (f, me, a) => /webgl/.test(a[0]) ? null : Reflect.apply(f, me, a)})")
        page.goto("/video-store/inside", wait_until="domcontentloaded")
        page.get_by_text("The store won’t open").wait_for(timeout=30000)
        page.get_by_role("button", name="Back outside").click()
        page.locator(".aisle").first.wait_for()
        assert not errors, errors
    finally:
        browser.close()
        app.terminate()
        app.wait(timeout=10)
print("store: passed")
