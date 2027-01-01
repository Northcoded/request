"""A commentary over a film: lined up and played in the browser, and made into a second audio track in Jellyfin. Also stars on any
cover. Run from the repository root after both builds. archive.org and Jellyfin are stand-ins on this computer."""
import hashlib
import subprocess
import tempfile
import time
from pathlib import Path
from urllib.parse import parse_qs, unquote, urlsplit

from playwright.sync_api import expect, sync_playwright

import house


def sound(seconds, pitch, *more):
    with tempfile.TemporaryDirectory() as d:
        to = Path(d) / "x.mp4"
        subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", f"sine=f={pitch}:d={seconds}", *more, "-c:a", "aac", str(to)], check=True)
        return to.read_bytes()


def pitch(path, at):
    """What is heard there, in hertz. Zero when it is silent."""
    raw = subprocess.run(["ffmpeg", "-v", "error", "-ss", str(at), "-t", "1", "-i", str(path), "-ac", "1", "-ar", "8000", "-f", "s16le", "-"], check=True, capture_output=True).stdout
    s = memoryview(raw).cast("h")
    if max(map(abs, s), default=0) < 300:
        return 0
    return sum((s[n] < 0) != (s[n + 1] < 0) for n in range(len(s) - 1)) * 4000 / len(s)


VOICES, FILM = sound(12, 900), sound(20, 300)
state = dict(here=False, refreshed=0)
TITLES = {"jaws-talk": ("Jaws (1975) commentary by A. Director", "audio"), "jaws-two": ("Jaws 2 (1978) audio commentary", "audio"), "jaws-film": ("Jaws (1975)", "movies")}


class Fake(house.Fake):
    def do_GET(self):
        url = urlsplit(self.path)
        q = {k: v[0] for k, v in parse_qs(url.query).items()}
        path = unquote(url.path)
        folder = house.place["movies"] / "Jaws (1975)"
        if path == "/advancedsearch.php":
            say = q["q"]
            if "commentary OR commentaries" in say:
                ids = ["jaws-talk", "jaws-two"]
            elif say.startswith("mediatype:movies AND item_size") and say.count("title:(") == 1:
                ids = ["jaws-film"]
            else:
                ids = []
            return self.reply(dict(response=dict(numFound=len(ids), docs=[dict(identifier=i, title=TITLES[i][0], mediatype=TITLES[i][1], item_size=900_000_000, collection=["opensource"]) for i in ids])))
        if path.startswith("/metadata/") and path.split("/")[2] in TITLES:
            i = path.split("/")[2]
            body = FILM if i == "jaws-film" else VOICES
            return self.reply(dict(metadata=dict(identifier=i, title=TITLES[i][0], mediatype=TITLES[i][1]), files=[
                dict(name=i + (".mp4" if i == "jaws-film" else ".mp3"), format="h.264" if i == "jaws-film" else "VBR MP3", size=str(len(body)), length="7000", height="480", sha1=hashlib.sha1(body).hexdigest())]))
        if path.startswith("/download/jaws-talk/"):
            return self.reply(VOICES, 200, "audio/mpeg")
        if path == "/Items" and q.get("IncludeItemTypes") == "Movie" and state["here"]:
            return self.reply(dict(Items=[dict(Id="film", Path=str(folder / "Jaws (1975).mp4"), ProviderIds=dict(Tmdb="578"))]))
        if path == "/Items" and q.get("ids") == "film":
            tracks = [dict(Type="Audio", Path=str(f)) for f in folder.glob("*.m4a")] if state["refreshed"] else []
            return self.reply(dict(Items=[dict(Id="film", MediaStreams=[dict(Type="Video")] + tracks)]))
        super().do_GET()

    def do_POST(self):
        if urlsplit(self.path).path == "/Items/film/Refresh":
            state["refreshed"] += 1
            return self.reply(b"", 204)
        super().do_POST()


house.Fake = Fake
house.movie(578, "Jaws")
house.MOVIES[578]["release_date"] = "1975-06-20"
with sync_playwright() as pw, house.household(REQUEST_ARCHIVE_URL="PLACE", REQUEST_ENABLE_ARCHIVE="true") as home:
    browser = pw.chromium.launch(channel="chromium")
    page = browser.new_page(viewport=dict(width=390, height=844), base_url=home.base)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.route("https://**", lambda r: r.abort())
    snug = "document.documentElement.scrollWidth<=innerWidth"

    page.goto("/movie/578/jaws", wait_until="domcontentloaded")
    voices = page.get_by_role("region", name="Commentary")
    # The one on the sequel belongs to the sequel.
    expect(voices.get_by_role("listitem")).to_have_count(1, timeout=15000)
    expect(voices.get_by_role("listitem")).to_contain_text("A. Director")
    voices.get_by_text("Jaws isn’t in Jellyfin yet.").wait_for()
    assert page.evaluate(snug)

    # Lining it up is kept, and comes back.
    for _ in range(2):
        voices.get_by_role("button", name="Commentary half a second later").click()
    voices.get_by_role("button", name="Commentary five seconds later").click()
    voices.get_by_text("Starts 6 sec into the film").wait_for()
    for _ in range(40):
        if home.api("commentary/578")["tracks"]:
            break
        time.sleep(.1)
    assert home.api("commentary/578")["tracks"][0] == dict(item="jaws-talk", lag=6.0, state="timed", why=None)

    # Both play here, one over the other.
    voices.get_by_role("button", name="Watch with commentary").click()
    assert "jaws-film" in voices.locator("video").get_attribute("src") and "jaws-talk" in voices.locator("audio").get_attribute("src")
    voices.get_by_role("button", name="Stop").click()
    expect(voices.locator("video")).to_have_count(0)

    # In Jellyfin it is a file beside the film, and the film stays as it is.
    state["here"] = True
    folder = house.place["movies"] / "Jaws (1975)"
    folder.mkdir()
    (folder / "Jaws (1975).mp4").write_bytes(FILM)
    page.reload(wait_until="domcontentloaded")
    voices.get_by_text("Starts 6 sec into the film").wait_for(timeout=15000)
    voices.get_by_role("button", name="Add to Jellyfin").click()
    voices.get_by_text("Pick it under Audio").wait_for(timeout=60000)
    made = folder / "Jaws (1975).Commentary - A Director.m4a"
    assert [f.name for f in sorted(folder.iterdir())] == [made.name, "Jaws (1975).mp4"], list(folder.iterdir())
    assert (folder / "Jaws (1975).mp4").read_bytes() == FILM
    # The film's own sound first, then the voices over it.
    assert 280 < pitch(made, 2) < 320, pitch(made, 2)
    assert 850 < pitch(made, 10) < 950, pitch(made, 10)

    # Moved, and there again.
    voices.get_by_role("button", name="Commentary five seconds earlier").click()
    voices.get_by_role("button", name="Update it in Jellyfin").click()
    for _ in range(300):
        now = home.api("commentary/578")["tracks"][0]
        if now["state"] == "ready" and now["lag"] == 1:
            break
        time.sleep(.2)
    assert 850 < pitch(made, 4) < 950, (pitch(made, 4), now)

    # One that somebody changed stays, and removing takes back what is ours.
    voices.get_by_role("button", name="Remove").click()
    voices.get_by_role("button", name="Add to Jellyfin").wait_for(timeout=15000)
    assert [f.name for f in folder.iterdir()] == ["Jaws (1975).mp4"]
    for bad in (dict(lag=99999), dict(item="../x"), dict(film=""), dict(who="")):
        home.api("commentary/578", dict(dict(item="jaws-talk", film="Jaws", who="A", lag=0), **bad), 400)

    # Stars on any cover, without opening it.
    for n in range(1, 5):
        home.api("my-list", dict(save=True, title=dict(id=f"tmdb:movie:{n}", kind="movie", title=f"Saved film {n}", year=1990 + n, tmdb=str(n))), 204)
    page.goto("/", wait_until="domcontentloaded")
    title, name = "Saved film 2", "tmdb:movie:2"
    tile = page.locator(f'.fnrail[data-row="My list"] .fntile[data-id="{name}"]')
    tile.wait_for(timeout=15000)
    before = page.url
    tile.locator(".qr").click()
    panel = page.locator(".quick")
    panel.get_by_role("button", name="4 stars", exact=True).click()
    panel.wait_for(state="detached")
    expect(tile.locator(".qr.rated")).to_contain_text("4")
    assert title in str(home.api("cinema/for-you")["ratings"])
    assert page.url == before
    # From a keyboard too, and Escape leaves it as it was.
    tile.focus()
    page.keyboard.press("r")
    panel.wait_for()
    box = panel.bounding_box()
    assert box["x"] >= 0 and box["x"] + box["width"] <= 390 and box["y"] >= 0 and box["y"] + box["height"] <= 844, box
    page.keyboard.press("Escape")
    panel.wait_for(state="detached")
    assert tile.evaluate("e=>e===document.activeElement")
    # Hide is in the same place, and can be taken back right there.
    other = page.locator('.fnrail[data-row="Just added"], .fnrail').locator('.fntile[data-id="tmdb:movie:3"]').first
    other.locator(".qr").click()
    panel.get_by_role("button", name="Hide").click()
    gone = page.locator(".gone")
    expect(gone).to_contain_text("Saved film 3")
    assert [h["key"] for h in home.api("hidden")] == ["movie:tmdb:3"]
    gone.get_by_role("button", name="Undo").click()
    gone.wait_for(state="detached")
    assert home.api("hidden") == []
    assert page.evaluate(snug)
    assert not errors, errors
    browser.close()
print("commentary: passed")
