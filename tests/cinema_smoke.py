"""Isolated Friday Night browser test. Run from the repository root after both builds."""
import json
import os
import socket
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit
from urllib.request import urlopen

from playwright.sync_api import sync_playwright


class Jelly(BaseHTTPRequestHandler):
    release_later_page = threading.Event()

    def do_GET(self):
        assert self.headers["Authorization"] == 'MediaBrowser Token="fixture-secret"'
        assert "X-Emby-Token" not in self.headers
        if self.path.startswith("/Items/"+"a"*32+"/Images/Primary?"):
            self.send_response(200)
            self.send_header("Content-Type","image/jpeg")
            self.end_headers()
            self.wfile.write(bytes([255,216,255,217]))
            return
        assert self.path.startswith("/Items?")
        query = parse_qs(urlsplit(self.path).query)
        start = int(query["StartIndex"][0])
        limit = int(query["Limit"][0])
        search = "SearchTerm" in query
        rows = [] if search else [dict(Id="bad", Type="Movie")] * min(limit, 601-start)
        if not search:
            if start == 0:
                rows[0] = dict(Id="a"*32, Type="Movie", Name="Local film", ProviderIds={"Tmdb": "7"})
            elif start == 100:
                assert query["Fields"] == ["ProviderIds"]
                # A series may share a TMDB number with a movie. It is not that movie.
                rows[0] = dict(Id="c"*32, Type="Series", Name="Different series",
                               ProviderIds={"Tmdb": "11"})
            elif start == 600:
                assert query["Fields"] == ["ProviderIds"]
                self.release_later_page.wait(12)
                rows[0] = dict(Id="b"*32, Type="Movie", Name="Translated library title",
                               ProviderIds={"Tmdb": "11"})
        self.send_response(200)
        self.end_headers()
        self.wfile.write(json.dumps(dict(Items=rows, TotalRecordCount=0 if search else 601)).encode())


def fixture(route):
    series = "series" in route.request.url
    kind = "tv" if series else "movie"
    rows = [dict(id="tmdb:"+kind+":7", tmdb="7", kind=kind,
                 title="New series" if series else "Local film"),
            dict(id="tmdb:"+kind+":9", tmdb="9", kind=kind, year=2024, title="Friday special",
                 overview="A long story about a quiet town. "*14 + "And that is the end.")]
    if route.request.url.endswith("/comedy"):
        rows.append(dict(id="tmdb:movie:11", tmdb="11", kind="movie", title="Deep cut"))
    route.fulfill(json=rows)


with tempfile.TemporaryDirectory() as tmp, sync_playwright() as pw, ThreadingHTTPServer(("127.0.0.1", 0), Jelly) as jf:
    threading.Thread(target=jf.serve_forever, daemon=True).start()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        addr = "127.0.0.1:%d" % sock.getsockname()[1]
    env = {k:v for k,v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_BIND=addr, REQUEST_AUTH="off", REQUEST_DATA_DIR=tmp,
               REQUEST_ENABLE_CINEMA="true", REQUEST_ENABLE_ARCHIVE="false", REQUEST_JELLYFIN_API_KEY="fixture-secret",
               REQUEST_JELLYFIN_URL="http://127.0.0.1:%d" % jf.server_port)
    app = subprocess.Popen(["target/debug/request"], env=env)
    try:
        base = "http://"+addr
        for _ in range(80):
            try:
                with urlopen(base+"/api/v1/cinema/library", timeout=2) as r:
                    raw = r.read()
                break
            except OSError:
                time.sleep(.1)
        else:
            raise RuntimeError("Cinema did not start")
        assert b"fixture-secret" not in raw and len(json.loads(raw)["items"]) == 1
        with urlopen(base+"/api/v1/cinema/art/"+"a"*32+"/Primary",timeout=2) as art:
            assert art.read()==bytes([255,216,255,217])
        browser = pw.chromium.launch()
        page = browser.new_page(service_workers="block")
        page.set_default_timeout(6000)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route("**/api/v1/cinema/discover/**", fixture)
        def shelf(route):
            new = "shelf=new" in route.request.url
            route.fulfill(json=[
                dict(key="/works/OL1W",title="Modern fixture",author_name=["Alex Reader"],cover_i=22,first_publish_year=2023),
                dict(key="/works/OL2W",title="Old fixture",author_name=["Sam"],cover_i=33,first_publish_year=1891),
            ] + ([dict(key="/works/OL3W",title="New fixture",author_name=["Casey"],cover_i=44,first_publish_year=2026)] if new else []))
        page.route("**/api/v1/books/browse?*", shelf)
        page.route("https://**", lambda route: route.abort())
        page.route("**/api/v1/debrid/capabilities", lambda r:r.fulfill(json={"stream_poc":True}))
        page.route("**/api/v1/checks", lambda r:r.fulfill(json=[dict(name="TorBox",state="ok",message="Connected."),
            dict(name="OMDb ratings",state="bad",message="No key reached Request.")]))
        page.route("**/api/v1/debrid/transfers", lambda r:r.fulfill(json=[]))
        page.route("**/api/v1/stream-poc/movies", lambda r:r.fulfill(json=[]))
        page.goto(base, wait_until="domcontentloaded")
        ui = page.locator(".fn:not(.desktop, dialog .fn)")
        def click(label):
            ui.get_by_role("button", name=label, exact=True).first.click()
        link = ui.get_by_role("link", name="Open in Jellyfin")
        link.wait_for()
        assert link.get_attribute("href").endswith("id="+"a"*32)
        click("Movies")
        shelf = ui.locator(".fnrow").filter(has=page.get_by_role(
            "heading", name="Late Night Comedies", exact=True))
        shelf.get_by_role("button", name="Deep cut", exact=False).click()
        ui.get_by_role("heading", name="Deep cut", exact=True).wait_for()
        assert link.count() == 0  # The earlier series with the same ID is not a match.
        Jelly.release_later_page.set()
        link.wait_for()
        assert link.get_attribute("href").endswith("id="+"b"*32)
        # Playback appeared while details were open, without pressing Load more.
        assert ui.get_by_role("heading", name="Deep cut", exact=True).is_visible()
        click("TV Shows")
        ui.get_by_role("heading", name="New series", exact=True).wait_for()
        assert link.count()==0
        click("Video Store")
        click("Random rental")
        ui.locator("#friday-title").wait_for()
        click("Search everything")
        ui.get_by_label("Find a title").fill("Friday special")
        ui.locator(".fntile").first.click()
        ui.locator(".fnoutline[aria-pressed]:visible").click()
        for _ in range(60):
            if json.loads(urlopen(base+"/api/v1/my-list").read()):
                break
            time.sleep(.1)
        page.goto(base, wait_until="domcontentloaded")
        link.wait_for()
        click("My list")
        ui.get_by_role("heading",name="On the list").wait_for()
        assert ui.locator("h1").text_content().strip()=="Friday special"
        page.set_viewport_size(dict(width=375,height=800))
        click("Audiobooks")
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        ui.get_by_role("heading", name="Trending on Open Library").wait_for()
        ui.get_by_role("heading", name="New this year").wait_for()
        assert ui.locator(".fntile").filter(has_text="Modern fixture").count()==1
        assert ui.get_by_text("Old fixture").count()==0
        ui.get_by_text("Project Hail Mary", exact=True).first.wait_for()
        # A book opens over the page, and closing it leads back to the same place.
        ui.locator(".fntile").filter(has_text="Modern fixture").first.click()
        book = page.locator("dialog.bookpage")
        book.get_by_role("heading", name="Modern fixture").wait_for()
        book.get_by_text("Alex Reader").wait_for()
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.keyboard.press("Escape")
        assert ui.get_by_role("heading", name="New this year").is_visible() and not page.locator("main").is_visible()
        # A genre has a page of its own, under the same menu, and the way back leads to where one was.
        click("Horror")
        page.locator("main").get_by_role("heading", name="Horror", exact=True).wait_for()
        assert urlsplit(page.url).path == "/audiobooks/genre/horror"
        assert ui.get_by_role("button", name="Audiobooks", exact=True).get_attribute("aria-current") == "page"
        page.locator("main .fntile").filter(has_text="Modern fixture").first.wait_for()
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.locator("main").get_by_role("button", name="Audiobooks", exact=True).click()
        page.wait_for_url("**/audiobooks")
        ui.get_by_role("heading", name="In the mood for").wait_for()
        click("Movies")
        ui.locator(".fntile").filter(has_text="Friday special").first.click()
        click("Set up cached movie")
        panel = page.locator(".stream-test")
        panel.get_by_label("Movie title").wait_for()
        assert panel.get_by_label("Movie title").input_value()=="Friday special"
        # Settings stays in the new design, and the phone's Back button returns from the audiobook side.
        click("Settings")
        ui.locator("details summary").filter(has_text="working").first.click()
        ui.get_by_text("Connected.", exact=True).first.wait_for()
        ui.get_by_text("Needs attention").first.wait_for()
        assert not page.locator("main").is_visible()
        click("Open audiobook settings")
        page.locator("main").wait_for()
        page.go_back()
        page.locator("main").wait_for(state="hidden")
        assert page.url.startswith(base)
        page.route("**/api/v1/debrid/capabilities", lambda r:r.fulfill(json={"stream_poc":True,"movie_requests":True}))
        calls=[]
        def movie(route):
            calls.append(route.request.post_data_json)
            route.fulfill(json={"state":"scanning"} if len(calls)==1 else
                          {"state":"available","verified":True,"link":"http://127.0.0.1:8096/web/index.html#!/details?id=99"})
        page.route("**/api/v1/movies/request", movie)
        page.goto(base, wait_until="domcontentloaded")
        link.wait_for()
        click("Movies")
        ui.locator(".fntile").filter(has_text="Friday special").first.click()
        click("Request movie")
        ui.get_by_text("Waiting for Jellyfin",exact=False).wait_for()
        link.wait_for()
        assert link.get_attribute("href").endswith("id=99")
        assert calls==[dict(title="Friday special",year=2024,tmdb=9,poll=p) for p in (False,True)]
        # A refused copy offers the next one, and the answer explains the choice.
        def copy(quality, name):
            return dict(name=name, source="Indexer One", quality=quality, size=8200000000, seeders=48,
                        matched="Movie ID, title and year", cached=True, checked=True)
        calls.clear()
        def refused(route):
            calls.append(route.request.post_data_json)
            if len(calls)==1:
                return route.fulfill(status=422,json=dict(message="TorBox couldn't add this copy.",replaceable=False,
                                                          next=copy("720p","second")))
            route.fulfill(json=dict(state="available",verified=True,link="http://127.0.0.1:8096/web/index.html#!/details?id=98",
                                    choice=copy("720p","second"),replaceable=True,notes=["Slow One didn't answer in time."]))
        page.unroute("**/api/v1/movies/request")
        page.route("**/api/v1/movies/request", refused)
        page.goto(base, wait_until="domcontentloaded")
        link.wait_for()
        click("Movies")
        ui.locator(".fntile").filter(has_text="Friday special").first.click()
        click("Request movie")
        ui.get_by_text("TorBox couldn't add this copy.").wait_for()
        assert ui.get_by_text("720p · 8.2 GB · cached").count()==1
        click("Try next best")
        ui.get_by_text("Why this copy").click()
        ui.get_by_text("Matched by movie ID, title and year").wait_for()
        ui.get_by_text("Slow One didn't answer in time.").wait_for()
        assert calls[1]["next"] is True and "next" not in calls[0]
        click("Bad copy?")
        ui.get_by_role("button", name="Keep it").click()
        assert len(calls)==2 and page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        # A title page fills in cast, scores, a trailer and related films without moving what is there.
        birds = dict(id="tmdb:movie:11",tmdb="11",kind="movie",year=1963,title="Related fixture")
        page.route("**/lettering.png", lambda r:r.fulfill(content_type="image/svg+xml", headers={"Access-Control-Allow-Origin":"*"},
            body="<svg xmlns='http://www.w3.org/2000/svg' width='400' height='100'><rect width='400' height='100' fill='#eee'/></svg>"))
        page.route("**/api/v1/cinema/title/movie/*", lambda r:r.fulfill(json=dict(tagline="A tagline",minutes=109,seasons=None,
            genres=["Horror"],certificate="14A",makers=["Some Director"],score=8.4,votes=900,imdb="tt0054215",related=[birds]+[
                dict(id="tmdb:movie:%d"%n,tmdb=str(n),kind="movie",title="Row %d"%n,poster="https://image.tmdb.org/t/p/w500/%d.jpg"%n) for n in range(50,66)],
            trailer=dict(key="aaaaaaaaaaa",name="Trailer"),
            logo=dict(src="https://image.tmdb.org/t/p/original/lettering.png",ratio=4),
            crew=[dict(id=8,name="Some Editor",jobs="Editing")],collection=dict(id=9,name="Special Collection"),
            facts=dict(released="1960-09-08",studio="Small Studio",budget=806947,takings=50000000,language="English"),cast=[dict(id=5,name="Lead Fixture",role="The Lead",photo=None)])))
        page.route("**/api/v1/cinema/ratings/tt0054215", lambda r:r.fulfill(json=dict(imdb=8.5,imdb_votes=740123,critics=97,metacritic=None,awards="Won 2 Oscars. 20 wins & 40 nominations total")))
        page.route("**/api/v1/cinema/review/movie/9", lambda r:r.fulfill(json=dict(stars=4,text="A tense evening in.",
            critic="Some Critic",paper="The Guardian",url="https://www.theguardian.com/film/x")))
        page.route("**/api/v1/cinema/awards/tt0054215", lambda r:r.fulfill(json=[
            dict(body="Oscar",won=4,nominated=6,best="Best Picture"),dict(body="Golden Globe",won=0,nominated=1,best="Best Director")]))
        page.route("**/api/v1/cinema/collection/9", lambda r:r.fulfill(json=dict(name="Special Collection",titles=[
            dict(id="tmdb:movie:9",tmdb="9",kind="movie",year=2024,title="Friday special"),dict(birds,id="tmdb:movie:13",tmdb="13",title="Saturday special")])))
        page.route("**/api/v1/cinema/person/5", lambda r:r.fulfill(json=dict(name="Lead Fixture",photo=None,born="1932-04-04",died=None,
            place=None,about="Biography",titles=[dict(birds,id="tmdb:movie:12",tmdb="12",title="Early work")])))
        page.goto(base, wait_until="domcontentloaded")
        link.wait_for()
        click("Movies")
        # The tab's banner carries the film's own lettering too.
        ui.locator(".fnhero.titled h1.lettered img[src$='/lettering.png']").first.wait_for(state="attached")
        ui.locator(".fntile").filter(has_text="Friday special").first.click()
        # The tab's banners have scores too, so this waits for the title's own page.
        ui.locator(".fnhero.full").wait_for()
        scores = ui.get_by_label("Ratings")
        scores.get_by_text("Rotten Tomatoes").wait_for()
        text = scores.inner_text()
        assert "8.5" in text and "97" in text and "Metacritic" not in text, text
        bill = ui.get_by_label("Details").inner_text().upper()
        assert all(t in bill for t in ("SOME DIRECTOR", "109 MINUTES", "SMALL STUDIO")), bill
        assert "RATED" in ui.locator(".stamp").inner_text().upper() and "14A" in ui.locator(".stamp").inner_text()
        ui.get_by_label("Genres").get_by_role("img", name="Horror").wait_for()
        # The plain count shows first, and the names replace it.
        ui.get_by_label("Awards").get_by_text("Best Picture").wait_for()
        awards = " ".join(ui.get_by_label("Awards").inner_text().split())
        assert "Winner 4 Oscars Best Picture" in awards and "Nominee Golden Globe Best Director" in awards, awards
        # Every genre with its own lettering has it in the file, and it is not blank.
        lettering = page.evaluate("fetch('/genres.svg').then(r=>r.text())")
        import re
        source = open("web/src/routes/TitleGenres.svelte").read()
        genres = re.findall(r"'?([A-Z][A-Za-z -]*)'?:[\d.]+", re.search(r"drawn[^{]*{([^}]*)}", source)[1])
        assert len(genres) == 24 and all('<symbol id="%s"' % g.lower().replace(" ", "-") in lettering for g in genres), genres
        click("Trailer")
        frame = page.locator("dialog[open] iframe")
        assert frame.get_attribute("src").startswith("https://www.youtube-nocookie.com/embed/aaaaaaaaaaa")
        page.wait_for_function("document.querySelector('dialog[open]').getAnimations().every(a => a.playState === 'finished')")
        box, view = page.locator("dialog[open]").bounding_box(), page.viewport_size
        for start, length, whole in ((box["x"], box["width"], view["width"]), (box["y"], box["height"], view["height"])):
            assert start >= 0 and abs(start * 2 + length - whole) < 3, "The trailer sits in the middle: %s" % box
        assert box["height"] - frame.bounding_box()["height"] < 80, "No empty box under the trailer"
        page.keyboard.press("Escape")
        frame.wait_for(state="detached")
        # The shade belongs to the picture, so the picture is never seen without it.
        assert page.evaluate("getComputedStyle(document.querySelector('.fnhero .fnstage'), '::after').backgroundImage").startswith("linear-gradient")
        # The menu is solid once the page runs under it.
        bar = "getComputedStyle(document.querySelector('.fnbar')).backgroundColor"
        page.evaluate("scrollTo({top:0,behavior:'instant'})")
        page.wait_for_function(bar + "==='rgba(0, 0, 0, 0)'")
        page.evaluate("scrollTo({top:300,behavior:'instant'})")
        page.wait_for_function(bar + "===getComputedStyle(document.querySelector('.fn')).backgroundColor")
        page.evaluate("scrollTo({top:0,behavior:'instant'})")
        # On a phone the review sits under the cast. On a wide screen it is part of the first one.
        note = ui.locator(".below .review")
        note.get_by_text("A tense evening in.").wait_for()
        assert note.get_by_role("img", name="4 out of 5 stars").count() == 1
        assert note.get_by_role("link", name="The Guardian").get_attribute("href").startswith("https://www.theguardian.com/")
        assert not ui.locator(".fnact .review").is_visible()
        # The whole story opens, stays open, and closes again.
        click("More")
        page.wait_for_timeout(150)
        story = ui.locator(".fnact .cut")
        assert story.evaluate("e => e.scrollHeight <= e.clientHeight + 3") and story.inner_text().endswith("the end.")
        click("Less")
        ui.get_by_role("button", name="More", exact=True).wait_for()
        # Pictures a slide away are asked for before anyone slides. Ones far along the row wait.
        rail = ui.locator(".fnrail[data-row^='More like']")
        rail.scroll_into_view_if_needed()
        page.wait_for_function("e => e.querySelectorAll('img')[3].loading === 'eager'", arg=rail.element_handle())
        assert rail.locator("img").nth(15).get_attribute("loading") == "lazy"
        assert page.evaluate("""() => {
            const cast = document.querySelector('section[aria-label="Cast"]'), hero = document.querySelector('.fnhero');
            return hero.nextElementSibling === cast;
        }"""), "The cast comes straight after the banner"
        assert page.locator("iframe").count() == 0, "Nothing may load from YouTube before someone presses Trailer"
        money = ui.get_by_label("Box office")
        said = money.text_content()
        assert all(t in said for t in ("Smash hit", "$806.9K", "$50M")), said
        assert "up" in money.get_attribute("class").split()
        ui.locator(".people .fntile").filter(has_text="Some Editor").get_by_text("Editing").wait_for()
        run = ui.get_by_label("The whole saga")
        run.get_by_text("You’re here").wait_for()
        run.get_by_text("Saturday special").first.wait_for()
        ui.locator(".people .fntile").first.click()
        ui.locator(".person").get_by_text("Early work").first.wait_for()
        ui.locator(".fntile").filter(has_text="Related fixture").first.click()
        ui.locator("h1").filter(has_text="Related fixture").wait_for()
        click("Friday special")
        ui.locator("h1").filter(has_text="Friday special").wait_for()
        # The browser's own Back and Forward follow the same path, and Back returns to the same spot.
        page.go_forward()
        ui.locator("h1").filter(has_text="Related fixture").wait_for()
        page.go_back()
        ui.locator("h1").filter(has_text="Friday special").wait_for()
        click("Movies")
        ui.get_by_role("heading", name="Movies to explore").wait_for()
        page.wait_for_function("!document.documentElement.dataset.move")
        tile = ui.locator(".fnrail[data-row='Movies to explore'] .fntile").first
        tile.scroll_into_view_if_needed()
        # Short of the very bottom, which moves a few pixels while tiles are still arriving.
        page.evaluate("scrollTo({top:Math.min(scrollY+60,document.documentElement.scrollHeight-innerHeight-40),behavior:'instant'})")
        spot = page.evaluate("Math.round(scrollY)")
        name = tile.locator("strong").inner_text()
        assert spot > 0
        tile.click()
        ui.locator(".fnback").wait_for()
        ui.locator("h1").filter(has_text=name).wait_for()
        page.wait_for_function("scrollY===0")
        page.go_back()
        page.wait_for_function("y=>Math.abs(scrollY-y)<3", arg=spot)
        ui.locator(".fnrail[data-row='Movies to explore'] .fntile").first.click()
        # Back closes a book without leaving the page behind it.
        click("Audiobooks")
        ui.locator(".fntile").filter(has_text="Modern fixture").first.click()
        page.locator("dialog.bookpage").get_by_role("heading", name="Modern fixture").wait_for()
        page.go_back()
        page.locator("dialog.bookpage").wait_for(state="hidden")
        ui.get_by_role("heading", name="New this year").wait_for()
        page.wait_for_function("!document.documentElement.dataset.move")
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        # A tap while the page is still moving counts too.
        page.evaluate("scrollTo({top:0,behavior:'instant'})")
        spots = {}
        for tab in ("Movies", "TV Shows"):
            box = ui.locator(".fntabs button").filter(has_text=tab).bounding_box()
            spots[tab] = box["x"] + 10, box["y"] + 15
        for wait in (40, 120, 200):
            page.mouse.click(*spots["Movies"])
            page.wait_for_timeout(wait)
            page.mouse.click(*spots["TV Shows"])
            page.wait_for_function("document.querySelector('.fntabs [aria-current]')?.textContent==='TV Shows'", timeout=3000)
            page.wait_for_function("!document.documentElement.dataset.move")
        # Settings shows each indexer without a key, and can run a test search.
        page.route("**/api/v1/prowlarr", lambda r:r.fulfill(json=dict(configured=True,connected=True,message="",version="2.1",
            movies_ready=True,health=[],indexers=[dict(id=2,name="Indexer Two",state="failing",until=None,kind="torrent",
            uses=["Movies"],by_id=True,approved=True,redirects=False)])))
        page.route("**/api/v1/prowlarr/test", lambda r:r.fulfill(json=dict(ok=True,title="Night",message="4 suitable results",
            indexers=[dict(name="Indexer Two",found=4,problem=None)])))
        click("Settings")
        panel = ui.locator("#prowlarr")
        panel.get_by_text("Failing", exact=True).wait_for()
        panel.get_by_role("button", name="Run test").click()
        panel.get_by_text("4 suitable results").wait_for()
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        assert not errors, errors

        # A reload settles on one film and one kind of title. Nothing shown first is swapped for something else.
        SEEN = """() => {
            window.seen = [];
            const look = () => {
                const h = document.querySelector('.fnhero:not(.desk) h1:not(.fnunseen)');
                if (h) {
                    const words = h.querySelector('span'), art = h.querySelector('.fnletters');
                    const on = e => e && Number(getComputedStyle(e).opacity) > .02;
                    const sharp = art && Number(getComputedStyle(art.querySelector('.sharp')).opacity);
                    const now = [on(words) || (!words && h.textContent) ? 'text' : '', on(art) ? 'art' : '',
                                 on(art) && sharp > .98 ? 'sharp' : ''].filter(Boolean).join('+');
                    const line = (words || h).textContent + ':' + now;
                    if (now && seen.at(-1) !== line) seen.push(line);
                }
                requestAnimationFrame(look);
            };
            document.addEventListener('DOMContentLoaded', look);
        }"""
        art = "<svg xmlns='http://www.w3.org/2000/svg' width='400' height='100'><rect width='400' height='100' fill='#eee'/></svg>"
        def banner(small=.1, sharp=.6, has_logo=True, films=.5):
            tab = browser.new_page(service_workers="block")
            bad = []
            tab.on("pageerror", lambda e: bad.append(str(e)))
            def later(seconds, **answer):
                def reply(route):
                    delayed.append((time.monotonic() + seconds, route, answer))
                return reply
            delayed = []
            tab.route("https://**", lambda r: r.abort())
            cors = {"Access-Control-Allow-Origin": "*"}
            for size, wait in (("w300", small), ("original", sharp)):
                if wait is None:
                    continue
                tab.route(f"https://image.tmdb.org/t/p/{size}/lettering.png",
                          later(wait, body=art, content_type="image/svg+xml", headers=cors))
            row = dict(id="tmdb:movie:4242", tmdb="4242", kind="movie", title="Late arrival", year=2024, overview="x")
            tab.route("**/api/v1/cinema/discover/**", later(films, json=[row]))
            logo = dict(src="https://image.tmdb.org/t/p/original/lettering.png", small="https://image.tmdb.org/t/p/w300/lettering.png", ratio=4)
            tab.route("**/api/v1/cinema/title/movie/4242", later(.2, json=dict(genres=[], makers=[], cast=[], related=[], crew=[],
                                                                      season_list=[], facts={}, logo=logo if has_logo else None)))
            tab.add_init_script("(" + SEEN + ")()")
            tab.goto(base, wait_until="commit")
            end = time.monotonic() + 3.2
            while time.monotonic() < end:
                for job in [d for d in delayed if d[0] <= time.monotonic()]:
                    delayed.remove(job)
                    try:
                        job[1].fulfill(**job[2])
                    except Exception:
                        pass
                tab.wait_for_timeout(30)
            seen = tab.evaluate("seen")
            tab.close()
            assert not bad, bad
            return seen
        assert banner() == ["Late arrival:art", "Late arrival:art+sharp"], banner()
        assert banner(small=.6, sharp=.1) == ["Late arrival:art", "Late arrival:art+sharp"]
        assert banner(has_logo=False) == ["Late arrival:text"]
        assert banner(small=None, sharp=None) == ["Late arrival:text"]
        browser.close()
    except Exception:
        # What the page showed, for a failure that can't be repeated at will.
        try:
            print("Page errors:", errors)
            print("Banner:", page.locator(".fnhero").first.inner_text(timeout=2000).replace("\n", " | "))
            print("Notes:", page.locator(".fninfo").all_inner_texts(), "Tab:", page.locator("[aria-current]").all_inner_texts())
        except Exception as why:
            print("No page to describe:", why)
        raise
    finally:
        Jelly.release_later_page.set()
        app.terminate()
        app.wait(timeout=10)
        jf.shutdown()
