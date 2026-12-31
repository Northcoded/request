"""What comes out later: one page for movies, shows and audiobooks, and an audiobook that arrives by itself on its day.
Run from the repository root after both builds. TMDB, Audible, LibriVox and Audiobookshelf are stand-ins on this computer."""
import json
import sqlite3
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from playwright.sync_api import sync_playwright

import house

day = house.day
asked = []


def book(asin, title, author, out, **more):
    return dict(dict(asin=asin, title=title, authors=[dict(name=author)], release_date=out, language="english", format_type="unabridged",
                     content_type="Product", product_images={"500": "https://m.media-amazon.com/%s.jpg" % asin}), **more)


NEW = book("B000000001", "Zero Margin", "Lee Child", day(20))
BOOKS = [NEW, book("B000000002", "Nobody Knows", "Some One", day(9)), book("B000000003", "Drei", "Lee Child", day(9), language="german"),
         book("B000000004", "Out Already", "Lee Child", day(-9))]
shared = []


class Fake(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def reply(self, value, status=200):
        body = json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        url = urlsplit(self.path)
        q = {k: v[0] for k, v in parse_qs(url.query).items()}
        if url.path == "/1.0/catalog/products/" + NEW["asin"]:
            return self.reply(dict(product=NEW))
        if url.path == "/1.0/catalog/products":
            asked.append(q)
            if q.get("author") == "Ann Leckie":
                return self.reply(dict(products=[book("B000000005", "Radiant Star", "Ann Leckie", day(60)), book("B000000006", "Other", "Ann Lecky", day(60))]))
            if q["products_sort_by"] == "BestSellers":
                return self.reply(dict(products=[book("B000000009", "The Old One", "Lee Child", "2001-01-01")] if q.get("page") == "1" else []))
            return self.reply(dict(products=BOOKS))
        if url.path == "/api/feed/audiobooks/":
            return self.reply(dict(books=shared)) if shared else self.reply(dict(error="none"), 404)
        if url.path == "/api/libraries/books/items":
            return self.reply(dict(total=1, results=[dict(id="one", mediaType="book", media=dict(numAudioFiles=1, metadata=dict(title="Ancillary Justice", authorName="Ann Leckie")))]))
        self.reply({}, 404)


house.movie(11, "Far Star")
house.MOVIES[11].update(release_date=day(-40), release_dates=house.dated((3, day(-40)), (4, day(12))))
house.movie(12, "Next Summer")
house.MOVIES[12].update(release_date=day(90), release_dates=house.dated((3, day(90))))
house.movie(13, "Old Film")
house.MOVIES[13].update(release_date="1984-06-08", release_dates=house.dated((3, "1984-06-08"), (5, day(5))))
house.show(21, "Long Show", 2)
house.SHOWS[21]["seasons"].append(dict(season_number=3, episode_count=4, air_date=day(3)))
house.SHOWS[21].update(status="Returning Series", number_of_seasons=3, next_episode_to_air=dict(season_number=3, episode_number=1, air_date=day(3)),
                       last_episode_to_air=dict(season_number=2, episode_number=4, air_date="2020-01-01"))
house.SHOWS[21]["season/3"] = dict(air_date=day(3), episodes=[dict(episode_number=e, runtime=45, air_date=day(3 + 7 * (e - 1))) for e in range(1, 5)])
house.show(22, "Midway", 1, airing=1)
card = lambda n, title, **more: dict(id=n, title=title, name=title, poster_path="/p%d.jpg" % n, vote_count=100, **more)
house.LISTS["with_release_type=4|5"] = [card(11, "Far Star", release_date=day(-40)), card(13, "Old Film", release_date="1984-06-08")]
house.LISTS["with_release_type=2|3"] = [card(12, "Next Summer", release_date=day(90))]
house.LISTS["discover/tv?air_date"] = [card(21, "Long Show", first_air_date="2019-03-01"), card(22, "Midway", first_air_date="2019-03-01")]

with ThreadingHTTPServer(("127.0.0.1", 0), Fake) as there, tempfile.TemporaryDirectory() as spare, sync_playwright() as pw:
    there.daemon_threads = True
    threading.Thread(target=there.serve_forever, daemon=True).start()
    host = "http://127.0.0.1:%d" % there.server_port
    folders = {k: Path(spare).resolve() / k for k in ("INBOX", "IMPORT_DIR", "STAGING_DIR")}
    for folder in folders.values():
        folder.mkdir()
    with house.household(REQUEST_AUDIBLE_API_URL=host + "/", REQUEST_LIBRIVOX_URL=host, REQUEST_ARCHIVE_URL=host, REQUEST_ENABLE_LAN_QUEUE="true",
                         REQUEST_ENABLE_ACQUISITION="true", REQUEST_ABS_URL=host, REQUEST_ABS_TOKEN="test", REQUEST_ABS_LIBRARY_ID="books",
                         **{"REQUEST_" + k: v for k, v in folders.items()}) as home:
        for _ in range(50):
            if (home.api("library/books", code=None) or {}).get("items"):
                break
            time.sleep(.2)
        # The day at home before the day in theatres. An old film on a new disc isn't news.
        assert [(m["title"], m["day"], m["tag"]) for m in home.api("coming/movie")] == [("Far Star", day(12), "At home"), ("Next Summer", day(90), "In theatres")]
        # A season that begins, not the next episode of one that has.
        assert [(s["title"], s["day"], s["tag"]) for s in home.api("coming/tv")] == [("Long Show", day(3), "Season 3")]
        # By someone with a best seller, or someone from this house. In English, and not out yet.
        books = home.api("coming/book")
        assert [(b["title"], b["day"], b.get("yours", False)) for b in books] == [("Zero Margin", day(20), False), ("Radiant Star", day(60), True)], books
        before = len(asked)
        home.api("coming/book")
        assert len(asked) == before, "Audible is asked once"

        browser = pw.chromium.launch(channel="chromium")
        page = browser.new_page(viewport=dict(width=390, height=844), base_url=home.base)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.on("dialog", lambda d: d.accept())
        page.route("https://**", lambda r: r.abort())
        page.goto("/", wait_until="domcontentloaded")
        row = page.locator(".fnrow", has=page.get_by_role("heading", name="Coming soon"))
        row.get_by_role("button", name="See all").click(timeout=20000)
        page.wait_for_url("**/coming-soon")
        page.get_by_role("heading", name="By authors you have").wait_for()
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")

        def item(title):
            return page.get_by_role("listitem").filter(has_text=title)

        item("Far Star").get_by_role("button", name="Get it when it’s out").click()
        item("Far Star").get_by_role("button", name="Waiting for it").wait_for()
        assert home.shelf(11, "premiere"), home.api("watching")
        item("Far Star").get_by_role("button", name="Waiting for it").click()
        item("Far Star").get_by_role("button", name="Get it when it’s out").wait_for()
        assert not home.shelf(11, "premiere")
        # Following from here takes the new season, and leaves the older ones alone.
        item("Long Show").get_by_role("button", name="Follow").click()
        item("Long Show").get_by_role("button", name="Following").wait_for()
        assert [(w["kind"], w["season"]) for w in home.api("watching") if w["tmdb"] == "21"] == [("subscription", 3)], home.api("watching")
        # The kind is part of the address.
        page.get_by_role("group", name="Kind").get_by_text("Audiobooks").click()
        page.wait_for_url("**/coming-soon?type=book")
        page.reload(wait_until="domcontentloaded")
        item("Zero Margin").get_by_role("button", name="Get it when it’s out").click()
        item("Zero Margin").get_by_text("Request looks for it from then on.").wait_for()
        assert page.get_by_role("listitem").filter(has_text="Far Star").count() == 0

        # Until its day nobody is asked.
        waiting, = home.api("books/wait")
        assert (waiting["title"], waiting["day"], waiting["looking"]) == ("Zero Margin", day(20), False), waiting
        page.goto("/downloads", wait_until="domcontentloaded")
        lot = page.get_by_role("region", name="Waiting for")
        lot.get_by_text("Zero Margin").wait_for()

        def due():
            with sqlite3.connect(next(home.data.glob("*.db")), timeout=20) as db:
                db.execute("UPDATE book_waits SET next_at=0")

        def until(ready):
            for _ in range(200):
                if ready(home.api("books/wait")):
                    return
                time.sleep(.2)
            raise AssertionError((home.api("books/wait"), home.log_text()[-1500:]))

        # It came out today, but nobody has it yet.
        NEW["release_date"] = day(-1)
        due()
        until(lambda w: w[0]["looking"])
        assert home.api("books/wait")[0]["day"] is None
        # A day later someone does. It downloads without another tap.
        shared.append(dict(id="77", title="Zero Margin", language="English", num_sections="1", totaltime="1:00:00", copyright_year="2027", description="",
                           authors=[dict(id="1", first_name="Lee", last_name="Child")], url_iarchive="https://www.archive.org/details/zero", genres=[],
                           sections=[dict(section_number="1", title="One", listen_url="https://www.archive.org/download/zero/one_64kb.mp3", readers=[dict(reader_id="1", display_name="R")])]))
        due()
        until(lambda w: not w)
        assert [j["title"] for j in home.api("queue/jobs")] == ["Zero Margin"]
        # One can also be let go of, and nonsense is refused.
        home.api("books/wait", dict(title="Radiant Star", author="Ann Leckie", asin="B000000005", authorized=True), 201)
        home.api("books/wait/%d" % home.api("books/wait")[0]["id"], code=204, method="DELETE")
        assert home.api("books/wait") == []
        for bad, code in ((dict(title="x", author="y", authorized=False), 403), (dict(title="..", author="y", authorized=True), 400), (dict(title="x", author="y", asin="../x", authorized=True), 400)):
            home.api("books/wait", bad, code)
        assert not errors, errors
        browser.close()
print("coming: passed")
