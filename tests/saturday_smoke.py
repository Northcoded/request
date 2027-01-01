"""Horror hosts with the films they showed, recordings that wait to be judged, and serials that open a chapter every Saturday.
Run from the repository root after both builds. archive.org and Jellyfin are stand-ins on this computer."""
import json
import sqlite3
import time
from pathlib import Path
from urllib.parse import unquote, urlsplit

from playwright.sync_api import expect, sync_playwright

import house

SERIAL = next(s for s in json.loads(Path("src/archive/serials.json").read_text()) if s["id"] == "flash-gordon-1936")
HOSTS = json.loads(Path("src/archive/hosts.json").read_text())


class Fake(house.Fake):
    def do_GET(self):
        path = unquote(urlsplit(self.path).path)
        if path.startswith("/metadata/"):
            item = path.split("/")[2]
            # The Archive made versions of its own, and the app prefers those.
            files = [dict(name=c["file"].rsplit(".", 1)[0] + ".ia.mp4", format="h.264 IA", size=str(c["bytes"]), length=str(c["seconds"]), sha1=c["sha1"], source="derivative")
                     for c in SERIAL["chapters"] if c["item"] == item]
            return self.reply(dict(metadata=dict(identifier=item, title="Flash Gordon", mediatype="movies"), files=files))
        if path.startswith("/advancedsearch.php"):
            return self.reply(dict(response=dict(numFound=0, docs=[])))
        super().do_GET()


house.Fake = Fake
with sync_playwright() as pw, house.household(REQUEST_ARCHIVE_URL="PLACE", REQUEST_ENABLE_ARCHIVE="true") as home:
    browser = pw.chromium.launch(channel="chromium")
    page = browser.new_page(viewport=dict(width=390, height=844), base_url=home.base)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.on("dialog", lambda d: d.accept())
    page.route("https://**", lambda r: r.abort())
    snug = "document.documentElement.scrollWidth<=innerWidth"

    # Every host has a shelf, and all of theirs behind it.
    page.goto("/archive", wait_until="domcontentloaded")
    page.get_by_role("radio", name="Horror hosts").click()
    page.locator('.fnrail[data-row="Svengoolie"] .fntile').first.wait_for()
    assert page.evaluate(snug)
    page.get_by_role("button", name="All ").first.click()
    page.get_by_role("heading", name="Svengoolie · ").wait_for()
    page.get_by_role("searchbox", name="Find a film").fill("black cat")
    expect(page.locator(".fntile").first).to_contain_text("The Black Cat")
    # Nothing disappears: what is doubtful waits for someone to decide.
    doubtful = [h for h in HOSTS if "ask" in h]
    page.get_by_role("button", name="All hosts").click()
    page.get_by_role("button", name=f"{len(doubtful):,} to judge").click()
    judge = page.get_by_role("region", name="To judge")
    first = judge.get_by_role("listitem").first
    title = first.locator("strong").inner_text()
    host = home.api("archive/hosts/svengoolie")["total"]
    first.get_by_role("button", name="Allow").click()
    judge.get_by_role("radio", name="Allowed").click()
    expect(judge.get_by_role("listitem")).to_have_count(1)
    expect(judge.locator("li strong")).to_have_text(title)
    # The page shows the decision at once, and saves it meanwhile.
    home.until(lambda: home.api("archive/hosts/svengoolie")["total"] == host + 1)
    assert home.api("archive/hosts")["waiting"] == len(doubtful) - 1
    home.api("archive/hosts/judge", dict(items=["nobody-knows-this"], allowed=True), 400)
    assert page.evaluate(snug)
    page.go_back()

    # A serial: one chapter now, the next on a Saturday.
    page.goto("/archive", wait_until="domcontentloaded")
    page.get_by_role("radio", name="Serials").click()
    page.locator('.fnrail[data-row="1930s"] .fntile').filter(has_text="Flash Gordon").first.click()
    chapters = page.get_by_role("list", name="Chapters").get_by_role("listitem")
    expect(chapters).to_have_count(13)
    page.get_by_role("button", name="Start the serial").click()
    expect(chapters.nth(1)).to_contain_text("Saturday")
    assert chapters.nth(1).get_by_role("button").count() == 0, "A closed chapter can't be played"
    assert page.evaluate(snug)
    at = home.api("archive/serials/flash-gordon-1936")
    assert at["chapters"][1]["url"] is None and time.gmtime(at["watching"]["due"]).tm_wday == 5
    page.get_by_role("button", name="Play chapter 1", exact=True).first.click()
    show = page.get_by_role("dialog", name="The show")
    assert "archive.org/download/" in show.locator("video").get_attribute("src")
    page.keyboard.press("Escape")
    show.wait_for(state="detached")
    page.get_by_role("button", name="Chapter 1 was seen").click()
    page.get_by_role("button", name="Chapter 1 was not seen").wait_for()
    home.api("archive/serials/flash-gordon-1936", dict(chapter=2, seen=True), 400)

    def until(ready, seconds=45):
        for _ in range(seconds * 5):
            if ready():
                return
            time.sleep(.2)
        raise AssertionError((home.api("archive/serials/flash-gordon-1936"), home.log_text()[-900:]))

    # Its Saturday comes, and however long the server was off, one chapter opens.
    with sqlite3.connect(home.data / "request.db", timeout=20) as db:
        db.execute("UPDATE serials SET due=due-40*86400")
    until(lambda: home.api("archive/serials/flash-gordon-1936")["watching"]["open"] == 2)
    page.reload(wait_until="domcontentloaded")
    page.get_by_role("button", name="Play chapter 2", exact=True).first.wait_for()
    # In Jellyfin it is a show with a season.
    season = house.place["shows"] / "Flash Gordon (1936)" / "Season 01"
    page.get_by_role("button", name="Put it in Jellyfin").click()
    until(lambda: len(list(season.glob("*.strm"))) == 2)
    assert ".ia.mp4" in (season / "Flash Gordon S01E02.strm").read_text()
    page.get_by_role("button", name="Open every chapter").click()
    until(lambda: len(list(season.glob("*.strm"))) == 13)
    page.get_by_role("button", name="All serials").click()
    mine = page.get_by_role("region", name="Watching")
    expect(mine.get_by_role("listitem")).to_have_count(1)
    expect(mine).to_contain_text("Chapter 2 is open")
    mine.get_by_role("button").click()
    page.get_by_role("button", name="Stop", exact=True).click()
    page.get_by_role("button", name="Start the serial").wait_for()
    assert not home.api("archive/serials")["watching"] and len(list(season.glob("*.strm"))) == 13
    home.api("archive/serials/no-such-serial", dict(jellyfin=False), 404)
    assert not errors, errors
    browser.close()
print("saturday: passed")
