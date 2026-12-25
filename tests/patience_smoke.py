"""Copies TorBox has to download first, movies that aren't out yet, and people who are still watching.
Run from the repository root after both builds. Needs playwright and cryptography."""
import os
import sqlite3
import time

import house
from house import MOVIES, RELEASES, account, arrive, dated, day, deleted, expire, grow, household, magnets, mine, movie, other, play, release, room, searches, sessions, submits
from playwright.sync_api import sync_playwright

soon = dict(cached=False)
rare = movie(1, "Rare Film", dict(tag="1080p.WEB", size=6, seeders=60, **soon))
# The most shared copy hides a program, and the sharpest one is shared by almost nobody.
tricky = movie(2, "Tricky Film",
               dict(tag="1080p.FAKE", size=6, seeders=900, inside=[dict(name="x/Tricky.Film.2024.1080p.mkv", size=6 * 10**9), dict(name="x/codec.exe", size=9)], **soon),
               dict(tag="1080p.TWO", size=6, seeders=2, **soon), dict(tag="720p.GOOD", size=3, seeders=80, **soon))
lonely = movie(3, "Lonely Film", dict(tag="1080p.WEB", size=6, seeders=1, **soon), dict(tag="720p.WEB", size=3, seeders=9, seeds=0, **soon))
house.swarms[lonely[1]]["files"] = None
stuck = movie(4, "Stuck Film", dict(tag="1080p.A", size=6, seeders=90, **soon), dict(tag="1080p.B", size=6, seeders=40, **soon))
busy = movie(5, "Busy Film", dict(tag="1080p.WEB", size=6, seeders=60, **soon))
better = movie(6, "Better Film", ("1080p.WEB", 6, 90), dict(tag="2160p.WEB", size=16, seeders=30, **soon))
unmissed = movie(7, "Unmissed Film", ("1080p.A", 6, 90), dict(tag="1080p.B", size=6, seeders=90, **soon))
seen = movie(8, "Seen Film", ("1080p.WEB", 6, 90))
gone = movie(9, "Gone Film", dict(tag="1080p.WEB", size=6, seeders=60, **soon))
early = movie(11, "Early Film", ("1080p.WEB", 6, 90), release_dates=dated((3, day(-10)), (4, day(40))))
MOVIES[11]["release_date"] = day(-10)
nobody = movie(12, "Nobody Has It")
cinema = movie(13, "Cinema Film", release_dates=dated((3, day(-5))))
MOVIES[13]["release_date"] = day(-5)
sooner = movie(15, "Sooner Film", release_dates=dated((3, day(-30)), (5, day(70))), imdb_id="tt0000015")
MOVIES[15]["release_date"] = day(-30)
RELEASES["tt0000015"] = dict(digital=dict(date=day(9), detail="Apple TV"), physical=dict(date=day(60), formats=["4K", "Blu-ray"], dolby_vision=True, upcoming=True))
late = movie(14, "Late Film", dict(tag="1080p.WEB", size=6, seeders=60, **soon))
house.show(77, "Our Show", 1)
house.cache.pop(house.releases.pop()[1])
parts = ["Our.Show.S01E%02d.1080p.mkv" % n for n in range(1, 5)]
half = release("Our Show", "S01.1080p.HALF", 4, 500, parts[:2], cached=False)
whole = release("Our Show", "S01.1080p.WHOLE", 4, 50, parts, cached=False)

with household(REQUEST_LOST_SECONDS=2, REQUEST_STUCK_SECONDS=4, REQUEST_MDBLIST_API_KEY="mdblist-key") as home, sync_playwright() as pw:
    api, ask, shelf, file_of, until = home.api, home.ask, home.shelf, home.file_of, home.until

    def wish(number):
        """How a request is doing, the way the Downloads page sees it."""
        return next((a for a in api("asks") if a["tmdb"] == str(number)), None)

    def sql(words, *values):
        db = sqlite3.connect(home.data / "request.db", timeout=20)
        with db:
            rows = db.execute(words, values).fetchall()
        db.close()
        return rows

    # ---- TorBox downloads what it doesn't have ----
    got = ask(1)
    assert got["state"] == "waiting" and got["choice"]["wait"] and not got["choice"]["cached"] and got["choice"]["seeders"] == 60, got
    assert got["message"] == "TorBox doesn't have it yet. It's looking for people who share it.", got
    # Public trackers go along. One with a personal key stays here.
    assert submits == [rare[0]] and "udp://tracker.example:1337/announce" in magnets[0] and "passkey" not in magnets[0], magnets
    grow(rare[0], .34)
    got = ask(1, poll=True)
    assert got["progress"] == .34 and got["message"] == "TorBox is downloading it. About 12 minutes left.", got
    # Nobody has the page open any more. The phone hears when it's done.
    grow(rare[0], .8, eta=100)
    until(lambda: wish(1)["progress"] == .8, 45)
    assert wish(1)["message"] == "TorBox is downloading it. About 2 minutes left." and not mine.inbox
    arrive(rare[0])
    until(lambda: mine.inbox, 30)
    assert mine.titles() == ["Rare Film is ready"] and mine.inbox[0]["body"].startswith("2024 · 1080p"), mine.inbox
    assert not other.inbox and wish(1) is None and play(file_of(1)[0]) == 206

    # A program inside, or almost nobody to get it from: neither is worth waiting for.
    got = ask(2)
    assert submits[-1] == tricky[2] and got["choice"]["quality"] == "720p" and got["choice"]["checked"], got
    assert got["notes"] == ["No 1080p copy is ready, so this one is 720p."] if "notes" in got else True
    arrive(tricky[2])
    assert ask(2, poll=True)["state"] == "available"
    got = ask(3, 404)
    assert got["message"] == "No copy is ready to play. 2 releases matched, but TorBox has none of them and too few people share them." and got["later"], got
    assert len(submits) == 2

    # A download that stands still makes room for the next copy, and TorBox isn't left with it.
    ask(4)
    assert submits[-1] == stuck[0]
    grow(stuck[0], .1, state="stalled (no seeds)", speed=0)
    assert ask(4, poll=True)["message"] == "TorBox is downloading it, but nobody shares the rest right now."
    until(lambda: submits[-1] == stuck[1], 60)
    assert deleted[-1] == stuck[0]
    arrive(stuck[1])
    until(lambda: shelf(4), 40)
    until(lambda: "Stuck Film is ready" in mine.titles(), 10)

    # Every slot at TorBox is taken. It starts by itself once there is room.
    room["full"] = True
    got = ask(5)
    assert got["state"] == "waiting" and got["message"].startswith("TorBox is busy with your other downloads."), got
    assert ask(5, poll=True)["phase"] == "line" and busy[0] not in submits
    room["full"] = False
    until(lambda: submits[-1] == busy[0], 45)
    # Changed their mind. TorBox stops as well.
    until(lambda: wish(5))
    api("asks/%d/stop" % wish(5)["id"], post=True)
    assert wish(5) is None and deleted[-1] == busy[0] and not sql("SELECT 1 FROM follows")
    api("asks/999/stop", code=404, post=True)

    # A season: the pack with two episodes missing loses to the whole one, however popular it is.
    got = api("shows/request", dict(tmdb=77, season=1))
    assert submits[-1] == whole and got["choice"]["wait"], got
    arrive(whole)
    assert api("shows/request", dict(tmdb=77, season=1, poll=True))["total"] == 4

    # ---- Somebody is watching ----
    assert ask(6)["choice"]["quality"] == "1080p"
    got = ask(6, next=True, switch=True, quality="2160p")
    assert got["state"] == "waiting" and submits[-1] == better[1], got
    assert [(o["quality"], o["wait"]) for o in got["options"]] == [("2160p", True), ("1080p", False)], got
    old = file_of(6)[0].read_text()
    assert play(file_of(6)[0]) == 206 and shelf(6)["state"] == "available"
    sessions.append(dict(Id="tv", NowPlayingItem=dict(Id=home.item(6)), PlayState=dict(IsPaused=True)))
    arrive(better[1])
    got = ask(6, poll=True)
    assert got["phase"] == "watching" and "nobody is watching" in got["message"], got
    assert file_of(6)[0].read_text() == old and play(file_of(6)[0]) == 206
    got = api("watching/movie/%d/done" % shelf(6)["id"], code=409, post=True)
    assert got["message"] == "Someone is watching it right now. Clear it out when they're done."
    assert file_of(6) and better[1] in [i["hash"] for i in account.values()], "Nothing was dropped"
    sessions.clear()
    got = ask(6, poll=True)
    assert got["state"] == "available" and shelf(6)["quality"] == "2160p" and file_of(6)[0].read_text() != old, got
    # An episode counts for its season.
    sessions.append(dict(Id="tv", NowPlayingItem=dict(Id="ab" * 16, SeasonId=home.item(77, "season").upper())))
    assert "watching it right now" in api("watching/season/%d/done" % shelf(77, "season")["id"], code=409, post=True)["message"]
    sessions.clear()

    # Nobody asked for this one back, so TorBox downloads nothing for it. Asking changes that.
    ask(7)
    expire(unmissed[0], uncache=True)
    until(lambda: (shelf(7)["lost"] or {}).get("why"))
    assert submits[-1] == unmissed[0], "Not without being asked"
    api("watching/movie/%d/again" % shelf(7)["id"], code=202, post=True)
    until(lambda: submits[-1] == unmissed[1], 30)
    arrive(unmissed[1])
    until(lambda: (shelf(7) or dict(lost="between two copies"))["lost"] is None, 60)

    # ---- Not out yet ----
    count = len(searches)
    got = api("movies/wait", dict(title="Early Film", year=2024, tmdb=11, quality="2160p"))
    assert got["message"].startswith("Got it. It's out at home on "), got
    row = shelf(11, "premiere")
    assert row["last"] == day(40) and row["quality"] == "2160p" and row["state"] == "waiting", row
    time.sleep(8)
    assert len(searches) == count and early[0] not in submits, "Whatever is around now is a fake or a cinema recording"
    # The day has come.
    MOVIES[11]["release_dates"] = dated((3, day(-60)), (4, day(0)))
    sql("UPDATE premieres SET next_at=0,created_at=created_at-90000")
    until(lambda: "Early Film is ready" in mine.titles(), 30)
    assert shelf(11, "premiere") is None and shelf(11)["quality"] == "1080p"
    # TMDB only knows the disc. MDBList knows it can be rented before that.
    got = api("movies/wait", dict(title="Sooner Film", year=2024, tmdb=15))["message"]
    assert shelf(15, "premiere")["last"] == day(9) and got.startswith("Got it. It's out at home on "), (got, shelf(15, "premiere"))
    api("watching/premiere/%d/done" % shelf(15, "premiere")["id"], post=True)
    # In theatres, and TMDB has no day for home yet: too early to look.
    assert api("movies/wait", dict(title="Cinema Film", year=2024, tmdb=13))["message"] == "Got it. Request looks for it as soon as it's out at home."
    time.sleep(6)
    assert not [s for s in searches if "cinema" in s.lower()] and shelf(13, "premiere")["last"] is None
    api("watching/premiere/%d/done" % shelf(13, "premiere")["id"], post=True)
    assert shelf(13, "premiere") is None

    # It is out, but nobody has a good copy today. Request looks again tomorrow.
    assert ask(12, 404)["later"]
    assert api("movies/wait", dict(title="Nobody Has It", year=2024, tmdb=12))["message"] == "Got it. Request looks every day until there's a good copy."
    assert wish(12) is None and shelf(12, "premiere")
    count = len(searches)
    time.sleep(6)
    assert len(searches) == count, "It was looked up a moment ago"
    late_one = release("Nobody Has It 2024", "1080p.WEB", 6, 60, cached=False)
    # Prowlarr's answer is remembered for ten minutes, so ask about another year of the same thing.
    sql("UPDATE premieres SET next_at=0,title='Late Film',tmdb=14 WHERE tmdb=12")
    until(lambda: submits[-1] == late[0], 40)
    until(lambda: wish(14) and shelf(14, "premiere") is None, 10)
    arrive(late[0])
    until(lambda: "Late Film is ready" in mine.titles(), 40)
    assert late_one not in submits
    for bad in (dict(title="X", year=2024, tmdb=0), dict(title="X", year=1, tmdb=5), dict(title="X", year=2024, tmdb=5, quality="8K")):
        api("movies/wait", bad, 400)

    # ---- The pages, at phone width ----
    browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"))
    page = browser.new_page(service_workers="block", viewport=dict(width=390, height=844), base_url=home.base)
    page.set_default_timeout(12000)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.route("https://**", lambda r: r.abort())
    ui = page.locator(".fn:not(.desktop, dialog .fn)")

    # It fills the button as it goes, also for someone who opens the page later.
    page.goto("/movie/9/gone-film", wait_until="domcontentloaded")
    ui.get_by_role("button", name="Request movie").click()
    ui.get_by_text("It's looking for people who share it.", exact=False).wait_for()
    grow(gone[0], .4)
    ui.get_by_role("button", name="40%").wait_for()
    page.screenshot(path=os.environ.get("SHOT", str(home.data / "shot.png")))
    page.goto("/movie/9/gone-film", wait_until="domcontentloaded")
    ui.get_by_role("button", name="40%").wait_for()
    ui.get_by_text("TorBox is downloading it. About 12 minutes left.").wait_for()
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    # Stop is on the Downloads page.
    page.goto("/downloads", wait_until="domcontentloaded")
    going = page.locator("section[aria-labelledby=lot-going] .reel").filter(has_text="Gone Film")
    going.get_by_text("40%").wait_for()
    going.get_by_role("button", name="Stop getting Gone Film").click()
    going.wait_for(state="detached")
    assert deleted[-1] == gone[0]

    # In theatres: one tap waits for it, another stops.
    page.goto("/movie/13/cinema-film", wait_until="domcontentloaded")
    ui.get_by_text("It’s only in theatres so far. Early copies are often fakes.").wait_for()
    ui.get_by_role("button", name="Look now").wait_for()
    ui.get_by_role("button", name="Get it when it’s out").click()
    ui.get_by_role("button", name="Waiting for it").wait_for()
    ui.get_by_text("Got it. Request looks for it as soon as it's out at home.").wait_for()
    page.screenshot(path=os.environ.get("SHOT2", str(home.data / "shot2.png")))
    page.goto("/downloads", wait_until="domcontentloaded")
    waits = page.locator("section[aria-labelledby=lot-waiting] .reel").filter(has_text="Cinema Film")
    waits.get_by_text("Request looks for it as soon as it’s out at home.").wait_for()
    waits.get_by_role("button", name="Stop waiting for Cinema Film").click()
    waits.wait_for(state="detached")

    # Nothing found: keep looking, from the movie's own page or from Downloads.
    page.goto("/movie/3/lonely-film", wait_until="domcontentloaded")
    ui.get_by_role("button", name="Request movie").click()
    ui.get_by_text("too few people share them", exact=False).wait_for()
    ui.get_by_role("button", name="Keep looking").wait_for()
    page.goto("/downloads", wait_until="domcontentloaded")
    page.get_by_role("button", name="Keep looking for Lonely Film").click()
    page.locator("section[aria-labelledby=lot-waiting] .reel").filter(has_text="Lonely Film").get_by_text("Request looks every day", exact=False).wait_for()
    assert wish(3) is None and shelf(3, "premiere")
    page.goto("/movies", wait_until="domcontentloaded")
    ui.get_by_role("heading", name="Waiting until they’re out").wait_for()
    assert not errors, errors
    browser.close()

    home.keeps_secrets()
    print("Patience smoke passed: slow copies, contents, stuck, queue, stop, seasons, watching, unasked, release days, keep looking, pages")
