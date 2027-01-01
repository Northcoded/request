"""What goes with a film: films inside tapes, shelves, a decision, a game and a script, and the previews of the film's own rental tape.
Run from the repository root after both builds. archive.org is a stand-in on this computer."""
import json
from pathlib import Path
from urllib.parse import quote, unquote, urlsplit

from playwright.sync_api import expect, sync_playwright

import house


def lines(kind):
    return [json.loads(x) for x in Path(f"src/archive/finds/{kind}.jsonl").read_text().splitlines()]


DUMB, TBS = 8467, "woc-movies-1997"
TAPE = next(t for t in lines("tape") if t["item"] == TBS and DUMB in t["films"])
OPENING = next(o for o in lines("opening") if DUMB in o.get("films", []) and o["shelf"] == "VHS")
GAME = next(g for g in lines("game") if "ask" not in g and g["shelf"] == "PC")
SCRIPT = lines("script")[0]


class Fake(house.Fake):
    def do_GET(self):
        path = unquote(urlsplit(self.path).path)
        if path.startswith("/metadata/"):
            item = path.split("/")[2]
            kind = "software" if item == GAME["item"] else "texts" if item == SCRIPT["item"] else "movies"
            names = [TAPE["file"], "[1997-02-06] Moving Violations.mp4"] if item == TBS else ["opening.mp4"] if kind == "movies" else []
            files = [dict(name=n, format="h.264", size="5000000", length="90" if n == "opening.mp4" else "7800", sha1="a" * 40, source="original") for n in names]
            return self.reply(dict(metadata=dict(identifier=item, title="Set of " + item, mediatype=kind, **({"emulator": "dosbox"} if kind == "software" else {})), files=files))
        if path.startswith("/advancedsearch.php"):
            return self.reply(dict(response=dict(numFound=0, docs=[])))
        super().do_GET()


house.Fake = Fake
with sync_playwright() as pw, house.household(REQUEST_ARCHIVE_URL="PLACE", REQUEST_ENABLE_ARCHIVE="true") as home:
    # The lists go in piece by piece, so that nothing else waits for them. The cuts are last.
    home.until(lambda: any(k["kind"] == "cut" and k["total"] == len(lines("cut")) for k in home.api("archive/finds/all")))
    browser = pw.chromium.launch(channel="chromium")
    page = browser.new_page(viewport=dict(width=390, height=844), base_url=home.base)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.route("https://**", lambda r: r.abort())
    snug = "document.documentElement.scrollWidth<=innerWidth"

    # Everything about one film, by its number.
    dumb = home.api(f"archive/finds?tmdb={DUMB}")
    own = next(t for t in dumb["tape"] if t["file"] == TAPE["file"])
    assert own["tag"] == "TBS · September 21, 1997" and dumb["opening"] and dumb["script"]
    # A search finds it in the middle of a set nobody named after it.
    found = home.api("archive/search?" + "q=dumb%20and%20dumber&kind=taped&page=1")
    assert any(i["file"] == TAPE["file"] for i in found["items"]) and found["total"] >= 1
    home.api("archive/finds/nothing", code=404)
    home.api("archive/finds/tape/shelf/nothing", code=404)

    # From the tiles to one film.
    page.goto("/archive", wait_until="domcontentloaded")
    page.get_by_role("radio", name="Movie extras").click()
    page.get_by_role("button", name="Taped off TV").click()
    rail = page.locator('.fnrail[data-row="TBS"]')
    rail.locator(".fntile").first.wait_for()
    assert page.evaluate(snug)
    page.goto("/archive?type=extras&lists=tape.tbs", wait_until="domcontentloaded")
    page.get_by_role("searchbox", name="Find a title").fill("dumb")
    expect(page.locator(".fntile")).to_have_count(1)
    page.locator(".fntile").first.click()
    page.get_by_role("heading", name="Dumb and Dumber (1994)").wait_for()
    # It opens at the right film of the set, and stays there when the page is loaded again.
    page.reload(wait_until="domcontentloaded")
    page.get_by_role("button", name="Watch").click()
    assert quote(TAPE["file"].split(" ")[2]) in page.locator("video").get_attribute("src")
    assert page.evaluate(snug)

    # A doubtful one joins the shelf once somebody says so.
    doubtful = next(t for t in lines("tape") if "ask" in t)
    waiting = home.api("archive/finds/tape")["waiting"]
    assert doubtful["item"] not in {i["id"][8:] for i in home.api(f"archive/finds?tmdb={doubtful['films'][0]}").get("tape", [])}
    home.api("archive/finds/judge", dict(items=[doubtful["item"]], allowed=True), 204)
    assert home.api("archive/finds/tape")["waiting"] == waiting - 1
    assert doubtful["item"] in {i["id"][8:] for i in home.api(f"archive/finds?tmdb={doubtful['films'][0]}")["tape"]}
    home.api("archive/finds/judge", dict(items=["nobody-knows-this"], allowed=True), 400)
    page.goto("/archive?type=extras&lists=tape.judge", wait_until="domcontentloaded")
    page.get_by_role("region", name="To judge").get_by_role("listitem").first.wait_for()

    # Games and scripts open inside the app.
    for it, name in ((GAME, "Play"), (SCRIPT, "Read")):
        page.goto("/archive/" + it["item"], wait_until="domcontentloaded")
        page.get_by_role("button", name=name, exact=True).click()
        assert page.locator("dialog.embed iframe").get_attribute("src") == "https://archive.org/embed/" + it["item"]
        page.get_by_role("button", name="Close").click()
        expect(page.locator("dialog.embed iframe")).to_have_count(0)

    # Before the film comes what was on its own tape, and not two strange trailers.
    night = home.api(f"drive-in/program?title=Dumb%20and%20Dumber&year=1994&tmdb={DUMB}")
    kinds = [p["kind"] for p in night["program"]]
    assert "opening" in kinds and "trailer" not in kinds, kinds
    assert night["choices"]["opening"][0]["title"] == "Dumb and Dumber on VHS"
    assert "trailer" in [p["kind"] for p in home.api("drive-in/program?title=Vertigo&year=1958")["program"]]
    assert home.api("archive/finds/covers")
    assert not errors, errors
    browser.close()
print("Films inside tapes, shelves, decisions, games, scripts and rental previews passed")
