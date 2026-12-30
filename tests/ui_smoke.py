"""Run after cargo build and web build with Python Playwright and Chromium."""
import os
import socket
import time
from urllib.request import urlopen
from urllib.parse import parse_qs, urlparse
import subprocess
import tempfile
from playwright.sync_api import sync_playwright

with tempfile.TemporaryDirectory() as directory, sync_playwright() as tool:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    env = dict(os.environ, REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=directory,
               REQUEST_ENABLE_LAN_QUEUE="true", REQUEST_ENABLE_WATCHES="true", REQUEST_ENABLE_AUDIBLE="true", REQUEST_AUDIBLE_URL="http://127.0.0.1:1")
    for key in list(env):
        if key.startswith("REQUEST_ABS_"):
            del env[key]
    process = subprocess.Popen(["target/debug/request"], env=env)
    try:
        for _ in range(100):
            if process.poll() is not None:
                raise RuntimeError("Request exited during startup")
            try:
                with urlopen("http://" + address + "/readyz", timeout=1):
                    break
            except OSError:
                time.sleep(.1)
        else:
            raise RuntimeError("Request did not become ready")
        browser = tool.chromium.launch(executable_path=os.getenv("CHROMIUM"))
        ctx = browser.new_context()
        errors = []
        ctx.route("**/api/v1/audiobooks/**", lambda route: route.fulfill(json=[
            dict(id="342", title="Dracula", language="English", totaltime="13:00",
                 readers=["Jo"], chapters=["Arrival"], description="An old castle", sections=1,
                 authors=[dict(first_name="Bram", last_name="Stoker")])
        ]))
        ctx.route("**/api/v1/providers", lambda route: route.fulfill(json=[dict(id="audiobookbay", discovery=True),dict(id="bay-download", discovery=True)]))
        ctx.route("**/api/v1/audiobooks/audiobookbay**", lambda route: route.fulfill(json=[
            dict(title="Listing fixture", cover="/covers/dracula.webp",url="https://audiobookbay.lu/fixture")]))
        def approval(route):
            if route.request.method=="POST":
                assert route.request.post_data_json==dict(url="https://audiobookbay.lu/fixture")
                return route.fulfill(json=dict(state="requested"))
            route.fulfill(json=[dict(url="https://audiobookbay.lu/fixture",key="librivox:342",
                                     title="Approved recording",tracks=2,bytes=8192)])
        ctx.route("**/api/v1/audiobooks/audiobookbay/approved",approval)
        p, q = ctx.new_page(), ctx.new_page()
        for tab in [p, q]:
            tab.set_default_timeout(7000)
            tab.on("pageerror", lambda error: errors.append(error))
            tab.goto("http://" + address+"?view=books", wait_until="domcontentloaded")
            tab.locator(".fnrail[data-row='Classics worth revisiting'] .fntile").first.wait_for()
        # One menu and one search for everything, audiobooks included.
        assert p.get_by_role("navigation").count()==1 and not p.locator("nav, header, input:visible").count()
        # Exercise the isolated movie panel in a fresh tab before other settings mocks.
        movie_page = ctx.new_page()
        movie_page.set_default_timeout(7000)
        movie_page.on("pageerror", lambda exc: errors.append(exc))
        # Explicit opt-in. No real provider requests, keys, or media.
        movie_page.route("**/api/v1/debrid/capabilities", lambda r:r.fulfill(json={"stream_poc":True}))
        movie_page.route("**/api/v1/debrid/transfers", lambda r:r.fulfill(json=[
            dict(id=12,title="Sample Movie",media_type="movie",state="ready",remote_id=22)]))
        movie_page.route("**/api/v1/debrid/transfers/12", lambda r:r.fulfill(json=dict(
            transfer=dict(state="ready"),files=[dict(id=0,name="Sample.Movie.2024.mp4",size=12000000)])))
        def publish_fixture(route):
            if route.request.method == "GET":
                return route.fulfill(json=[])
            assert route.request.post_data_json == dict(transfer_id=12,file_id=0,title="Sample Movie",
                                                       year=2024,authorized=True)
            route.fulfill(status=201,json=dict(id=8,title="Sample Movie",year=2024,state="preparing"))
        movie_page.route("**/api/v1/stream-poc/movies",publish_fixture)
        movie_page.route("**/api/v1/stream-poc/movies/8", lambda r:r.fulfill(json=dict(
            id=8,title="Sample Movie",year=2024,state="available")))
        movie_page.goto("http://" + address+"/audiobooks/settings", wait_until="domcontentloaded")
        panel=movie_page.locator(".stream-test")
        panel.locator("summary").click()
        panel.get_by_text("Check files",exact=True).click()
        panel.get_by_label("Release year").fill("2024")
        panel.locator("select").select_option(index=1)
        add=panel.get_by_text("Add to Jellyfin",exact=True)
        assert add.is_disabled()
        panel.get_by_role("checkbox").check()
        add.click()
        panel.get_by_text("Check library",exact=True).click()
        panel.get_by_text("Found in Jellyfin.",exact=False).wait_for()
        movie_page.close()
        def check_cover(selector):
            img=p.locator(selector).first
            img.scroll_into_view_if_needed()
            p.wait_for_function("s=>document.querySelector(s)?.naturalWidth>0",arg=selector)
        for width in (1366, 768, 360):
            p.set_viewport_size(dict(width=width, height=880))
            assert p.evaluate("document.documentElement.scrollWidth") <= width
        assert p.locator(".fntabs").evaluate("n => getComputedStyle(n).backgroundColor") not in ("rgba(0, 0, 0, 0)", "transparent"), "The phone menu must hide what scrolls under it"
        p.wait_for_function("document.querySelector('.slide.live .portrait')?.naturalWidth > 0")
        classics, modern = (p.locator(f".fnrail[data-row='{name}'] .fntile") for name in ("Classics worth revisiting", "Modern favourites"))
        assert classics.count()==7 and modern.count()==6
        assert "Project Hail Mary" in modern.first.inner_text()
        check_cover("[data-row='Classics worth revisiting'] img")
        # The classic in the banner speaks for itself.
        assert any(line.startswith("“") for line in p.locator(".slide .fnline").all_text_contents())
        # A book goes on the same list as a movie, and is still there after a reload.
        classics.filter(has_text="Dracula").click()
        p.locator("dialog").get_by_role("button", name="My list", exact=True).click()
        p.locator("dialog").get_by_role("button", name="Saved", exact=True).wait_for()
        p.reload(wait_until="domcontentloaded")
        # The page arrives drawn already. A tap counts once there are shelves.
        classics.first.wait_for()
        p.get_by_role("button", name="My list", exact=True).first.click()
        listed = p.locator("[data-row='On the list'] .fntile").filter(has_text="Dracula")
        listed.click()
        p.locator("dialog").get_by_role("button", name="Saved", exact=True).click()
        p.locator("dialog").get_by_role("button", name="My list", exact=True).wait_for()
        p.keyboard.press("Escape")
        listed.wait_for(state="hidden")
        # Closing the book steps back through history; let that finish before going anywhere.
        p.wait_for_function("!history.state || !history.state.book")
        # Every source has a page of its own, which knows a few titles before anything is asked.
        p.goto("http://" + address+"/audiobooks/search", wait_until="domcontentloaded")
        p.get_by_label("Search catalog").fill("Moby")
        p.locator(".suggestions").get_by_text("Moby-Dick").wait_for()
        p.goto("http://" + address+"/library", wait_until="domcontentloaded")
        p.get_by_label("Watch term").fill("Jo Snow")
        p.get_by_role("button", name="Follow", exact=True).click()
        p.get_by_role("button", name="Unfollow Jo Snow").click()
        p.get_by_role("button", name="Unfollow Jo Snow").wait_for(state="hidden")
        q.get_by_role("button", name="Downloads", exact=True).click()
        q.get_by_text("Live", exact=True).wait_for()
        p.goto("http://" + address+"/audiobooks", wait_until="domcontentloaded")
        classics.filter(has_text="Dracula").click()
        p.locator('dialog').get_by_text('Find recordings').click()
        p.locator('.found .fntile').first.click()
        p.locator('dialog').evaluate('d => Promise.all(d.getAnimations().map(a => a.finished))')
        assert p.locator('dialog').bounding_box()['width'] <= 360
        p.get_by_text('Request recording').click()
        q.get_by_text('Manage download',exact=True).first.click()
        q.get_by_text('Cancel',exact=True).first.click()
        q.get_by_text('Restart',exact=True).first.click()
        fresh = q.locator('.job').filter(has=q.locator('details:not([open])')).first
        fresh.get_by_text('Manage download',exact=True).click()
        q.get_by_text('Attempt 2',exact=False).first.wait_for()
        p.keyboard.press('Escape')
        p.get_by_role('button',name='Downloads',exact=True).click()
        p.get_by_text('Manage download',exact=True).first.click()
        p.get_by_text('Attempt 2',exact=False).first.wait_for()
        p.get_by_text('Timeline').first.click()
        p.get_by_text('requested ·',exact=False).first.wait_for()
        p.route("**/api/v1/queue/jobs", lambda route: route.fulfill(status=503))
        p.get_by_text("Live",exact=True).click()
        p.get_by_role("alert").filter(has_text="Downloads refresh failed. HTTP 503").wait_for()
        assert p.get_by_text("Live",exact=True).count()==0
        p.get_by_text("Attempt 2",exact=False).first.wait_for()
        retry_button=p.get_by_role("alert").get_by_text("Retry")
        retry_button.click()
        p.unroute("**/api/v1/queue/jobs")
        p.get_by_text("Live",exact=True).wait_for()
        assert not p.get_by_role("alert").count()
        assert p.evaluate("document.documentElement.scrollWidth") <= 360
        ctx.route("**/api/v1/books/search**", lambda route: route.fulfill(status=503))
        ctx.route("**/api/v1/sources**", lambda route: route.fulfill(json=dict(
            enabled=True, results=[dict(key="librivox:342", title="Dracula", engine="audiobook-dl"),
                                   dict(key="librivox:987", title="Another reading", engine="local")])))
        # Downloads belongs to everything, so it has no search for books on it.
        assert not p.get_by_label("Search catalog").count()
        found = p.locator(".found .fntile")
        p.goto("http://" + address+"/audiobooks/search?q=Dracula", wait_until="domcontentloaded")
        p.get_by_role("button", name="All sources", exact=True).click()
        p.get_by_text("Open Library unavailable", exact=False).wait_for()
        found.filter(has_text="audiobook-dl").wait_for()
        found.filter(has_text="Another reading").wait_for()
        assert found.count() == 2
        assert "Bram Stoker" in found.filter(has_text="Dracula").inner_text()
        ctx.route("**/api/v1/explore?*", lambda route: route.fulfill(json=dict(issues=[],hits=[
            dict(title="North",provider="Audible CA",key="asin:B123456789",score=60,reasons=["Exact title"],
                 reader="Rae",author="Jo Snow",series="Ice",position="2",minutes=127,seeds=None)])))
        p.get_by_role("button",name="Compare releases").click()
        p.get_by_text("Read by Rae",exact=False).wait_for()
        p.get_by_role("button",name="Request title",exact=True).click()
        p.get_by_text("Saved to the household queue.",exact=False).first.wait_for()
        assert p.evaluate("document.documentElement.scrollWidth") <= 360
        p.locator(".listing a").filter(has_text="Listing fixture").wait_for()
        check_cover(".listing-art img")
        p.get_by_text("Download via qBittorrent", exact=True).click()
        p.get_by_text("Follow progress in Downloads.", exact=False).wait_for()
        p.route("**/api/v1/integrations",lambda r:r.fulfill(json=[dict(name="qBittorrent",setting="REQUEST_QBIT_URL",configured=True),dict(name="Soulseek",setting="REQUEST_SLSKD_URL",configured=True)]))
        p.route("**/api/v1/integrations/REQUEST_QBIT_URL/test",lambda r:r.fulfill(json=dict(reachable=True,message="Web UI access verified.")))
        p.goto("http://" + address+"/audiobooks/settings", wait_until="domcontentloaded")
        p.get_by_text("Advanced settings",exact=True).click()
        p.route("**/api/v1/engines",lambda r:r.fulfill(json=[dict(name="slskd",configured=True,reachable=False,message="HTTP 401 · Check SLSKD_API_KEY")]))
        p.get_by_text("Test Soulseek",exact=True).click()
        p.locator(".integration-card").filter(has_text="Test Soulseek").get_by_text("HTTP 401",exact=False).wait_for()
        p.get_by_text("Test login",exact=True).click()
        p.get_by_text("Web UI access verified.",exact=True).wait_for()
        p.get_by_text("No backup records yet.", exact=True).wait_for()
        ctx.route("**/api/v1/offline", lambda route: route.fulfill(json=dict(enabled=True, records=[
            dict(id=1, title="Backup fixture", token="abc", state="verified", bytes=1024,
                 checked=1780010100, expires=1899999999, error=None)])))
        p.get_by_role("button", name="Refresh", exact=True).click()
        p.get_by_text("Backup fixture", exact=True).wait_for()
        p.get_by_text("Locate on server", exact=True).click()
        p.get_by_text("offline/abc-*", exact=True).wait_for()
        assert p.evaluate("document.documentElement.scrollWidth") <= 360
        p.get_by_label("Libby library").fill("https://libbyapp.com/library/livebrary")
        p.get_by_label("Preferred narrator").fill("Jo")
        p.get_by_role("checkbox", name="Open Library").uncheck()
        p.get_by_text("Save preferences", exact=True).click()
        p.get_by_text("Saved on this device.", exact=True).wait_for()
        p.goto("http://" + address+"/audiobooks/search", wait_until="domcontentloaded")
        p.get_by_label("Search catalog").fill("Dracula")
        p.get_by_label("Search catalog").press("Enter")
        found.filter(has_text="Bram Stoker").wait_for()
        p.get_by_text("Searching…", exact=True).wait_for(state="hidden")
        found.filter(has_text="Bram Stoker").click()
        p.get_by_text("Read by Jo", exact=True).wait_for()
        assert p.locator("dialog .libby").get_attribute("href")=="https://libbyapp.com/search/livebrary/search/query-Dracula/page-1"
        assert not p.get_by_role("button", name="Open Library", exact=True).count()
        p.keyboard.press("Escape")
        p.route("**/api/v1/audiobooks/audiobookbay/approved",lambda r:r.fulfill(json=[]))
        selected=[]
        def choose(r):
            selected.append(r.request.post_data_json)
            r.fulfill(json=dict(state="requested"))
        p.route("**/api/v1/audiobooks/audiobookbay/select",choose)
        p.get_by_role("button",name="AudiobookBay",exact=True).click()
        p.once("dialog",lambda d:d.accept())
        p.get_by_text("Download via qBittorrent",exact=True).click()
        p.locator("h1").filter(has_text="Downloads").wait_for()
        assert selected==[dict(url="https://audiobookbay.lu/fixture",authorized=True)]
        p.route("**/api/v1/providers",lambda r:r.fulfill(json=[
            dict(id=i,discovery=True) for i in ["audiobookbay","bay-download","slskd","soul-download"]]))
        calls=[]
        def soul(r):
            calls.append(r.request.method)
            if r.request.method=="POST":
                assert r.request.post_data_json==dict(id="folder",authorized=True)
                return r.fulfill(json=dict(state="requested"))
            assert "Dracula" in r.request.url
            row=dict(id="folder",title="Bram Stoker · Dracula",peer="reader",free=True,
                     queue=3,speed=5000000,bytes=250000000,files=["02.mp3","10.mp3"],likely=True)
            r.fulfill(json=[row,dict(row,id="song",title="DJ Edit",likely=False)])
        p.route("**/api/v1/soulseek**",soul)
        p.route("**/api/v1/books/search**",lambda r:r.fulfill(json=[dict(key="/works/OL1W",title="Dracula",author_name=["Bram Stoker"])]))
        with p.expect_response("**/api/v1/providers"):
            p.goto("http://" + address + "/audiobooks/search", wait_until="domcontentloaded")
        p.get_by_label("Search catalog").fill("Dracula")
        p.get_by_label("Search catalog").press("Enter")
        p.get_by_role("button",name="More options").wait_for()
        p.locator(".recording").first.wait_for()
        assert p.get_by_text("Download",exact=True).count()==1
        assert not p.get_by_role("button",name="Soulseek",exact=True).count()
        assert not p.get_by_text("Slot available").count()
        assert p.evaluate("document.documentElement.scrollWidth") <= 360
        assert not calls
        p.locator(".recording").get_by_text("Search Soulseek",exact=True).click()
        drawer=p.get_by_role("dialog",name="Search Soulseek")
        drawer.get_by_text("Choose recording").wait_for()
        assert drawer.get_by_label("Soulseek search terms").input_value()=="Dracula Bram Stoker audiobook"
        assert drawer.evaluate("el=>el.scrollWidth<=el.clientWidth")
        drawer.get_by_label("M4B only").check()
        drawer.get_by_text("Clear filters").click()
        p.keyboard.press("Escape")
        drawer.wait_for(state="hidden")
        assert calls==["GET"]
        calls.clear()
        p.get_by_role("button",name="More options").click()
        p.get_by_text("Slot available").wait_for()
        assert not p.get_by_text("DJ Edit").count()
        assert not p.get_by_role("button",name="LibriVox",exact=True).count()
        assert p.evaluate("document.documentElement.scrollWidth") <= 360
        p.get_by_text("2 audio files").click()
        p.get_by_text("02.mp3").wait_for()
        p.get_by_text("Include other audio",exact=False).click()
        p.get_by_text("DJ Edit").wait_for()
        p.get_by_role("button",name="AudiobookBay",exact=True).click()
        p.get_by_text("Download via qBittorrent",exact=True).wait_for()
        p.get_by_role("button",name="Soulseek",exact=True).click()
        p.once("dialog",lambda d:d.accept())
        p.get_by_text("Download via slskd",exact=True).click()
        p.locator("h1").filter(has_text="Downloads").wait_for()
        assert calls==["GET","POST"],calls
        def others(on):
            p.goto("http://" + address + "/audiobooks/settings", wait_until="domcontentloaded")
            p.get_by_text("Advanced settings",exact=True).click()
            p.get_by_label("Show other sources").set_checked(on)
            p.get_by_text("Save preferences",exact=True).click()
            p.get_by_text("Saved on this device.",exact=True).wait_for()
        others(True)
        p.goto("http://" + address + "/audiobooks/search", wait_until="domcontentloaded")
        p.get_by_role("button",name="LibriVox",exact=True).wait_for()
        others(False)
        with p.expect_response("**/api/v1/providers"):
            p.goto("http://" + address + "/audiobooks/search", wait_until="domcontentloaded")
        p.get_by_role("button",name="More options").wait_for()
        p.route("**/api/v1/audiobooks/audiobookbay?*",lambda r:r.fulfill(status=502))
        requests=[]
        p.route("**/api/v1/books/cover/**",lambda r:r.fulfill(path="web/static/covers/alice.webp"))
        attempts=[]
        def works(r):
            attempts.append(1)
            if len(attempts)==1: return r.fulfill(status=503)
            assert "q=It&author=Stephen+King" in r.request.url
            r.fulfill(json=[dict(key="/works/OL2W",title="It",author_name=["Someone Else"]),
                            dict(key="/works/OL4W",title="It (Unabridged)",author_name=["Stephen King"]),dict(key="/works/OL3W",title="It",author_name=["Stephen King"],cover_i=999,first_publish_year=1986,ratings_average=4.3,ratings_count=75)])
        def download(r):
            requests.append(r.request.post_data_json)
            r.fulfill(json=dict(state="requested",external_id="soul:test"))
        p.route("**/api/v1/books/search**",works)
        p.route("**/api/v1/books/download",download)
        p.route("**/api/v1/library/matches?*",lambda r:r.fulfill(json=[]))
        p.route("**/api/v1/books/OL3W",lambda r:r.fulfill(json=dict(description="A story in Derry.")))
        p.route("**/api/v1/books/author?*",lambda r:r.fulfill(json=dict(works=[dict(key="/works/OL3W",title="It",author_name=["Stephen King"],cover_i=999)],biography="Fixture biography",more=False)))
        p.route("**/api/v1/books/browse?*",lambda r:r.fulfill(json=[dict(key="/works/OL3W",title="It",author_name=["Stephen King"])]))
        p.route("**/api/v1/explore?metadata_only=*",lambda r:r.fulfill(json=dict(hits=[
            dict(title="It",author="Stephen King",reader="Test Narrator",minutes=122,provider="Audible CA"),
            dict(title="It",author="Stephen King",reader="Short Edition",minutes=90,provider="Audible CA")])))
        for hours in (1,2,10):
            p.get_by_label("Search catalog").fill(f"a scary Stephen King audiobook under {hours} hours")
            with p.expect_response(lambda r: "shelf=genre&genre=horror&author=stephen+king" in r.url):
                p.get_by_label("Search catalog").press("Enter")
            if hours==1:
                p.get_by_text("No verified match.",exact=False).wait_for()
            elif hours==2:
                p.get_by_text("Read by Short Edition",exact=False).wait_for()
            else:
                p.get_by_text("Read by Test Narrator",exact=False).wait_for()
        assert requests==[]
        p.get_by_label("Search catalog").fill("It by Stephen King")
        p.get_by_label("Search catalog").press("Enter")
        p.get_by_text("Stephen King",exact=True).wait_for()
        assert not p.get_by_text("Someone Else").count()
        assert len(attempts)==2 and p.locator("article.recording").count()==1
        check_cover(".recording .spine img")
        p.get_by_text("Book details",exact=True).click()
        check_cover("dialog .preview-art img")
        p.locator("dialog").get_by_text("Read by Test Narrator",exact=True).wait_for()
        p.locator("dialog").get_by_label("Ratings").get_by_text("Open Library").wait_for()
        p.locator("dialog .save-book").click()
        p.locator("dialog .save-book[aria-pressed=true]").wait_for()
        p.get_by_text("A story in Derry.").wait_for()
        p.get_by_text("2 hours 2 min").wait_for()
        p.locator("dialog").get_by_text("Stephen King",exact=True).click()
        # Its author has a page, and so has every genre.
        p.wait_for_url("**/audiobooks/author/Stephen%20King")
        p.locator("main h1").filter(has_text="Stephen King").wait_for()
        p.get_by_text("Fixture biography",exact=True).wait_for()
        check_cover("[data-row='Every book'] img")
        p.locator("main").get_by_role("button",name="Audiobooks",exact=True).click()
        p.get_by_role("button",name="Horror",exact=True).click()
        p.wait_for_url("**/audiobooks/genre/horror")
        p.locator("[data-row='Horror'] .fntile").first.click()
        # Saying no to the permission prompt sends nothing.
        prompts=[]
        def decide(yes):
            def handle(d):
                prompts.append(d.message)
                d.accept() if yes else d.dismiss()
            p.once("dialog",handle)
        decide(False)
        p.locator("dialog").get_by_text("Download",exact=True).click()
        assert requests==[] and "permission" in prompts[0] and "share the files" in prompts[0]
        decide(True)
        p.locator("dialog").get_by_text("Download",exact=True).click()
        p.get_by_role("button",name="View downloads",exact=True).wait_for()
        assert p.url.endswith("/audiobooks/genre/horror")
        assert requests==[dict(title="It",author="Stephen King",bay=True,soul=True,authorized=True)]
        p.route("**/api/v1/library/matches?*",lambda r:r.fulfill(json=[dict(item_id="item",url="https://abs.test/item/item")]))
        p.goto("http://" + address + "/audiobooks/search?q=It%20by%20Stephen%20King", wait_until="domcontentloaded")
        p.get_by_text("Listen in Audiobookshelf",exact=False).wait_for()
        assert not p.get_by_text("Download",exact=True).count()
        assert len(requests) == 1
        # A classic downloads from its page too, and the note about it leads to Downloads.
        p.route("**/api/v1/library/matches?*",lambda r:r.fulfill(json=[]))
        p.goto("http://" + address + "/audiobooks", wait_until="domcontentloaded")
        classics.filter(has_text="The Time Machine").click()
        decide(True)
        p.locator("dialog").get_by_role("button", name="Download", exact=True).click()
        p.get_by_role("button",name="View downloads",exact=True).click()
        p.locator("h1").filter(has_text="Downloads").wait_for()
        assert requests[1] == dict(title="The Time Machine",author="H. G. Wells",bay=True,soul=True,authorized=True)
        # A fresh tab has no in-memory cover map. Use a local image in place of ABS.
        def job(n, title, item=None):
            return dict(job_id=n, title=title, provider="slskd", external_id=f"soul:{n}",
                        state="completed" if item else "cancelled", item_id=item,
                        attempt=0, updated_at=1)
        jobs = [job(11, "Dracula", "x"), job(10, "Dracula", "x"),
                job(9, "Pride and Prejudice", "y"), job(8, "Frankenstein"),
                job(7, "Fixture book")]
        p.route("**/api/v1/queue", lambda r:r.fulfill(json=dict(
            enabled=True, cursor=0, counts={}, requests=jobs)))
        p.route("**/api/v1/queue/jobs", lambda r:r.fulfill(json=jobs))
        p.route("**/api/v1/activity/*/cover", lambda r:
                r.fulfill(status=404) if "/9/" in r.request.url else
                r.fulfill(path="web/static/covers/dracula.webp"))
        p.route("**/api/v1/books/cover/**", lambda r:
                r.fulfill(path="web/static/covers/alice.webp"))
        p.evaluate("""localStorage.setItem('request.coverIds.v1', '{"soul:7":42}')""")
        # Without the library itself, its page shows what Request put there.
        p.goto("http://" + address+"/library", wait_until="domcontentloaded")
        added = p.locator("main .readywall li")
        added.nth(1).scroll_into_view_if_needed()
        p.wait_for_function("""Array.from(document.querySelectorAll('main .readywall img'))
            .filter(i => i.naturalWidth > 0).length === 2""")
        assert added.count() == 2
        assert added.first.locator("img").get_attribute("src") == "/api/v1/activity/11/cover"
        assert added.last.locator("img").get_attribute("src") == "/covers/pride-and-prejudice.webp"
        assert p.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
        p.get_by_role("button", name="Downloads", exact=True).click()
        p.locator(".thumb img[src='/covers/frankenstein.webp']").wait_for()
        p.locator(".thumb img[src*='/cover/id/42']").wait_for()
        check_cover(".thumb img[src*='/cover/id/42']")
        # Finished books stand on the wall. One tap plays, and Manage opens the rest.
        assert p.get_by_role("link", name="Listen to Dracula").first.get_attribute("href") == "/api/v1/activity/11/open"
        p.get_by_role("button", name="Manage Dracula").first.click()
        first = p.locator(".readywall + .jobs .job")
        assert not first.get_by_text("Remove",exact=True).is_visible()
        first.get_by_text("Timeline",exact=True).wait_for()
        assert first.get_by_text("Remove from history",exact=True).is_visible()
        library_snapshot = dict(stale=False, synced=100, progress_available=False, items=[
            dict(id="x",title="Dracula",author="Bram Stoker",reader="",series="",seconds=7200,
                 added=1,description="",url="https://abs.test/item/x",progress=None,finished=False,last_played=0)])
        p.route("**/api/v1/library/books?refresh=true",lambda r:r.fulfill(json=library_snapshot))
        p.route("**/api/v1/activity/11/history",lambda r:r.fulfill(json=[
            dict(state=state,created_at=1) for state in ("completed","importing","verifying","transferring")]))
        verify = first.get_by_text("Verify in Audiobookshelf",exact=True)
        verify.click()
        first.get_by_text("File checks and import completed",exact=False).wait_for()
        library_snapshot["stale"] = True
        verify.click()
        first.get_by_text("Couldn’t get a current library list",exact=False).wait_for()
        library_snapshot.update(stale=False,items=[])
        verify.click()
        first.get_by_text("This item wasn’t in Audiobookshelf",exact=False).wait_for()
        retries=[]
        def again(r):
            retries.append(r.request.url)
            r.fulfill(status=409 if len(retries)==1 else 204)
        p.route("**/api/v1/activity/11/retry",again)
        decide(True)
        first.get_by_text("Download again",exact=True).click()
        first.get_by_text("Audiobookshelf still lists this book",exact=False).wait_for()
        decide(True)
        first.get_by_text("Download again",exact=True).click()
        p.get_by_text("Requested again.",exact=True).wait_for()
        assert len(retries)==2
        p.route("**/api/v1/queue", lambda r:r.fulfill(json=dict(
            enabled=True, problem="REQUEST_INBOX is not set", cursor=0, counts={}, requests=jobs)))
        p.locator(".refresh").click()
        p.get_by_text("Downloads are off. REQUEST_INBOX is not set.",exact=False).wait_for()
        assert p.evaluate("document.documentElement.scrollWidth") <= 360
        p.route("**/api/v1/queue", lambda r:r.fulfill(json=dict(
            enabled=True, cursor=0, counts={}, requests=jobs)))
        jobs[:] = [dict(job(n, "Holidays on Ice"), provider="audiobookbay",
                        book_author="David Sedaris", state="failed", error="qBittorrent login failed")
                   for n in (33, 32, 31)]
        jobs[0].update(state="transferring", error=None, client_state="metadata",
                       seed_count=0, bytes_total=0, bytes_done=0, managed=True)
        def clear(route):
            ids = route.request.post_data_json["ids"]
            assert 33 not in ids
            jobs[:] = [j for j in jobs if j["job_id"] not in ids]
            route.fulfill(json=ids)
        p.route("**/api/v1/queue/history/clear", clear)
        p.locator(".refresh").click()
        first = p.locator(".job").first
        first.get_by_text("Getting file details").wait_for()
        first.get_by_text("0 connected seeds", exact=False).wait_for()
        assert p.locator(".job").count() == 1
        if not first.locator("details.manage[open]").count():
            first.get_by_text("Manage download",exact=True).click()
        first.locator("details.manage[open]").wait_for()
        jobs[0].update(one_click=True,progress_at=100,updated_at=798,alternatives=0)
        p.locator(".refresh").click()
        first.get_by_text("No backup recording saved",exact=False).wait_for()
        jobs[0].update(recovery_lookup=1001,updated_at=1002,error="No progress for 15 minutes.")
        p.locator(".refresh").click()
        first.get_by_text("Looking for another recording",exact=True).wait_for()
        jobs[0].update(client_state="transfer",bytes_total=1024,bytes_done=512,speed=32,
                       progress_at=1003,updated_at=1003,error=None)
        p.locator(".refresh").click()
        first.get_by_text("50% ·",exact=False).wait_for()
        assert first.locator("details.manage[open]").count() == 1
        p.get_by_text("Earlier attempts (2)").click()
        old = p.locator("section[aria-labelledby=lot-stopped]")
        for text in ("Removed from history.", "Removed from history."):
            old.get_by_text("Manage download",exact=True).first.click()
            old.get_by_text("Remove from history",exact=True).first.click()
            p.get_by_text(text).wait_for()
        old.wait_for(state="hidden")
        assert [j["job_id"] for j in jobs] == [33]
        queries, actions = [], []
        def alternative(route):
            if route.request.method=="POST":
                assert route.request.post_data_json==dict(id="alternate",authorized=True)
                actions.append("select")
                return route.fulfill(json=job(34,"Holidays on Ice"))
            term=parse_qs(urlparse(route.request.url).query)["q"][0]
            queries.append(term)
            alt=dict(id="alternate",title="Holidays on Ice",peer="reader",free=True,
                     queue=0,speed=5000000,bytes=250000000,files=["Holidays.m4b"],likely=True)
            route.fulfill(json=[] if term.endswith(" audiobook") else [alt])
        def pause(route):
            actions.append("pause")
            jobs[0].update(paused=True)
            route.fulfill(status=204)
        p.route("**/api/v1/soulseek**",alternative)
        p.route("**/api/v1/queue/jobs/33/pause",pause)
        first.get_by_text("Search Soulseek",exact=True).click()
        drawer.get_by_text("Choose recording").wait_for()
        assert queries==["Holidays on Ice David Sedaris audiobook","Holidays on Ice David Sedaris"]
        drawer.get_by_text("Title only",exact=True).click()
        drawer.get_by_text("Choose recording").wait_for()
        assert queries[-1]=="Holidays on Ice"
        p.once("dialog",lambda d:d.dismiss())
        drawer.get_by_text("Choose recording").click()
        assert actions==[]
        p.once("dialog",lambda d:d.accept())
        drawer.get_by_text("Choose recording").click()
        drawer.wait_for(state="hidden")
        assert actions==["pause","select"],actions
        jobs[0].update(client_state="stopped",paused=False,speed=0,bytes_done=0,bytes_total=0)
        p.locator(".refresh").click()
        first.get_by_text("Stopped in qBittorrent").wait_for()
        first.get_by_text("Search Soulseek",exact=True).click()
        p.once("dialog",lambda d:d.accept())
        drawer.get_by_text("Choose recording").click()
        drawer.wait_for(state="hidden")
        assert actions==["pause","select","select"],actions
        jobs[0].update(state="failed",error="qBittorrent login failed")
        p.locator(".refresh").click()
        first.get_by_text("Failed",exact=True).wait_for()
        first.get_by_text("Search Soulseek",exact=True).click()
        drawer.get_by_text("Choose recording").wait_for()
        drawer.get_by_label("Close Soulseek search").click()
        assert actions==["pause","select","select"]
        assert not errors, errors
        browser.close()
    finally:
        process.terminate()
        process.wait(timeout=5)
