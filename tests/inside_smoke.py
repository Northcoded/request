"""What is on a tape: the uploader's notes at once, and a better line from Ollama, unless it makes something up.
Run from the repository root after both builds. archive.org and Ollama are stand-ins on this computer."""
import json
from urllib.parse import parse_qs, urlsplit

from playwright.sync_api import expect, sync_playwright

import house

TAPES = {
    "elvira": ("MTV HALLOWEEN SPECIAL 1984 WITH GUEST VJ ELVIRA WOC 5 HOURS", "Elvira cuts a pumpkin with a chainsaw. Videos by Devo and The Specials. Credit to the original uploader!"),
    "minds": ("They Live on Monstervision", "Joe Bob Briggs talks about sunglasses and wrestling during the breaks. https://example.com"),
    "bare": ("The Green Slime TBS WOC 1988 10 15", None),
}
SAID = {"elvira": dict(title="MTV Halloween with Elvira", text="Elvira cuts a pumpkin with a chainsaw between Devo videos."),
        "minds": dict(title="They Live", text="John Carpenter talks about sunglasses and wrestling with Joe Bob Briggs.")}
written, looked = [], []


class Fake(house.Fake):
    def do_GET(self):
        url = urlsplit(self.path)
        if url.path == "/advancedsearch.php":
            q = parse_qs(url.query)["q"][0]
            if q.startswith("identifier:("):
                looked.append(q)
            rows = [dict(identifier=i, title=t, mediatype="movies", year="1988", item_size=900_000_000, collection=["vhsvault"], **(dict(description=d) if d else {}))
                    for i, (t, d) in TAPES.items()]
            return self.reply(dict(response=dict(numFound=len(rows), docs=rows)))
        if url.path.startswith("/metadata/"):
            return self.reply({})
        if url.path == "/api/tags":
            return self.reply(dict(models=[dict(name="embeddinggemma:latest"), dict(name="writer:8b")]))
        super().do_GET()

    def do_POST(self):
        if urlsplit(self.path).path == "/api/chat":
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            asked = body["messages"][1]["content"]
            item = next(i for i, (t, _) in TAPES.items() if t in asked)
            written.append((item, body["model"], asked))
            return self.reply(dict(message=dict(content=json.dumps(SAID[item]))))
        super().do_POST()


house.Fake = Fake
with sync_playwright() as pw, house.household(REQUEST_ARCHIVE_URL="PLACE", REQUEST_ENABLE_ARCHIVE="true", REQUEST_OLLAMA_URL="PLACE") as home:
    browser = pw.chromium.launch(channel="chromium")
    page = browser.new_page(viewport=dict(width=390, height=844), base_url=home.base)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.route("https://**", lambda r: r.abort())
    page.goto("/archive?q=anything", wait_until="domcontentloaded")
    tile = lambda item: page.locator(f'[data-id="archive:{item}"]').first

    # The notes come at once, without the links and the thanks. A tape without notes says what its name says.
    expect(tile("minds").locator(".told")).to_have_text("Joe Bob Briggs talks about sunglasses and wrestling during the breaks.")
    expect(tile("bare").locator("strong")).to_have_text("The Green Slime")
    expect(tile("bare").locator(".told")).to_have_text("As TBS showed it on October 15, 1988, commercials and all.")
    # Then the better line, and a name that doesn't shout.
    expect(tile("elvira").locator(".told")).to_have_text(SAID["elvira"]["text"], timeout=25000)
    expect(tile("elvira").locator("strong")).to_have_text("MTV Halloween with Elvira")
    assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")

    # Somebody who isn't in the notes was in the answer, twice, so the notes stay and nobody asks again.
    home.until(lambda: [w[0] for w in written].count("minds") == 2)
    page.reload(wait_until="domcontentloaded")
    expect(tile("minds").locator(".told")).to_have_text("Joe Bob Briggs talks about sunglasses and wrestling during the breaks.")
    expect(tile("elvira").locator(".told")).to_have_text(SAID["elvira"]["text"])
    assert sorted(w[0] for w in written) == ["elvira", "minds", "minds"], written
    assert {w[1] for w in written} == {"writer:8b"} and "example.com" not in str(written) and "Credit" not in str(written)
    assert len(looked) == 1, looked

    # The two places to go say what is in them.
    page.goto("/archive", wait_until="domcontentloaded")
    page.get_by_role("button", name="Drive-in night").get_by_text("snack bar ads").wait_for()
    page.get_by_role("button", name="Cinemania ’95").get_by_text("19,667 movies").wait_for()
    assert page.request.post("/api/v1/archive/inside", data=dict(items=["../x"])).status == 400
    assert not errors, errors
print("Tapes: notes at once, better lines from home, nothing made up.")
