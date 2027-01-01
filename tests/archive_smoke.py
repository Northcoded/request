"""The Internet Archive: shelves, search, films, playing them, and saving them to Jellyfin as a link or a checked copy.
Run from the repository root after both builds. archive.org is a stand-in on this computer."""
import hashlib
import json
import sqlite3
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit

from playwright.sync_api import expect, sync_playwright

import house

GB = 10**9
asked, quiet = [], set()
# Three episodes to copy: one arrives in two pieces, one never matches its checksum at first.
EPISODES = {"UFO.%02d.mp4" % n: bytes([n]) * 400_000 for n in (1, 2, 3)}
ranges, cut, wrong, hold = [], {"UFO.01.mp4"}, set(), threading.Event()
hold.set()
# Uploaded since someone followed the search.
fresh = []


def row(name, title, size=2 * GB, **more):
    return dict(dict(identifier=name, title=title, mediatype="movies", item_size=size), **more)


TAPES = [
    row("jaws-abc", "ABC Sunday Night Movie Jaws (July 20, 1986) woc,", year=1986),
    row("jaws-3", "1995 | Jaws III | USA Movie | Full Movie with Commercials | USA"),
    row("jaws-dvd", "Jaws (1975) DVD"),
    row("jaws-ads", "Jaws On TNT Commercial Breaks 1997"),
]
FILES = [dict(name="Jaws tape.mpg", format="MPEG2", size=str(22 * GB), length="9223.5"),
         dict(name="Jaws tape.mp4", format="h.264", original="Jaws tape.mpg", size=str(GB), length="9223.5", height="480"),
         *[dict(name="jaws-abc.thumbs/Jaws tape_%06d.jpg" % s, format="Thumbnail") for s in (0, 60, 120, 180)],
         dict(name="Extra.avi", format="Cinepack", size="90000000", length="61")]


class Archive(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        url = urlsplit(self.path)
        query = {k: v[0] for k, v in parse_qs(url.query).items()}
        asked.append((url.path, query.get("q", ""), self.headers["User-Agent"]))
        if "all" in quiet:
            return self.reply({}, 503)
        if url.path == "/advancedsearch.php":
            q = query["q"]
            if "publicdate:[" in q:
                assert " TO 2099-12-31]" in q and ("title:(rocky AND iii)" in q or "dinner and a movie" in q), q
                docs = fresh if "rocky" in q else []
                return self.reply(dict(response=dict(numFound=len(docs), docs=docs)))
            if "claud mann" in q:
                docs = [row("rocky", "Dinner & A Movie: Rocky III w/ Randy Savage (WOC)", rights="<b>Ask</b> first"), row("bits", "Dinner and a Movie bumpers")]
            elif "oldtimeradio AND mediatype:audio" in q:
                docs = [row("suspense", "Suspense - Single Episodes", mediatype="audio", licenseurl="http://creativecommons.org/licenses/by-nc-nd/3.0/")]
            elif q.startswith("(year:1986 AND (collection:(vhstvshows"):
                docs = [row("tape-86", "NBC Thursday night 1986 WOC", year=1986)]
            elif "date:(" in q:
                docs = [row("same-day", "MTV on this day", year=1991)]
            elif "NOT identifier:jaws-abc" in q:
                assert "collection:vhsmovies" in q and '"shark"' in q and '"vhs"' not in q, q
                docs = [row("alike", "Orca on ABC", year=1987)]
            elif "deleted scenes" in q:
                docs = [row("jaws-trailer", "JAWS Theatrical Trailer (1975)", size=14_000_000), row("jaws-two", "Jaws 2 trailer", size=14_000_000),
                        row("jaws-sven", "Jaws Svengoolie", year=2011)] if 'title:("jaws")' in q else []
            elif q.startswith("mediatype:movies AND item_size") and q.count("title:(") == 1:
                docs = [row("jaws-film", "Jaws (1975) restored"), row("jaws-old", "Jaws", year=1950)] if 'title:("jaws")' in q else []
            elif 'title:("jaws")' in q:
                docs = TAPES
            elif "title:(rocky AND iii)" in q:
                docs = [row("rocky", "Dinner & A Movie: Rocky III w/ Randy Savage (WOC)")]
            else:
                docs = []
            return self.reply(dict(response=dict(numFound=len(docs), docs=docs)))
        if url.path.startswith("/download/ufo/"):
            name = url.path.rsplit("/", 1)[1]
            body, start = EPISODES[name], int(self.headers["Range"][6:-1])
            ranges.append((name, start))
            hold.wait(30)
            self.send_response(206)
            self.send_header("Content-Length", str(len(body) - start))
            self.send_header("Content-Range", "bytes %d-%d/%d" % (start, len(body) - 1, len(body)))
            self.end_headers()
            if name in cut:
                cut.discard(name)
                self.wfile.write(body[start:150_000])
                self.close_connection = True
                return self.connection.close()
            return self.wfile.write(b"x" * (len(body) - start) if name in wrong else body[start:])
        if url.path == "/metadata/ufo":
            return self.reply(dict(metadata=row("ufo", "UFO The Complete Series"), files=[
                dict(name=n, format="h.264", size=str(len(b)), length="60", height="480", sha1=hashlib.sha1(b).hexdigest()) for n, b in EPISODES.items()]))
        if url.path == "/metadata/jaws-abc":
            return self.reply(dict(metadata=dict(TAPES[0], date="1986-07-20", subject=["vhs", "shark"], collection=["vhsmovies", "fav-someone"], description="<div>Off <b>Channel 7</b></div><script>alert(1)</script>"), files=FILES))
        self.reply({}, 200 if url.path.startswith("/metadata/") else 404)

    def reply(self, value, status=200):
        body = json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


house.movie(10331, "Night of the Living Dead")
house.MOVIES[10331]["release_date"] = "1968-10-01"
house.movie(578, "Jaws")
house.MOVIES[578]["release_date"] = "1975-06-20"
with ThreadingHTTPServer(("127.0.0.1", 0), Archive) as there, sync_playwright() as pw:
    there.daemon_threads = True
    threading.Thread(target=there.serve_forever, daemon=True).start()
    with house.household(REQUEST_ARCHIVE_URL="http://127.0.0.1:%d/" % there.server_port, REQUEST_ENABLE_ARCHIVE="true") as home:
        browser = pw.chromium.launch(channel="chromium")
        page = browser.new_page(viewport=dict(width=390, height=844), base_url=home.base)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route("https://**", lambda r: r.abort())
        # A scene without its picture hides itself, so those have one.
        page.route("**/*.thumbs/*", lambda r: r.fulfill(content_type="image/svg+xml", body="<svg xmlns='http://www.w3.org/2000/svg' width='4' height='3'/>"))
        snug = "document.documentElement.scrollWidth<=innerWidth"

        # The tapes stand in the store, under the film's own name. Bumpers don't.
        page.goto("/video-store", wait_until="domcontentloaded")
        aisle = page.get_by_role("region", name="Dinner and a Movie")
        expect(aisle.locator(".tape")).to_have_count(1)
        aisle.get_by_role("button", name="Rocky III").wait_for()
        page.get_by_role("button", name="Internet Archive").click()
        page.wait_for_url("**/archive")
        page.locator('.fnrail[data-row^="Taped on"] .fntile').get_by_text("MTV on this day").wait_for()
        page.get_by_text("By year", exact=True).click()
        page.wait_for_url("**/archive?type=1994")
        for _ in range(8):
            page.get_by_role("button", name="A year earlier").click()
        page.wait_for_url("**/archive?type=1986")
        page.locator('.fnrail[data-row="On TV in 1986"] .fntile').wait_for()
        assert not any("year:1990" in q for _, q, _ in asked), "Years on the way are not searched"
        page.get_by_text("Radio and music", exact=True).click()
        page.locator('.fnrail[data-row="Old-time radio"] .fntile').get_by_text("Audio · CC BY-NC-ND").wait_for()
        assert page.evaluate(snug)

        # Searching is part of the address.
        page.get_by_role("searchbox", name="Search the Internet Archive").fill("Rocky III")
        page.get_by_role("searchbox", name="Search the Internet Archive").press("Enter")
        page.get_by_role("heading", name="1 result").wait_for()
        page.wait_for_url("**/archive?q=Rocky%20III")
        page.reload(wait_until="domcontentloaded")
        page.get_by_role("heading", name="1 result").wait_for()

        # Following it brings what is uploaded later, and tells the phone that asked.
        page.get_by_role("button", name="Follow this search").click()
        page.get_by_role("button", name="Following", exact=True).wait_for()
        home.api("archive/follows", dict(q="Rocky III"), 201)
        assert [(f["q"], f["kind"]) for f in home.api("archive/follows")["follows"]] == [("Rocky III", "")]
        for bad in (dict(q="..."), dict(q="x", kind="nope"), dict(q="No such shelf", kind="shelf")):
            home.api("archive/follows", bad, 400)
        fresh.append(row("rocky-new", "Rocky III on TNT (1996, WOC)", year=1996))

        def look():
            with sqlite3.connect(home.data / "request.db", timeout=20) as db:
                db.execute("UPDATE archive_follows SET due=0")
            for _ in range(100):
                if home.api("archive/follows")["finds"]:
                    return
                time.sleep(.2)
            raise AssertionError(home.log_text()[-900:])

        look()
        page.goto("/archive", wait_until="domcontentloaded")
        new = page.locator(".fnrow", has=page.get_by_role("heading", name="New since you followed"))
        new.get_by_role("button", name="Rocky III on TNT").first.wait_for()
        # A whole shelf can be followed too, and let go of.
        shelf = page.locator(".fnrow", has=page.get_by_role("heading", name="Dinner and a Movie"))
        shelf.get_by_role("button", name="All ").click()
        page.wait_for_url("**/archive?lists=dinner-and-a-movie")
        # Here is everything, what the shelf leaves out as well.
        expect(page.locator(".fntile")).to_have_count(2)
        page.get_by_role("button", name="Follow", exact=True).click()
        page.get_by_role("button", name="Following", exact=True).wait_for()
        assert page.evaluate(snug)
        page.get_by_role("button", name="All shelves").click()
        page.get_by_role("button", name="Stop following Dinner and a Movie").click()
        page.get_by_role("button", name="Stop following Rocky III").click()
        page.get_by_role("region", name="Following").wait_for(state="detached")
        assert home.api("archive/follows") == dict(follows=[], finds=[])

        # Only this film, as it was on TV: no sequel, no disc, no ad breaks.
        page.goto("/movie/578/jaws", wait_until="domcontentloaded")
        page.locator('.fnrow', has=page.get_by_role("heading", name="At the Internet Archive")).get_by_role("button").filter(has_text="Jaws (1975) restored").wait_for()
        assert [f["id"] for f in home.api("archive/film?title=Jaws&year=1975")] == ["archive:jaws-film"]
        tapes = page.locator('.fnrail[data-row="Taped off TV"] .fntile')
        expect(tapes).to_have_count(1, timeout=9000)
        tapes.click()
        page.wait_for_url("**/archive/jaws-abc")
        page.get_by_text("Off Channel 7").wait_for()
        assert "alert(1)" not in page.content()
        page.get_by_text("No rights listed").first.wait_for()
        assert page.evaluate(snug)

        # What goes with the film has a shelf of its own. The sequel's doesn't belong there.
        assert [(e["what"], e["title"]) for e in home.api("archive/extras?title=Jaws&year=1975")] == [("Svengoolie", "Jaws Svengoolie"), ("Trailer", "JAWS Theatrical Trailer (1975)")]
        alien = home.api("archive/extras?title=Alien&year=1979")
        assert alien[0]["what"] == "Siskel & Ebert" and alien[0]["file"].endswith("Alien.mp4"), alien

        # It plays from archive.org, in the copy a browser understands.
        page.get_by_role("button", name="Watch").click()
        expect(page.locator("video")).to_have_attribute("src", "https://archive.org/download/jaws-abc/Jaws%20tape.mp4")

        # A still jumps to its moment. The first one is black, so it isn't shown when there are plenty.
        page.get_by_role("region", name="Scenes").get_by_role("button", name="Play from 2:00").wait_for()
        page.locator('.fnrail[data-row="More like this"] .fntile').get_by_text("Orca on ABC").wait_for()
        # It goes on where someone stopped.
        page.evaluate("""localStorage.setItem('request.tapes.v1', JSON.stringify([{item: 'jaws-abc', file: 'Jaws tape.mp4', at: 2600, of: 9223, title: 'Jaws', when: 1}]))""")
        page.goto("/archive", wait_until="domcontentloaded")
        page.locator('.fnrail[data-row="Keep watching"]').get_by_text("110 min left").wait_for()
        page.goto("/movie/578/jaws", wait_until="domcontentloaded")
        tapes.click()
        page.get_by_role("button", name="Go on at 43:20").click()
        expect(page.locator("video")).to_have_attribute("src", "https://archive.org/download/jaws-abc/Jaws%20tape.mp4#t=2600")

        # Saving it writes one small file with that address, in a folder of its own.
        page.get_by_role("button", name="Save to Jellyfin").click()
        expect(page.get_by_label("Title")).to_have_value("Jaws")
        expect(page.get_by_label("Year")).to_have_value("1975")
        page.get_by_text("Stream", exact=True).click()
        page.get_by_role("button", name="Save", exact=True).click()
        page.get_by_role("region", name="Saved").get_by_text("Streaming").wait_for()
        saved, = house.place["movies"].rglob("*.strm")
        assert saved.name == "Jaws (1975).strm" and saved.parent.name == "Jaws (1975) [tmdbid-578]", saved
        assert saved.read_text() == "https://archive.org/download/jaws-abc/Jaws%20tape.mp4\n"
        # Asking twice changes nothing.
        pick = dict(item="jaws-abc", file="Jaws tape.mp4", title="Jaws", year=1975)
        assert home.api("archive/saved", pick)["items"][0]["item"] == "jaws-abc"
        assert len(list(house.place["movies"].rglob("*.strm"))) == 1
        # Only files the Archive lists, and nothing that leads elsewhere.
        for bad, code in ((dict(file="../../etc/passwd"), 404), (dict(item="../x"), 400), (dict(title="../x"), 400), (dict(item="nobody"), 404)):
            home.api("archive/saved", dict(pick, **bad), code)

        # A file someone changed is theirs now.
        text = saved.read_text()
        saved.write_text("https://example.com/mine\n")
        page.get_by_role("button", name="Remove", exact=True).click()
        page.get_by_text("That couldn’t be removed.").wait_for()
        assert saved.exists()
        saved.write_text(text)
        page.get_by_role("button", name="Remove", exact=True).click()
        page.get_by_role("button", name="Save to Jellyfin").wait_for()
        assert not saved.exists() and not saved.parent.exists() and house.place["movies"].exists()

        # A folder that is there already is left alone.
        theirs = house.place["movies"] / "Jaws (1975)"
        theirs.mkdir()
        home.api("archive/saved", pick, 201)
        kept, = house.place["movies"].rglob("*.strm")
        assert kept.parent.name.startswith("Jaws (1975) [Archive-") and not list(theirs.iterdir())
        home.api("archive/saved/%d" % home.api("archive/saved")["items"][0]["id"], code=204, method="DELETE")
        assert theirs.exists()

        # Back leads to the film again.
        page.get_by_role("button", name="Back", exact=True).click()
        page.wait_for_url("**/movie/578/**")

        # The film library: a shelf for every kind, one kind by decade, and films that wait for a decision.
        page.goto("/archive?type=films", wait_until="domcontentloaded")
        noir = page.locator(".fnrow", has=page.get_by_role("heading", name="Film noir"))
        noir.locator(".fnall").click()
        page.wait_for_url("**/archive?type=films&lists=noir")
        page.get_by_label("Decade").select_option("1950")
        page.wait_for_url("**/archive?type=films&lists=noir.1950")
        page.reload(wait_until="domcontentloaded")
        page.get_by_role("heading", name="Film noir · ").wait_for()
        some = home.api("archive/library/browse?genre=noir&decade=1950")
        assert some["total"] > 20 and all(1950 <= f["year"] < 1960 for f in some["items"]), some["total"]
        assert page.evaluate(snug)
        page.get_by_role("button", name="All kinds").click()
        page.get_by_role("button", name="to judge").click()
        page.wait_for_url("**/archive?type=films&lists=judge")
        docket = home.api("archive/library/judge")
        first, second = [f for f in docket if f["allowed"] is None][:2]
        before = home.api("archive/library/browse")["total"]
        item = page.get_by_role("listitem").filter(has=page.get_by_role("button", name=first["title"], exact=True)).first
        item.get_by_role("button", name="Allow").click()
        item.wait_for(state="detached")
        page.get_by_role("listitem").filter(has=page.get_by_role("button", name=second["title"], exact=True)).first.get_by_role("button", name="Leave out").click()
        page.get_by_role("group", name="Decision").get_by_text("Left out").click()
        page.get_by_role("listitem").filter(has_text=second["title"]).wait_for()
        assert page.evaluate(snug)
        said = {f["id"]: f["allowed"] for f in home.api("archive/library/judge")}
        assert said[first["id"]] is True and said[second["id"]] is False and len(said) == len(docket)
        assert home.api("archive/library/browse")["total"] == before + (0 if first.get("minutes", 99) is not None and (first.get("minutes") or 99) < 40 else 1)
        home.api("archive/library/judge", dict(tmdb=[1], allowed=True), 400)

        # A film linked by hand can be watched from its own page.
        page.goto("/movie/10331/night-of-the-living-dead", wait_until="domcontentloaded")
        page.get_by_role("button", name="Watch at the Archive").click()
        page.wait_for_url("**/archive/*iving*ead*")

        # A set becomes a season. The copies are checked, and one that broke off goes on where it was.
        wrong.add("UFO.02.mp4")
        hold.clear()
        page.goto("/archive/ufo", wait_until="domcontentloaded")
        page.get_by_role("button", name="Save to Jellyfin").click()
        expect(page.get_by_label("Title")).to_have_value("UFO")
        page.get_by_label("Year").fill("1970")
        page.get_by_role("button", name="Save 3 episodes · 1 MB").click()
        held = page.get_by_role("region", name="Saved")
        held.get_by_text("Downloading · 0%").wait_for()
        assert page.evaluate(snug) and not list(house.place["shows"].rglob("UFO*"))
        hold.set()

        def rows():
            return {i["number"]: i for i in home.api("archive/saved")["items"]}

        def until(ready, seconds=40):
            for _ in range(seconds * 5):
                if ready(rows()):
                    return rows()
                time.sleep(.2)
            raise AssertionError((rows(), ranges, home.log_text()[-800:]))

        until(lambda r: r[1]["state"] == "ready" and r[2]["why"])
        season = house.place["shows"] / "UFO (1970)" / "Season 01"
        assert (season / "UFO S01E01.mp4").read_bytes() == EPISODES["UFO.01.mp4"]
        assert ("UFO.01.mp4", 0) in ranges and any(n == "UFO.01.mp4" and at > 0 for n, at in ranges), ranges
        # What doesn't match never reaches the library.
        assert not (season / "UFO S01E02.mp4").exists() and "checksum" in rows()[2]["why"]
        wrong.clear()
        home.api("archive/saved/%d" % rows()[2]["id"], {}, 202)
        until(lambda r: all(i["state"] == "ready" for i in r.values()))
        assert sorted(f.name for f in season.iterdir()) == ["UFO S01E0%d.mp4" % n for n in (1, 2, 3)]
        held.get_by_text("3 episodes").wait_for(timeout=9000)
        page.goto("/archive", wait_until="domcontentloaded")
        page.locator('.fnrow', has=page.get_by_role("heading", name="Saved")).get_by_text("3 episodes").first.wait_for()
        # A copy that changed since is not Request's to delete.
        (season / "UFO S01E03.mp4").write_bytes(b"mine")
        page.goto("/archive/ufo", wait_until="domcontentloaded")
        page.get_by_role("button", name="Remove all 3").click()
        page.get_by_text("That couldn’t be removed.").wait_for()
        assert [f.name for f in season.iterdir()] == ["UFO S01E03.mp4"]
        for body, code in ((dict(item="ufo", title="UFO", copy=True, episodes=[dict(file="UFO.01.mp4", season=1, number=1)] * 2), 400),
                           (dict(item="ufo", title="UFO", file="UFO.01.mp4", episodes=[dict(file="UFO.01.mp4", season=1, number=1)]), 400)):
            home.api("archive/saved", body, code)

        # When archive.org is busy, it is left alone for a minute.
        quiet.add("all")
        page.goto("/archive?q=something%20else", wait_until="domcontentloaded")
        page.get_by_text("The Archive didn’t answer.").wait_for()
        before = len(asked)
        page.get_by_role("button", name="Try again").click()
        page.get_by_text("The Archive didn’t answer.").wait_for()
        assert len(asked) == before, asked[before:]
        assert all("github.com/Northcoded/request" in who for _, _, who in asked)
        assert not errors, errors
        browser.close()
print("archive: passed")
