"""The household's own video store: open it, live in it, bring a film, help somebody, decorate, let days go by and work a shift.
Run from the repository root after both builds. The lists it buys from are put in the database."""
import json
import os
import re
import socket
import sqlite3
import subprocess
import tempfile
import time
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from playwright.sync_api import expect, sync_playwright

with socket.socket() as s:
    s.bind(("127.0.0.1", 0))
    base = "http://127.0.0.1:%d" % s.getsockname()[1]
SVG = "<svg xmlns='http://www.w3.org/2000/svg' width='160' height='240'><rect width='160' height='240' fill='teal'/></svg>"


def call(body=None, path="store"):
    data = None if body is None else json.dumps(body).encode()
    try:
        with urlopen(Request(base + "/api/v1/" + path, data=data, headers={"content-type": "application/json"}), timeout=20) as r:
            return r.status, json.load(r)
    except HTTPError as e:
        return e.code, e.read().decode()


def start(tmp):
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_BIND=base[7:], REQUEST_AUTH="off", REQUEST_DATA_DIR=tmp, REQUEST_ENABLE_CINEMA="true", REQUEST_ENABLE_ARCHIVE="false")
    app = subprocess.Popen(["target/debug/request"], env=env)
    for _ in range(80):
        try:
            urlopen(base + "/readyz", timeout=2).close()
            break
        except OSError:
            time.sleep(.1)
    return app


def change(tmp, *steps):
    db = sqlite3.connect(tmp + "/request.db", timeout=20)
    for sql, rows in steps:
        db.executemany(sql, rows)
    db.commit()
    db.close()


expect.set_options(timeout=60000)  # a machine without a graphics card draws slowly
GENRES = [27, 10751, 878, 80, 28, 35, 10749, 99, 18]
with tempfile.TemporaryDirectory() as tmp, sync_playwright() as pw:
    app = start(tmp)
    browser = None
    try:
        status, view = call()
        assert (status, view) == (200, {"open": False, "lists": []}), "Nothing to buy from until a list has been read"
        assert call(path="store/market")[0] == 409
        ids = [s["id"] for s in json.load(open("src/recommended.json"))][:3]
        card = lambda n: json.dumps(dict(id="tmdb:movie:%d" % n, tmdb=str(n), kind="movie", title="Film %d" % n, year=1980 + n % 40, rating=7.1,
                                         poster="https://image.tmdb.org/t/p/w500/%d.jpg" % n, genreIds=[GENRES[n % 9]]))
        change(tmp, ("INSERT INTO recommendation_cards VALUES('movie',?,?,1)", [(n, card(n)) for n in range(1, 121)]),
               ("INSERT INTO recommendation_sources(id,checked,fresh) VALUES(?,1,1)", [(i,) for i in ids]),
               ("INSERT INTO recommendation_picks VALUES(?,?,'movie',?)", [(i, k, k + 1 + 30 * n) for n, i in enumerate(ids) for k in range(60)]),
               ("INSERT INTO movie_ratings(tmdb,halves,title,genres) VALUES(?,9,'x','[]')", [(5,)]))
        lists = call()[1]["lists"]
        assert lists[0]["id"] == "most" and [l["id"] for l in lists[1:]] == ids, lists
        assert call({"do": "open", "name": " ", "list": ids[0]})[0] == 400
        assert call({"do": "open", "name": "X", "list": "nope"})[0] == 404
        assert call({"do": "buy", "id": 1})[0] == 409, "There is no store yet"

        browser = pw.chromium.launch(channel="chromium", args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
        # Drawn without a graphics card, so everything small and still.
        page = browser.new_page(viewport=dict(width=480, height=400), base_url=base, reduced_motion="reduce")
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route("https://**", lambda r: r.abort())
        page.route("**/api/v1/art/**", lambda r: r.fulfill(content_type="image/svg+xml", body=SVG))
        page.goto("/video-store", wait_until="domcontentloaded")
        page.get_by_role("button", name="Open your own store").click()
        page.wait_for_url("**/video-store/manage")
        page.get_by_label("Name").fill("Rewind City")
        page.locator(".starts label").nth(1).click()
        page.get_by_role("button", name="Open the doors").click()
        # Straight onto the floor.
        page.wait_for_url("**/video-store/inside")
        page.get_by_role("button", name="Office", exact=True).wait_for()
        view = call()[1]
        assert view["open"] and view["cash"] == 260 and sorted(t["id"] for t in view["tapes"]) == list(range(1, 41)), "Its first shelves come from the list"
        assert [t["id"] for t in view["tapes"] if t["pick"]] == [5], "What someone at home loves is a pick"
        assert view["window"] == ids[0] and len(view["league"]["table"]) == 8
        assert call({"do": "open", "name": "Another", "list": ids[0]})[0] == 409

        # Buying, from a list with its own address, in the office over the store.
        page.get_by_role("button", name="Office", exact=True).click()
        page.wait_for_url("**/video-store/manage")
        page.get_by_role("heading", name="Rewind City").wait_for()
        page.locator(".chips label", has_text="Buy").click()
        page.wait_for_url("**/manage?type=buy")
        page.locator(".starts button").last.click()
        page.wait_for_url("**/manage?type=buy&lists=" + ids[2])
        page.reload()
        buy = page.get_by_role("button", name=re.compile(r"^Buy Film \d+ for \$\d+$")).first
        buy.wait_for()
        film, price = re.findall(r"\d+", buy.get_attribute("aria-label"))
        buy.click()
        expect(page.get_by_role("button", name="Buy Film %s for" % film)).to_have_count(0)
        page.get_by_role("button", name="Put it in the window").click()
        page.get_by_text("In your window").wait_for()
        view = call()[1]
        assert 260 - int(price) <= view["cash"] < 260 and len(view["tapes"]) == 41 and view["window"] == ids[2]
        assert call({"do": "buy", "id": int(film)})[0] == 409, "One of each"
        assert call({"do": "buy", "id": 9999})[0] == 404
        assert call({"do": "price", "new": 40, "old": 3})[0] == 400
        assert call({"do": "extra", "id": "computer"})[0] == 409, "Too expensive"
        worker = view["applicants"][0]["id"]
        assert [w["id"] for w in call({"do": "hire", "id": worker})[1]["staff"]] == [worker]

        # A film from home goes on the stand, and only one a week.
        page.get_by_role("button", name="Back to the floor").click()
        page.wait_for_url("**/video-store/inside")
        page.get_by_role("button", name="Bring a film").click(timeout=60000)
        page.locator(".sheet ul button", has_text="Film 5").click(timeout=60000)
        expect(page.locator(".hunch")).not_to_be_empty()
        page.get_by_role("button", name="Put it on the stand").click()
        expect(page.get_by_role("button", name="Bring a film")).to_have_count(0)
        view = call()[1]
        assert view["mine"]["id"] == 5 and not view["canBring"]
        assert call({"do": "bring", "id": 7})[0] == 409
        home = dict(id=5000, title="From home", year=1999, poster="https://elsewhere.example/x.jpg", genres=[27])
        films = call({"films": [home, dict(id=5001, title="", year=1999)]}, "store/bring")[1]["films"]
        assert [(f["id"], f["poster"]) for f in films] == [(5, films[0]["poster"]), (5000, None)], "Only TMDB's pictures, and only films with a name"

        # Paint costs money once, and a picture hangs where it was put.
        cash = call()[1]["cash"]
        change(tmp, ("UPDATE video_store SET state=json_set(state,'$.cash',?)", [(500,)]))
        page.get_by_role("button", name="Decorate").click()
        page.locator(".swatch", has_text="Teal").click()
        expect(page.locator(".swatch.on")).to_contain_text("Teal")
        view = call({"do": "hang", "frame": 0, "id": 3})[1]  # somebody may have paid for a tape meanwhile
        assert 440 <= view["cash"] < 480 and view["look"]["walls"] == "teal" and view["look"]["posters"][0] == 3
        assert call({"do": "decorate", "kind": "walls", "name": "gold"})[0] == 409
        page.keyboard.press("Escape")
        change(tmp, ("UPDATE video_store SET state=json_set(state,'$.cash',?)", [(cash,)]))
        view = call()[1]

        # Two weeks and a bit go by while the server is off. A store week is seven hours.
        app.terminate()
        app.wait(timeout=10)
        change(tmp, ("UPDATE video_store SET at=at-?", [(15 * 3600,)]))
        app = start(tmp)
        later = call()[1]
        assert later["hour"] - view["hour"] in range(359, 362), later["hour"]
        assert len(later["weeks"]) == 2 and all(w["rentals"] > 20 for w in later["weeks"])
        assert later["league"]["round"] == 2 and sum(r["points"] for r in later["league"]["table"]) >= 16
        assert call()[1]["cash"] == later["cash"], "The same hour is only lived once"
        assert [b["id"] for b in later["brought"]] == [5] and later["brought"][0]["verdict"] in ("smash", "hit", "steady", "flop") and later["canBring"]
        page.goto("/video-store/manage?type=league")
        expect(page.locator("tbody tr")).to_have_count(8)
        expect(page.locator(".you")).to_contain_text("Rewind City")
        page.locator(".chips label", has_text="Stock").click()
        sell = page.locator(".sell:enabled").first
        before = len(later["tapes"])
        sell.click()
        page.get_by_role("button", name="Sure?").click()
        expect(page.locator(".tools b").first).to_have_text("%d of 60" % (before - 1))

        # Back on the floor at noon, somebody wants to be told what to watch.
        change(tmp, ("UPDATE video_store SET state=json_set(state,'$.hour',?,'$.asked_at',0,'$.ask',NULL),at=unixepoch()", [(later["hour"] // 24 * 24 + 36,)]))
        page.goto("/video-store/inside")
        page.get_by_role("button", name="Someone needs a film").click(timeout=60000)
        answers = page.locator(".sheet .three button")
        answers.first.wait_for(timeout=90000)
        ask = call()[1]["ask"]
        assert answers.count() == 3 and len(ask["options"]) == 3
        answers.first.click()
        expect(page.locator(".sheet")).to_have_count(0)
        assert (call()[1]["ask"] or {}).get("id") != ask["id"]
        assert call({"do": "recommend", "ask": ask["id"], "id": ask["options"][0]["id"]})[0] == 409, "They have left"

        # A shift behind the counter counts.
        shift = page.get_by_role("button", name="Work a shift")
        shift.click()
        order = page.locator(".orders button").first
        order.wait_for(timeout=60000)
        assert re.search(r"Film \d+|Anything from", order.inner_text())
        order.click()
        expect(page.locator(".orders .lit")).to_have_count(1)
        clock = page.locator(".time")
        was = clock.inner_text()
        expect(clock).not_to_have_text(was)
        page.get_by_role("button", name="Leave the shift").click()
        shift.wait_for()
        page.get_by_role("button", name="Office", exact=True).click()
        page.wait_for_url("**/video-store/manage*")
        old = call()[1]
        assert old["shift"], "Walking out early doesn't count"
        new = call({"do": "shift", "served": 9, "lost": 1, "earned": 9000})[1]
        assert new["cash"] - old["cash"] >= 101 and new["week"]["rentals"] - old["week"]["rentals"] >= 9 and not new["shift"]
        assert call({"do": "shift", "served": 9, "lost": 0, "earned": 40})[0] == 409, "One a day"
        assert not errors, errors
    finally:
        if browser:
            browser.close()
        app.terminate()
        app.wait(timeout=10)
print("shop: passed")
