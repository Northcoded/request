"""The way in: five titles to slide through, shelves that look different, and a menu where the thumb is.
Titles, downloads and lists are made up in the browser. Nothing outside this computer is asked."""
import os
import socket
import subprocess
import tempfile
import time
from urllib.parse import urlsplit
from urllib.request import urlopen

from playwright.sync_api import expect, sync_playwright

with socket.socket() as s:
    s.bind(("127.0.0.1", 0))
    address = "127.0.0.1:%d" % s.getsockname()[1]

SVG = "<svg xmlns='http://www.w3.org/2000/svg' width='160' height='90'><rect width='160' height='90' fill='%s'/></svg>"
INK = {str(n): "hsl(%d 80%% 55%%)" % (n * 37 % 360) for n in range(1, 60)}


def card(n, kind="movie", **more):
    return dict(dict(id="tmdb:%s:%d" % (kind, n), tmdb=str(n), kind=kind, title=("Show" if kind == "tv" else "Film") + " %d" % n, year=2000 + n, overview="A story.",
                     poster="https://image.tmdb.org/t/p/w500/%d.jpg" % n, backdrop="https://image.tmdb.org/t/p/w1280/%d.jpg" % n, genreIds=[35]), **more)


progress = {"share": .25}


def home(page, asks=(), kept=(), listed=(), library=(), films=14, shows=12):
    """Everything Home is made of."""
    answers = {
        "cinema/discover/movies": [card(n) for n in range(1, films + 1)],
        "cinema/discover/series": [card(n, "tv") for n in range(20, 20 + shows)],
        "cinema/discover/comedy": [card(1)], "cinema/discover/classics": [card(2), card(3)],
        "cinema/shelf/at-home": dict(name="New at home", note="", items=[card(n, tag="Out on day %d" % n) for n in range(40, 46)]),
        "cinema/local": [], "my-list": list(listed), "watching": list(kept), "books/browse": [],
        "debrid/capabilities": dict(movie_requests=True, show_requests=True, stream_poc=True),
    }

    def answer(route):
        path = urlsplit(route.request.url).path.removeprefix("/api/v1/")
        if path == "hidden":
            return route.continue_()  # exercise the temporary household database
        if route.request.method != "GET":
            return route.fulfill(status=204)
        if path == "asks":
            return route.fulfill(json=[dict(a, progress=progress["share"]) for a in asks])
        if path == "cinema/library":
            return route.fulfill(json=dict(items=[] if "match_only" in route.request.url else list(library), total=len(library), next_page=None))
        if path.startswith("cinema/title/"):
            kind, n = path.split("/")[2:4]
            return route.fulfill(json=dict(tagline="Line %s." % n, minutes=100, seasons=2 if kind == "tv" else None, genres=["Comedy"], certificate="PG", makers=["Maker %s" % n], cast=[], related=[], crew=[], keywords=[dict(id=k, name="a longer keyword %d" % k) for k in range(1, 8)],
                                           trailer=None, imdb="tt%07d" % int(n), score=7.0, votes=10, logo=None, facts=dict(studio="Studio", country="Canada"), season_list=[], card=card(int(n), kind)))
        if path.startswith("cinema/ratings/"):
            return route.fulfill(json=dict(imdb=7.4, imdb_votes=5, critics=91, metacritic=64, letterboxd=3.6, awards=None))
        for name, value in answers.items():
            if path == name:
                return route.fulfill(json=value)
        route.fulfill(status=404)

    page.route("**/api/v1/**", answer)
    page.route("https://**", lambda r: r.abort())
    for pattern in ("https://image.tmdb.org/**", "**/api/v1/art/**"):
        page.route(pattern, lambda r: r.fulfill(
            content_type="image/svg+xml", headers={"Access-Control-Allow-Origin": "*"}, body=SVG % INK.get(r.request.url.split("/")[-1].split(".")[0], "#888")))


ASK = dict(id=7, subject="movie:30", kind="movie", title="Film 30", poster=None, year=2030, season=None, tmdb="30", quality="1080p",
           state="working", message="TorBox is downloading it.", other=False, at=5)
READY = [dict(id=n, kind="movie", subject="movie:%d" % n, title="Film %d" % n, year=2000 + n, key="film%d" % n, tmdb=str(n), state="available", watched=n == 53, quality="2160p",
              art="https://image.tmdb.org/t/p/w500/%d.jpg" % n, link="http://jellyfin.test/%d" % n, lost=None, kept=False, at=n) for n in (50, 51, 52, 53)]

with tempfile.TemporaryDirectory() as tmp, sync_playwright() as pw:
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_BIND=address, REQUEST_AUTH="off", REQUEST_DATA_DIR=tmp, REQUEST_ENABLE_CINEMA="true", REQUEST_ENABLE_ARCHIVE="false")
    app = subprocess.Popen(["target/debug/request"], env=env)
    try:
        for _ in range(100):
            try:
                assert urlopen("http://" + address + "/readyz").status == 200
                break
            except OSError:
                time.sleep(.1)
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"))
        errors = []

        def screen(width=390, height=844, **more):
            page = browser.new_context(service_workers="block", viewport=dict(width=width, height=height), base_url="http://" + address, **more).new_page()
            page.set_default_timeout(8000)
            page.on("pageerror", lambda e: errors.append(str(e)))
            return page

        def headings(page):
            return [h.strip() for h in page.locator(".fnrow h2").all_inner_texts()]

        phone = dict(is_mobile=True, has_touch=True)
        page = screen(**phone)
        home(page, asks=[ASK], kept=READY, listed=[card(9)], library=[card(n, id="jf:%d" % n, link="http://jellyfin.test/%d" % n) for n in (50, 12, 13, 14)])
        page.goto("/", wait_until="domcontentloaded")
        title, slides = page.locator("#friday-title"), page.locator(".slide")
        # One of everything: something to watch now, something new, something everyone watches.
        expect(slides).to_have_count(5)
        expect(title).to_contain_text("Film 50")
        stamps = [s.upper() for s in page.locator(".fnwhy").all_inner_texts()]
        assert stamps[:4] == ["READY TO WATCH", "NEW AT HOME", "NEW IN JELLYFIN", "EVERYONE’S WATCHING"], stamps
        # Home starts with what is going on in this house. A title someone finished isn't waiting to be watched.
        names = [n.upper() for n in headings(page)]
        assert names[:4] == ["ON THE WAY", "READY TO WATCH", "MY LIST", "NEW IN JELLYFIN"], names
        ready = page.locator(".fnrail[data-row='Ready to watch'] .fntile")
        assert [t.split("\n")[-1] for t in ready.all_inner_texts()] == ["2052 · 4K", "2051 · 4K", "2050 · 4K"], ready.all_inner_texts()
        # The banner leaves room for the first shelf, and nothing in it changes its height.
        heights = page.locator(".slide").evaluate_all("s => s.map(e => e.offsetHeight)")
        assert len(set(heights)) == 1 and heights[0] <= 660, heights
        # The menu stays at the bottom, over whatever scrolls under it, and every tab is a thumb wide.
        menu = page.locator(".fntabs")
        look = menu.evaluate("e => { const c = getComputedStyle(e), b = e.getBoundingClientRect(); return [c.position, c.backgroundColor, Math.round(b.bottom), innerHeight]; }")
        assert look[0] == "fixed" and look[1] not in ("rgba(0, 0, 0, 0)", "transparent") and look[2] == look[3], look
        sizes = page.locator(".fntabs button").evaluate_all("b => b.map(e => [e.offsetWidth, e.offsetHeight])")
        assert len(sizes) == 5 and all(w >= 60 and h >= 76 for w, h in sizes), sizes
        assert menu.locator("button").evaluate_all("""buttons => buttons.every(b =>
            parseFloat(getComputedStyle(b).fontSize) >= 13 &&
            b.querySelector('svg').getBoundingClientRect().width >= 28 &&
            b.scrollWidth <= b.clientWidth)""")
        menu.get_by_role("button", name="Audiobooks", exact=True).wait_for()
        assert page.locator(".fnheading .fnslide:visible").count() == 0, "A thumb needs no arrows"

        # Sliding on turns to the next title, and the app takes its colour. Only the one in front can be pressed.
        colour = lambda: page.locator(".fn").first.evaluate("e => getComputedStyle(e).getPropertyValue('--hue')")
        page.wait_for_function("getComputedStyle(document.querySelector('.fn')).getPropertyValue('--hue') !== '80'")
        before = colour()
        assert slides.evaluate_all("s => s.map(e => e.inert)") == [False, True, True, True, True]
        page.locator(".slides").evaluate("e => e.scrollTo({left: e.clientWidth, behavior: 'instant'})")
        expect(title).to_contain_text("Film 40")
        page.wait_for_function("was => getComputedStyle(document.querySelector('.fn')).getPropertyValue('--hue') !== was", arg=before)
        assert slides.evaluate_all("s => s.map(e => e.inert)") == [True, False, True, True, True]
        # A title's page opens from there, and Back returns to the same one.
        front = page.locator(".slide.live")
        front.get_by_role("button", name="View details").click()
        page.wait_for_url("**/movie/40/film-40")
        page.go_back()
        page.wait_for_url("**/")
        expect(title).to_contain_text("Film 40")
        assert page.locator(".slides").evaluate("e => Math.round(e.scrollLeft / e.clientWidth)") == 1

        # A single title takes the whole width, with its own lettering, and its disc keeps turning while numbers come in.
        way = page.locator(".fnrail[data-row='On the way'] .fntile")
        assert way.count() == 1 and way.evaluate("e => Math.round(e.getBoundingClientRect().width)") == 390 - 36
        expect(way).to_contain_text("25%")
        page.locator(".disc").first.evaluate("e => { e.mine = true; }")
        progress["share"] = .5
        expect(way).to_contain_text("50%")
        assert page.locator(".disc").first.evaluate("e => e.mine === true"), "The disc started over"
        progress["share"] = .25
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")

        # Asking for a movie from its banner opens its page, because that shows how it goes.
        asked = []
        page.route("**/api/v1/movies/request", lambda r: (asked.append(r.request.post_data_json), r.fulfill(json=dict(state="waiting", message="TorBox is downloading it."))))
        front.get_by_role("button", name="Request movie").click()
        page.wait_for_url("**/movie/40/film-40")
        page.get_by_text("TorBox is downloading it.").first.wait_for()
        assert asked[0]["tmdb"] == 40 and asked[0]["poll"] is False, asked

        # Movies has a top ten, each with its number. The rest follows further down, without repeating them.
        page.get_by_role("button", name="Movies", exact=True).click()
        page.get_by_role("heading", name="Top 10 this week").wait_for()
        ten = page.locator(".fnrail.ten .fntile")
        assert ten.locator(".fnrank").all_inner_texts() == [str(n) for n in range(1, 11)]
        rest = page.locator(".fnrail[data-row='Movies to explore'] .fntile strong").all_inner_texts()
        assert "Film 11" in rest and "Film 3" not in rest, rest
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")

        # On a computer, arrows turn the titles and slide the shelves. A shelf that shows all it has needs none.
        page = screen(1366, 768)
        home(page, listed=[card(n) for n in (8, 9, 10)], library=[card(n, id="jf:%d" % n, link="http://jellyfin.test/%d" % n) for n in range(40, 58)])
        page.goto("/", wait_until="domcontentloaded")
        title = page.locator("#friday-title")
        expect(title).to_contain_text("Film 40")
        page.get_by_role("button", name="Next spotlight").click()
        expect(title).not_to_contain_text("Film 40")
        page.get_by_role("button", name="Previous spotlight").click()
        expect(title).to_contain_text("Film 40")
        expect(page.get_by_role("button", name="Next New in Jellyfin")).to_be_visible()
        expect(page.get_by_role("button", name="Next My list")).to_be_hidden()
        assert page.locator(".fntabs").evaluate("e => getComputedStyle(e).position") != "fixed"
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")

        # Without a list for a top ten there is none, and an empty house still has something to explore.
        page = screen(**phone)
        home(page, films=4, shows=2)
        page.goto("/", wait_until="domcontentloaded")
        page.get_by_role("heading", name="Movies to explore").wait_for()
        assert "ON THE WAY" not in [n.upper() for n in headings(page)]
        page.get_by_role("button", name="Movies", exact=True).click()
        page.get_by_role("heading", name="Movies to explore").wait_for()
        assert page.locator(".fnrail.ten").count() == 0
        # A season pack and a single episode occupy one slot, even beside a movie with the same ID.
        page = screen(**phone)
        parts = [dict(READY[0], kind="season", title="Our Show", id=n, season=n, episode=2 if n==2 else None, subject=f"tv:50:{n}") for n in (1,2)]
        home(page, kept=[*parts, READY[0]])
        page.goto("/", wait_until="domcontentloaded")
        expect(page.locator(".fnrail[data-row='Ready to watch'] .fntile")).to_have_count(2)
        page.goto("/downloads", wait_until="domcontentloaded")
        wall = page.locator(".readywall")
        expect(wall.locator("li")).to_have_count(2)
        wall.get_by_text("1 season · 1 episode").wait_for()
        wall.get_by_role("button",name="Manage Our Show").click()
        panel = page.get_by_role("dialog",name="Our Show")
        expect(panel.get_by_role("button",name="Keep",exact=True)).to_have_count(2)
        panel.get_by_role("button",name="Close").click()
        # Explore combines formats, follows connections and fetches only a selected list.
        page = screen(360, 800, **phone)
        home(page, library=[card(12, progress=.4), card(13, watched=True)])
        calls=[]
        def curated(route):
            calls.append(route.request.url)
            if route.request.url.endswith("/curated"):
                return route.fulfill(json=dict(configured=True, lists=[
                    dict(group="Standard Genres", name="Comedy", path="test/comedy")]))
            return route.fulfill(json=[card(12),card(13),card(14)])
        page.route("**/api/v1/cinema/curated**", curated)
        page.goto("/explore", wait_until="domcontentloaded")
        mood=page.get_by_role("combobox",name="Choose a mood")
        mood.select_option(label="Space is a terrible workplace")
        filters=page.get_by_role("region",name="Explore filters")
        filters.get_by_role("button",name="Audiobooks",exact=True).click()
        expect(page.locator(".fnrail .fntile")).to_have_count(1)
        page.get_by_text("Project Hail Mary",exact=True).first.wait_for()
        filters.get_by_role("button",name="Movies",exact=True).click()
        expect(page.locator(".fnrail .fntile")).to_have_count(4)
        filters.get_by_role("button",name="All media").click()
        filters.get_by_role("button",name="Alien →").click()
        expect(mood).to_have_value("Absolutely do not open that door")
        filters.locator("summary").click()
        filters.get_by_role("searchbox").fill("7687")
        filters.get_by_role("button",name="Film Noir 7687").click()
        page.locator('.fnrail[data-row="Film Noir"] .fntile').first.wait_for()
        assert all(url.endswith("/curated") for url in calls)
        filters.locator("summary").click()
        filters.get_by_role("combobox",name="MDBList collection").select_option(label="Comedy")
        expect(page.locator('.fnrail[data-row="Comedy"] .fntile')).to_have_count(3)
        page.get_by_text("✓ Watched",exact=True).first.wait_for()
        assert page.get_by_role("progressbar",name="Playback progress").first.get_attribute("value")=="0.4"
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
        mixes=[]
        def match(route):
            mixes.append(route.request.url)
            route.fulfill(json=[card(12,year=1985,genreIds=[35,27])])
        page.route("**/api/v1/cinema/explore/**",match)
        filters.get_by_role("button",name="Build a mix").click()
        for genre in ("Horror","Comedy"):
            filters.get_by_role("button",name=genre,exact=True).click()
        filters.get_by_label("Released").select_option(label="1980s")
        filters.get_by_label("Time available").select_option(label="Under 100 min")
        filters.get_by_role("button",name="Find matches").click()
        page.locator('.fnrail[data-row="Your mix"] .fntile').first.click()
        assert len(mixes)==1 and "year=1980" in mixes[0] and "minutes=99" in mixes[0] and "27%2C35" in mixes[0]
        # Each keeps room for its own name, also on a phone.
        links=page.get_by_role("region",name="Connections").get_by_role("button")
        links.nth(7).wait_for()
        assert links.evaluate_all("all=>all.length>7&&all.every(b=>b.scrollWidth<=b.clientWidth&&b.clientHeight>=40)"), links.evaluate_all("all=>all.map(b=>[b.innerText,b.scrollWidth,b.clientWidth])")
        page.get_by_role("button",name="2010s Comedy").click()
        page.get_by_text("No other titles found.").wait_for()
        page.get_by_role("button",name="Hide",exact=True).click()
        page.get_by_role("button",name="Unhide").wait_for()
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
        page.goto("/explore",wait_until="domcontentloaded")
        filters.locator("summary").click()
        filters.get_by_role("combobox",name="MDBList collection").select_option(label="Comedy")
        expect(page.locator('.fnrail[data-row="Comedy"] .fntile')).to_have_count(2)
        page.goto("/settings",wait_until="domcontentloaded")
        page.get_by_text("Hidden titles (1)").click()
        page.get_by_role("button",name="Restore Film 12").click()
        page.get_by_text("Hidden titles (0)").wait_for()
        page.goto("/explore",wait_until="domcontentloaded")
        mood.select_option(label="Space is a terrible workplace")
        page.get_by_text("Project Hail Mary",exact=True).first.click()
        page.get_by_role("button",name="Hide",exact=True).click()
        page.get_by_role("button",name="Unhide").wait_for()
        page.get_by_role("button",name="Close preview").click()
        # Wait for the outgoing book preview before checking the next title.
        page.get_by_label("Project Hail Mary").get_by_role("button",name="Unhide").wait_for(state="hidden")
        expect(page.locator(".fnrail .fntile")).to_have_count(4)
        # The one that closed fades out first.
        expect(page.get_by_role("button",name="Unhide")).to_have_count(0)
        page.locator('.fntile[data-id="tmdb:tv:63639"]').first.click()
        page.get_by_role("button",name="Hide",exact=True).click()
        page.get_by_role("button",name="Unhide").wait_for()
        page.goto("/explore",wait_until="domcontentloaded")
        mood.select_option(label="Space is a terrible workplace")
        expect(page.locator(".fnrail .fntile")).to_have_count(3)
        page.get_by_role("button",name="Video Store",exact=True).click()
        page.locator(".aisle").first.wait_for()
        # A tape that turns around shows its cover, with nothing but a shine over it.
        tape = page.locator(".aisle .tape").first
        tape.scroll_into_view_if_needed()
        tape.click()
        tape.locator(".sleeve img").first.wait_for(state="attached")
        over = tape.locator(".sleeve").evaluate("e=>{const s=getComputedStyle(e,'::after');return [s.backgroundColor,s.content]}")
        assert over == ["rgba(0, 0, 0, 0)", '""'], over
        # The sign has a switch.
        page.get_by_role("heading",name="Video Store").wait_for()
        with page.expect_request("**/neon.mp3"):
            page.get_by_role("button",name="Switch the sign off").click()
            page.get_by_role("button",name="Switch the sign on").click()
        page.get_by_role("button",name="Switch the sign off").wait_for()
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
        # A fresh visit brings different recommendations, while the newest
        # home release stays first. A local match survives online failures.
        page = screen(1366, 800)
        home(page, shows=24)
        page.goto("/", wait_until="domcontentloaded")
        news = page.locator('.fnrail[data-row="New at home"] .fntile')
        expect(news).to_have_count(6)
        expect(news.first).to_have_attribute("data-id", "tmdb:movie:40")
        previous = news.nth(1).get_attribute("data-id")
        page.wait_for_function("localStorage.getItem('request.discovery.v1')?.includes('New at home')")
        page.reload(wait_until="domcontentloaded")
        expect(news.first).to_have_attribute("data-id", "tmdb:movie:40")
        expect(news.nth(1)).not_to_have_attribute("data-id", previous)
        page.route("**/api/v1/cinema/search?*", lambda r: r.fulfill(json=[card(799)]))
        page.get_by_role("button",name="Search everything").first.click()
        page.get_by_label("Find a title").fill("cinematographer")
        expect(page.locator('.fntile[data-id="tmdb:movie:799"]')).to_have_count(1)
        page.wait_for_timeout(550)
        expect(page.locator('.fntile[data-id="tmdb:movie:799"]')).to_have_count(1)
        # The household has watched comedy. A new browser inherits impressions
        # but the ranking, ready-only surprise and explicit searches stay independent.
        from datetime import datetime, timedelta, timezone
        last = (datetime.now(timezone.utc).date().replace(day=1)-timedelta(days=1)).isoformat()
        page = screen(390,844)
        home(page, library=[card(7,watched=True),card(8,link="http://jellyfin.test/8",minutes=75)])
        tracked = []
        def signals(r):
            if r.request.method=="POST":
                tracked.extend(r.request.post_data_json)
                return r.fulfill(status=204)
            r.fulfill(json=dict(seen=["movie:tmdb:41"],uhd=["movie:tmdb:8"],cards=[
                card(1,rating=8,votes=250,critics=25,minutes=85,home=last),
                card(2,genreIds=[27]),card(20,"tv",seasons=1,ended=True)]))
        page.route("**/api/v1/cinema/insights",signals)
        page.goto("/",wait_until="domcontentloaded")
        def tiles(name):
            return page.locator('.fnrail[data-row="'+name+'"] .fntile')
        expect(tiles("New at home").nth(1)).to_have_attribute("data-id","tmdb:movie:42")
        tiles("New at home").first.scroll_into_view_if_needed()
        page.wait_for_timeout(1600)
        assert "movie:tmdb:40" in tracked and "movie:tmdb:45" not in tracked,tracked
        page.get_by_label("Maximum runtime").wait_for()
        # The daily shelves live on For you.
        assert page.get_by_role("heading",name="One-season wonders").count()==0
        page.goto("/for-you",wait_until="domcontentloaded")
        for name in ("More for you","You missed these last month","Recently available in 4K",
                     "One-season wonders","Critics hated it, audiences loved it","Books better than the movie",
                     "Great movies nobody’s watching","Under 90 minutes and worth it",
                     "Something completely outside your usual taste","From page to screen"):
            expect(tiles(name).first).to_be_attached()
        page.locator('.fnrail[data-row^="Today"]').first.wait_for(state="attached")
        # Lists bring titles, a title on more of them comes first, and what someone says about one counts right away.
        said=[]
        rows=[("oscars","Best Picture winners","Best of",[90,91,92,93]),("ebert","Roger Ebert’s film of the year","Critics",[90,94,95]),
              ("director-x","Directed by Someone","Directors",[90,96,97,98]),("director-y","Directed by Another","Directors",[99,100,101])]
        def advice(r):
            if r.request.method=="POST":
                said.append(r.request.post_data_json)
                return r.fulfill(status=204)
            r.fulfill(json=dict(taste={},cards={"movie:tmdb:%d"%n:card(n,genreIds=[18]) for n in range(90,102)},
                lists=[dict(id=i,name=n,short=n,group=g,note="",total=len(p),fresh=1,picks=[["movie:tmdb:%d"%k,at] for at,k in enumerate(p)]) for i,n,g,p in rows]))
        page.route("**/api/v1/cinema/for-you",advice)
        page.goto("/for-you",wait_until="domcontentloaded")
        slide=page.locator(".slide.live")
        slide.get_by_text("On 3 lists").wait_for()
        assert slide.get_attribute("aria-label")=="Film 90"
        slide.get_by_role("button",name="Seen it").click()
        expect(page.locator('.slide[aria-label="Film 90"]')).to_have_count(0)
        assert said==[dict(key="movie:tmdb:90",title="Film 90 (2090)",verdict="seen")],said
        page.locator(".slide.live").get_by_role("button",name="More like this").click()
        expect(page.locator(".slide.live").get_by_role("button",name="More like this")).to_have_attribute("aria-pressed","true")
        page.get_by_role("radio",name="Directors").check(force=True)
        page.wait_for_url("**/for-you?lists=Directors")
        expect(tiles("Directed by Another")).to_have_count(3)
        expect(tiles("Best Picture winners")).to_have_count(0)
        page.reload(wait_until="domcontentloaded")
        expect(tiles("Directed by Another")).to_have_count(3)
        page.get_by_role("radio",name="TV shows").check(force=True)
        page.wait_for_url("**/for-you?type=tv&lists=Directors")
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
        page.goto("/",wait_until="domcontentloaded")
        tiles("For you").first.wait_for()
        page.get_by_role("button",name="See all").click()
        page.wait_for_url("**/for-you")
        page.goto("/",wait_until="domcontentloaded")
        page.get_by_label("Maximum runtime").select_option(label="Up to 60 min")
        surprise=page.get_by_role("button",name="Surprise me",exact=True)
        expect(surprise).to_be_disabled()
        page.get_by_label("Maximum runtime").select_option(label="Up to 90 min")
        page.get_by_label("Mood",exact=True).select_option(label="Lighthearted")
        surprise.click()
        page.wait_for_url("**/movie/8/film-8")
        page.route("**/api/v1/cinema/playback-health",lambda r:r.fulfill(json=dict(linked=1,issues=[["Show 20","Missing episode",1,3]])))
        page.goto("/settings",wait_until="domcontentloaded")
        page.get_by_text("Show 20 S1 E3").wait_for()
        # Every source has a switch, and so does a group.
        turned=[]
        def sources(r):
            if r.request.method=="POST":
                turned.append(r.request.post_data_json)
                return r.fulfill(status=204)
            r.fulfill(json=dict(closed=[dict(name="Shy Blog",site="https://shy.example/",why="It has no feed to read.")],sources=[
                dict(id="blog/a",name="Blog A",group="Blogs",on=True,site="https://a.example/",count=12,about="Best films of 2026",problem=None,fresh=1),
                dict(id="blog/b",name="Blog B",group="Blogs",on=True,site="https://b.example/",count=0,about=None,problem="It turns programs away.",fresh=None)]))
        page.route("**/api/v1/cinema/sources",sources)
        page.goto("/settings",wait_until="domcontentloaded")
        page.get_by_text("All 2 on").click()
        page.get_by_text("12 titles · Best films of 2026").wait_for()
        page.get_by_role("switch",name="Blog A").click()
        page.get_by_text("1 of 2 on").wait_for()
        page.get_by_role("button",name="Turn all on").click()
        page.get_by_text("All 2 on").wait_for()
        assert turned==[dict(ids=["blog/a"],on=False),dict(ids=["blog/a","blog/b"],on=True)],turned
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")

        page=screen(390,844)
        home(page, films=0, shows=0)
        def deep_feed(r):
            if r.request.method=="POST":
                return r.fulfill(json=0)
            r.fulfill(json=dict(played=["222"],visits=[["223",4,1800000000]],films=[
                card(i,year=1997,people=[[15,"Jane Director","Director"]],votes=20+i%5000,rating=7.7,language="fr",countries=["CA"],minutes=92)
                for i in range(220,2720)]))
        page.route("**/api/v1/cinema/deep",deep_feed)
        page.route("**/api/v1/cinema/deep/history",lambda r:r.fulfill(json=["222"]))
        page.route("**/api/v1/cinema/for-you",lambda r:r.fulfill(json=dict(taste={"movie:tmdb:220":"seen","tv:tmdb:221":"seen"},cards={},lists=[])))
        page.goto("/for-you?type=deep",wait_until="domcontentloaded")
        page.get_by_label("Discovery dial").wait_for()
        page.get_by_text("2,498",exact=False).first.wait_for()
        page.get_by_label("Never recommended").check()
        page.get_by_text("2,497",exact=False).first.wait_for()
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
        before=page.locator(".cuts .fntile").first.get_attribute("data-id")
        page.get_by_label("Discovery dial").press("End")
        expect(page.locator(".cuts .fntile").first).not_to_have_attribute("data-id",before)
        page.get_by_text("Filters, connections & history").click()
        page.get_by_role("combobox",name="Decade",exact=True).select_option(label="1980s")
        page.get_by_text("No films match this combination.",exact=False).first.wait_for()
        page.get_by_role("combobox",name="Decade",exact=True).select_option(label="1990s")
        page.get_by_role("combobox",name="Country",exact=True).select_option(label="Canada")
        page.get_by_role("combobox",name="Language",exact=True).select_option(label="French")
        expect(page.locator(".cuts .fntile").first).to_be_visible()
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
        page.route("**/api/v1/cinema/deep/director/15",lambda r:r.fulfill(json=[card(i,year=1997) for i in range(260,266)]))
        page.route("**/api/v1/cinema/search?*",lambda r:r.fulfill(json=[card(801,year=1992)]))
        search=page.get_by_label("Search catalogue",exact=True)
        search.fill("Film 801")
        page.locator(".matches button").first.wait_for()
        search.fill("")
        page.get_by_label("Director filmographies").select_option(label="Jane Director")
        page.get_by_role("button",name="Show films",exact=True).click()
        page.get_by_text("Directed by Jane Director · 6 matching films").wait_for()
        page.get_by_role("button",name="Double feature",exact=True).click()
        page.get_by_text("184 min total",exact=False).first.wait_for()
        page.get_by_role("button",name="Movie roulette",exact=True).click()
        page.get_by_text("Three picks from this mix").wait_for()
        page.get_by_role("button",name="Spin again",exact=True).click()
        page.get_by_role("button",name="Close picks",exact=True).click()
        page.get_by_role("button",name="All directors",exact=True).click()
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
        page.route("**/api/v1/cinema/deep/like/*",lambda r:r.fulfill(json=dict(
            seed=card(int(r.request.url.split("/")[-1]),year=1997),films=[card(1300,year=1997,via="with_cast")])))
        page.locator(".cuts .fntile").first.click()
        page.get_by_role("button",name="Seen it",exact=True).first.wait_for()
        page.get_by_text("Why this film?",exact=False).first.wait_for()
        page.get_by_role("button",name="Go deeper",exact=True).click()
        page.get_by_role("button",name="Clear connection").wait_for()

        # Save through the actual household API and reopen the movie on a fresh page.
        page = screen()
        home(page)
        for endpoint in ("for-you", "movie-rating"):
            page.route("**/api/v1/cinema/" + endpoint, lambda r: r.continue_())
        page.goto("/movie/8/film-8", wait_until="domcontentloaded")
        stars = page.get_by_role("button", name="4.5 stars", exact=True)
        stars.click()
        expect(stars).to_have_attribute("aria-pressed", "true")
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
        page.goto("/for-you?type=rated", wait_until="domcontentloaded")
        page.get_by_text("4.5 ★", exact=False).first.wait_for()
        page.locator(".fntile").first.click()
        expect(stars).to_have_attribute("aria-pressed", "true")
        page.get_by_role("button", name="1 star", exact=True).click()
        expect(stars).to_have_attribute("aria-pressed", "false")
        page.get_by_role("button", name="Clear rating", exact=True).click()
        page.get_by_text("Unrated", exact=True).wait_for()

        # Real profile, session, movie, TV and diary saves on a phone.
        page = screen()
        home(page)
        for endpoint in ("for-you", "movie-rating", "profiles", "profiles/*"):
            page.route("**/api/v1/cinema/"+endpoint, lambda r: r.continue_())
        page.route("**/api/v1/cinema/deep",lambda r:r.fulfill(json=dict(played=[],visits=[],films=[
            card(i,year=1998,people=[[1,"Mira","Director"],[2,"Stan","Cast"]],countries=["CA"],votes=9000-i) for i in range(1,16)])))
        def hub():
            page.goto("/for-you?type=profile", wait_until="domcontentloaded")
            page.locator(".deck").wait_for()
        hub()
        page.get_by_text("+ Add profile",exact=True).click()
        page.get_by_label("Profile name").fill("River")
        page.get_by_role("button",name="Create",exact=True).click()
        page.get_by_role("heading",name="River",exact=True).wait_for()
        for n in range(3):
            page.get_by_role("button",name="4.5 stars",exact=True).click()
            page.get_by_text(f"{n+1} movies rated",exact=False).wait_for()
        page.get_by_role("button",name="Skip",exact=True).click()
        page.get_by_text("Revisit skipped (1)").wait_for()
        def section(name):
            page.get_by_role("radio",name=name,exact=True).click()
        section("Taste")
        page.get_by_text("Mira",exact=True).wait_for()
        section("Predictions")
        page.get_by_label("Discovery level").fill("4")
        page.get_by_text("Discovery · Uncharted",exact=False).first.wait_for()
        page.get_by_label("Viewing time").select_option(label="Late night")
        page.locator('[data-row="Predicted favourites"] .fntile').first.wait_for()
        section("Movie night")
        page.get_by_label("Watch with").select_option(label="Household")
        page.locator('[data-row="Movie night"] .fntile').first.wait_for()
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
        page.goto("/movie/8/film-8",wait_until="domcontentloaded")
        page.get_by_text("River rating",exact=False).first.wait_for()
        page.locator("summary").filter(has_text="Film diary").click()
        page.get_by_role("button",name="Log viewing").click()
        page.get_by_text("1 logged",exact=False).wait_for()
        page.get_by_role("button",name="Log viewing").click()
        page.get_by_text("2 logged",exact=False).wait_for()
        with page.expect_response("**/api/v1/cinema/profiles/2"):
            page.get_by_label("Recommendation feedback").select_option("shorter")
        page.goto("/tv/20/show-20",wait_until="domcontentloaded")
        page.get_by_text("River rating",exact=False).first.wait_for()
        page.get_by_role("button",name="3.5 stars",exact=True).click()
        page.get_by_role("button",name="Clear rating").wait_for()
        hub()
        section("Diary")
        page.get_by_text("2 screenings · 1 rewatch").wait_for()
        section("Feedback")
        page.get_by_text("Film 8 · Too long").wait_for()
        page.get_by_role("combobox",name="Profile",exact=True).select_option(label="Household")
        page.get_by_role("heading",name="Household",exact=True).wait_for()
        section("Diary")
        page.get_by_text("0 screenings · 0 rewatches").wait_for()
        page=screen()
        home(page)
        catalogue=[card(32, title="Hidden Shore",people=[[42,"Lee","Cinematography"]]),
                   card(33, title="Quiet Sea",people=[[42,"Lee","Cinematography"]]),
                   card(32,"tv",title="Island Show",style=dict(atmosphere="eerie")),
                   dict(kind="book",id="/works/OL64W",title="Hidden Shore",author="S. Lake",
                        poster="/api/v1/books/cover/id/987",style=dict(atmosphere="eerie"))]
        page.route("**/api/v1/books/about/world?*",lambda r:r.fulfill(json=dict(screen=[card(45,title="A different title")])))
        page.route("**/api/v1/cinema/connections",lambda r:r.fulfill(json=dict(items=catalogue)))
        page.route("**/api/v1/archive/search?*",lambda r:r.fulfill(json=dict(items=[],total=0,more=False)))
        page.goto("/for-you?type=connections",wait_until="domcontentloaded")
        field=page.get_by_label("Find a starting title")
        field.fill("Hidden Shore")
        page.get_by_role("button",name="Hidden Shore · Movies",exact=True).click()
        page.locator('[data-row="Double feature"] [data-id="tmdb:movie:33"]').wait_for()
        page.locator('[data-row="Same title, another medium"] [data-id="/works/OL64W"]').wait_for()
        field.fill("Island Show")
        page.get_by_role("button",name="Island Show · TV shows",exact=True).click()
        page.locator('[data-row="Audiobooks"] [data-id="/works/OL64W"]').wait_for()
        field.fill("Hidden Shore")
        page.get_by_role("button",name="Hidden Shore · Audiobooks",exact=True).click()
        page.locator('[data-row="TV shows"] [data-id="tmdb:tv:32"]').wait_for()
        page.locator('[data-row="Adaptations and influences"] [data-id="tmdb:movie:45"]').wait_for()
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
        assert not errors, errors
        browser.close()
    finally:
        app.terminate()
        app.wait(timeout=10)
print("Home smoke passed: five titles to slide through, one's own shelves first, and a menu under the thumb.")
