"""An evening at the drive-in: chosen by the film's year, changed piece by piece, played in the browser, and made into a playlist
that starts on a TV. Run from the repository root after both builds. archive.org and Jellyfin are stand-ins on this computer."""
import json
import sqlite3
import time
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from playwright.sync_api import expect, sync_playwright

import house

POOL = {c["item"]: c for c in json.loads(Path("src/archive/drivein.json").read_text())}
SIGN = "Drive-inOurFeaturePresentation-colorSwirl"
playlists, started, film = {}, [], dict(here=False)


class Fake(house.Fake):
    def do_GET(self):
        url = urlsplit(self.path)
        q = {k: v[0] for k, v in parse_qs(url.query).items()}
        sign = house.place["movies"] / "Drive-In Theatre" / "Drive-In Theatre.mp4"
        if url.path == "/Items" and q.get("IncludeItemTypes") == "Movie" and "ids" not in q:
            rows = [dict(Id="host", Path=str(sign))] if sign.exists() else []
            return self.reply(dict(Items=rows + ([dict(Id="film", Path="/other/Carnival.mkv", ProviderIds=dict(Tmdb="16093"))] if film["here"] else [])))
        if url.path == "/Items/host/SpecialFeatures":
            return self.reply([dict(Id="x" + str(n), Name=f.stem) for n, f in enumerate(sorted(sign.parent.glob("extras/*.mp4")))])
        if url.path == "/Sessions":
            return self.reply([dict(Id="tv1", UserId="u1", UserName="One", DeviceName="Living Room", Client="Jellyfin Android TV", SupportsRemoteControl=True),
                               dict(Id="old", UserId="u1", DeviceName="Old phone", Client="Jellyfin", SupportsRemoteControl=False)])
        if url.path.startswith(("/advancedsearch.php", "/metadata/")):
            return self.reply(dict(response=dict(numFound=0, docs=[])) if "search" in url.path else {})
        if url.path.startswith("/download/"):
            # Right in length and wrong in everything else.
            return self.reply(b"x" * POOL[url.path.split("/")[2]]["bytes"], 200, "video/mp4")
        super().do_GET()

    def do_POST(self):
        url = urlsplit(self.path)
        if url.path == "/Playlists":
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            playlists["list%d" % (len(playlists) + 1)] = body
            return self.reply(dict(Id="list%d" % len(playlists)))
        if url.path == "/Sessions/tv1/Playing":
            started.append(parse_qs(url.query))
            return self.reply(b"", 204)
        super().do_POST()

    def do_DELETE(self):
        playlists.pop(self.path.split("/")[-1])
        self.reply(b"", 204)


house.Fake = Fake
house.movie(16093, "Carnival of Souls")
house.MOVIES[16093]["release_date"] = "1962-09-26"
with sync_playwright() as pw, house.household(REQUEST_ARCHIVE_URL="PLACE", REQUEST_ENABLE_ARCHIVE="true") as home:
    browser = pw.chromium.launch(channel="chromium")
    page = browser.new_page(viewport=dict(width=390, height=844), base_url=home.base)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.route("https://**", lambda r: r.abort())
    snug = "document.documentElement.scrollWidth<=innerWidth"

    plan = home.api("drive-in/program?title=Carnival%20of%20Souls&year=1962")
    order = [p["kind"] for p in plan["program"]]
    assert order[0] == "welcome" and order[-2:] == ["curtain", "goodnight"] and order.count("trailer") == 2, order
    assert all(abs(plan["choices"][k][0]["year"] - 1962) < 6 for k in ("newsreel", "trailer")), plan["choices"]["trailer"][0]

    page.goto("/movie/16093/carnival-of-souls", wait_until="domcontentloaded")
    page.get_by_role("button", name="Drive-in night").click()
    page.wait_for_url("**/drive-in/16093")
    evening = page.get_by_role("region", name="The evening")
    expect(evening.get_by_role("listitem")).to_have_count(len(order) + 1, timeout=9000)
    assert evening.get_by_role("listitem").nth(len(order) - 1).get_by_text("Carnival of Souls").count(), "The film comes before the goodnight"
    assert page.evaluate(snug)

    # Every piece can be another one, or nothing.
    cartoon = evening.get_by_role("listitem").filter(has_text="Cartoon")
    was = cartoon.locator("strong").inner_text()
    cartoon.get_by_role("button", name="Another cartoon").click()
    expect(cartoon.locator("strong")).not_to_have_text(was)
    for kind in ("Newsreel", "Intermission", "Trailer", "Trailer", "Coming attractions", "Snack bar", "Welcome"):
        evening.get_by_role("listitem").filter(has=page.locator("small", has_text=kind)).first.get_by_role("button", name="Leave out").click()
    expect(evening.get_by_role("listitem")).to_have_count(4)

    # Here in the browser, one after the other.
    page.get_by_role("button", name="Start here").click()
    show = page.get_by_role("dialog", name="The show")
    show.get_by_text("Cartoon · ").wait_for()
    assert "archive.org/download/" in show.locator("video").get_attribute("src")
    page.keyboard.press("Escape")
    show.wait_for(state="detached")

    # The film has to be in Jellyfin before an evening can be.
    page.get_by_role("button", name="Put it in Jellyfin").click()
    page.get_by_text("Carnival of Souls isn’t in Jellyfin yet.").wait_for()
    film["here"] = True

    # These are here already, all but one, and that one arrives damaged.
    small = sorted((c for c in POOL.values() if c["kind"] in ("ad", "trailer") and c["bytes"] < 30_000_000), key=lambda c: c["bytes"])
    there, broken, bye = small[1:3], small[0], next(c for c in POOL.values() if c["kind"] == "goodnight")
    top = house.place["movies"] / "Drive-In Theatre"
    (top / "extras").mkdir(parents=True)

    def put(item, path):
        path.write_bytes(b"short film")
        m = path.stat()
        stamp = "%d:%d.%d" % (m.st_size, m.st_mtime_ns // 10**9, m.st_mtime_ns % 10**9)
        with sqlite3.connect(home.data / "request.db", timeout=20) as db:
            db.execute("INSERT INTO drive_in_clips VALUES(?,?,?)", (item, str(path), stamp))

    def named(c):
        kind = dict(trailer="Trailer").get(c["kind"], "Drive-in")
        twins = [o["item"] for o in POOL.values() if (o["title"], o["kind"]) == (c["title"], c["kind"])]
        n = twins.index(c["item"])
        name = "%s - %s%s" % (kind, c["title"], " %d" % (n + 1) if n else "")
        return "".join(x if x.isalnum() or x in " -_.'&" else "_" for x in name).strip(" .")

    put(SIGN, top / "Drive-In Theatre.mp4")
    for c in (*there, bye):
        put(c["item"], top / "extras" / (named(c) + ".mp4"))

    def until(ready, seconds=40):
        for _ in range(seconds * 5):
            if ready(home.api("drive-in")["evenings"]):
                return home.api("drive-in")["evenings"]
            time.sleep(.2)
        raise AssertionError((home.api("drive-in"), home.log_text()[-900:]))

    ask = dict(tmdb=16093, title="Carnival of Souls")
    home.api("drive-in", dict(ask, pieces=[broken["item"], there[0]["item"]]), 201)
    until(lambda e: e[0]["why"])
    assert "checksum" in home.api("drive-in")["evenings"][0]["why"] and not list(top.glob("extras/" + named(broken) + "*"))
    home.api("drive-in", dict(ask, pieces=[there[0]["item"], there[1]["item"], bye["item"]]), 201)
    made = until(lambda e: e[0]["state"] == "ready")[0]
    (number, listed), = playlists.items()
    extras = {f.stem: "x" + str(n) for n, f in enumerate(sorted(top.glob("extras/*.mp4")))}
    assert listed["Name"] == "Drive-in: Carnival of Souls" and listed["IsPublic"] is True
    assert listed["Ids"] == [extras[named(there[0])], extras[named(there[1])], "film", extras[named(bye)]], listed
    assert number in made["link"]

    # It starts on a screen that is open in Jellyfin, and only on one of those.
    page.reload(wait_until="domcontentloaded")
    page.get_by_role("button", name="Play on a TV").click()
    screens = page.get_by_role("list", name="Screens")
    expect(screens.get_by_role("listitem")).to_have_count(1)
    screens.get_by_role("button", name="Living Room").click()
    page.get_by_text("Playing on Living Room.").wait_for()
    assert started == [dict(playCommand=["PlayNow"], itemIds=[",".join(listed["Ids"])])], started
    home.api("drive-in/%d" % made["id"], dict(screen="old"), 410)
    assert page.evaluate(snug)

    # Clearing takes the playlist and the films, but not one that somebody changed.
    mine = top / "extras" / (named(there[1]) + ".mp4")
    mine.write_bytes(b"something of mine")
    page.get_by_role("button", name="Clear").click()
    page.get_by_role("button", name="Put it in Jellyfin").wait_for()
    assert not playlists and [f for f in top.rglob("*") if f.is_file()] == [mine], list(top.rglob("*"))
    for bad in (dict(ask, pieces=[]), dict(ask, pieces=["nope"]), dict(ask, pieces=[there[0]["item"]] * 2), dict(ask, tmdb=0, pieces=[there[0]["item"]])):
        home.api("drive-in", bad, 400)
    assert not errors, errors

    page.goto("/drive-in", wait_until="domcontentloaded")
    page.get_by_role("heading", name="Horror").wait_for()
    page.locator(".fntile").first.click()
    page.wait_for_url("**/drive-in/*")
    browser.close()
print("drive-in: passed")
