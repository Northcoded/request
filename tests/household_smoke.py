"""What the whole house shares: one My list, the season after the one you finished, and word when something breaks.
Run from the repository root after both builds. Needs playwright and cryptography."""
import json
import os
import re

import house
from house import down, file_of_season, household, mine, movie, names, other, sessions, submits, views
from playwright.sync_api import sync_playwright

movie(1, "First Film", ("1080p.WEB", 6, 90))
movie(2, "Second Film", ("1080p.WEB", 6, 90))
serial = house.show(77, "Our Show", 3, airing=3)
house.show(78, "Short Show", 1)

with household(REQUEST_WATCHED_SECONDS=1, REQUEST_ALARM_SECONDS=1, REQUEST_LOST_SECONDS=3600) as home, sync_playwright() as pw:
    api, shelf, until = home.api, home.shelf, home.until

    # ---- My list ----
    first = dict(id="tmdb:movie:1", kind="movie", title="First Film", year=2024, tmdb="1", genreIds=[18], poster="https://image.tmdb.org/t/p/w500/a.jpg")
    assert api("my-list") == []
    api("my-list", dict(title=dict(first, link="http://private/"), save=True), 204)
    api("my-list", dict(title=first, save=True), 204)
    api("my-list", dict(title=dict(first, id="tmdb:movie:2", title="Second Film", tmdb="2"), save=True), 204)
    assert [i["title"] for i in api("my-list")] == ["Second Film", "First Film"] and "private" not in json.dumps(api("my-list"))
    for bad in (dict(first, kind="book"), dict(first, title=""), dict(first, tmdb="x"), dict(first, poster="https://elsewhere.example/a.jpg"), dict(first, overview="a" * 9000)):
        api("my-list", dict(title=bad, save=True), 400)
    api("my-list", dict(title=first, save=False), 204)
    assert [i["title"] for i in api("my-list")] == ["Second Film"]

    browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"))
    errors = []

    def phone(before=""):
        page = browser.new_context(service_workers="block", viewport=dict(width=390, height=844), base_url=home.base).new_page()
        page.set_default_timeout(12000)
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route("https://**", lambda r: r.abort())
        if before:
            page.add_init_script("if(!sessionStorage.been){sessionStorage.been=1;localStorage.setItem('request.shelf.v1',%s)}" % json.dumps(before))
        return page, page.locator(".fn:not(.desktop, dialog .fn)")

    # One phone kept a list of its own before. It moves in, and both phones show the same.
    old, old_ui = phone(json.dumps({"movie:tmdb:1": first, "movie:tmdb:2": dict(first, id="tmdb:movie:2", title="Second Film", tmdb="2"), "jf:x": dict(id="jf:x", kind="tv", title="Home Video")}))
    old.goto("/my-list", wait_until="domcontentloaded")
    until(lambda: len(api("my-list")) == 3)
    assert [i["title"] for i in api("my-list")] == ["Home Video", "First Film", "Second Film"]
    old.wait_for_function("localStorage.getItem('request.shelf.v1')===null")
    new, ui = phone()
    new.goto("/movie/1/first-film", wait_until="domcontentloaded")
    ui.get_by_role("button", name="Saved").click()
    ui.get_by_role("button", name="My list", exact=True).and_(new.locator(".fnoutline")).wait_for()
    until(lambda: len(api("my-list")) == 2)
    old.reload(wait_until="domcontentloaded")
    shelf_of = old_ui.locator(".fntile")
    shelf_of.filter(has_text="Second Film").first.wait_for()
    assert shelf_of.filter(has_text="First Film").count() == 0 and len(api("my-list")) == 2, "It doesn't come back"
    # The server says no: the button goes back to what is true.
    new.route("**/api/v1/my-list", lambda r: r.fulfill(status=500) if r.request.method == "POST" else r.continue_())
    ui.get_by_role("button", name="My list", exact=True).and_(new.locator(".fnoutline")).click()
    ui.get_by_text("My list couldn’t be changed.", exact=False).wait_for()
    assert ui.get_by_role("button", name="Saved").count() == 0
    new.unroute("**/api/v1/my-list")
    # A tap counts even when the app is gone a moment later.
    ui.get_by_role("button", name="My list", exact=True).and_(new.locator(".fnoutline")).click()
    new.goto("about:blank")
    until(lambda: [i["title"] for i in api("my-list")][0] == "First Film")
    api("my-list", dict(title=first, save=False), 204)

    # ---- The next season ----
    def finish(tmdb, season):
        """Somebody saw every episode."""
        row = next(w for w in api("watching") if w["kind"] == "season" and w["tmdb"] == str(tmdb) and w["season"] == season)
        item = re.search(r"id=(\w+)", row["link"])[1]
        names[item] = dict(Type="Season")
        views[item] = dict(Played=True, UnplayedItemCount=0, PlayedPercentage=100)
        return until(lambda: next((w for w in api("watching") if w["id"] == row["id"] and w["kind"] == "season" and w["watched"]), None))

    api("shows/request", dict(tmdb=77, season=1, quality="1080p"))
    row = finish(77, 1)
    assert row["next"] == dict(season=2, finished=True), row
    until(lambda: any(m["title"] == "Finished with Our Show, season 1?" for m in mine.inbox))
    assert mine.inbox[-1]["body"] == "Tap to go on to season 2, clear it out or keep it.", mine.inbox[-1]
    # Not while someone is still at it.
    sessions.append(dict(Id="tv", NowPlayingItem=dict(Id="a" * 32, SeasonId=home.item(77, "season"))))
    api("watching/season/%d/next" % row["id"], code=409, post=True)
    sessions.clear()
    assert shelf(77, "season")["season"] == 1 and submits[-1] == serial[0]
    new.goto("/", wait_until="domcontentloaded")
    new.get_by_role("button", name="Get season 2 of Our Show").wait_for()
    new.screenshot(path=os.environ.get("SHOT", str(home.data / "shot.png")))
    assert new.evaluate("document.documentElement.scrollWidth <= innerWidth")
    new.get_by_role("button", name="Get season 2 of Our Show").click()
    new.get_by_text("Our Show: Season 1 is cleared out, and season 2 is on its way.").wait_for()
    until(lambda: submits[-1] == serial[1] and (shelf(77, "season") or {}).get("state") == "available")
    assert shelf(77, "season")["season"] == 2 and house.deleted[-1] == serial[0] and not file_of_season(77, 1)
    # The third one is still on the air, so it waits for the finale.
    row = finish(77, 2)
    assert row["next"] == dict(season=3, finished=False), row
    got = api("watching/season/%d/next" % row["id"], post=True)
    assert got["message"] == "Season 2 is cleared out. Season 3 comes once its last episode is out.", got
    assert shelf(77, "season") is None and shelf(77, "finale")["season"] == 3
    # Nothing comes after a show's only season.
    api("shows/request", dict(tmdb=78, season=1))
    row = finish(78, 1)
    assert "next" not in row
    api("watching/season/%d/next" % row["id"], code=409, post=True)
    assert shelf(78, "season")

    # ---- Something broke ----
    health=api("health")
    assert health["database"] and {w["name"] for w in health["workers"]} == {
        "requests","subscriptions","alerts","repairs","catalogue", "recommendations", "plot embeddings",
        "story characteristics"}, health
    assert all(w["restarts"] == 0 for w in health["workers"]), health
    assert [c["message"] for c in api("checks") if c["name"] == "Prowlarr"] == ["Connected. All 1 of your indexers are ready."]
    def alarms(p):
        return [m["title"] for m in p.inbox if m["tag"] == "alarm"]
    assert not alarms(mine)
    down.add("jellyfin")
    until(lambda: alarms(mine))
    degraded=api("health")
    assert degraded["status"]=="degraded" and "Jellyfin" in degraded["degradedServices"], degraded
    assert alarms(mine) == alarms(other) == ["Jellyfin is not working"], alarms(mine)
    assert "reach Jellyfin" in mine.inbox[-1]["body"] or "unexpected answer" in mine.inbox[-1]["body"], mine.inbox[-1]
    assert mine.inbox[-1]["url"] == "/settings"
    down.add("torbox")
    until(lambda: len(alarms(mine)) == 2)
    assert alarms(mine)[1] == "TorBox is not working"
    down.clear()
    until(lambda: len(alarms(mine)) == 3)
    assert not api("health")["degradedServices"]
    assert alarms(mine)[2] == "TorBox and Jellyfin are working again", alarms(mine)
    # Someone who wants to hear everything spares the others.
    api("push", other.subscription(house.place["host"], everything=True))
    down.add("torbox")
    until(lambda: len(alarms(other)) == 4)
    assert len(alarms(mine)) == 3
    down.clear()

    assert not errors, errors
    browser.close()
    home.keeps_secrets()
    print("Household smoke passed: shared list, moving in, next season, finale, outages")
