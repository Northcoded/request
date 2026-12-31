"""Every page has its own address. Run from the repository root after both builds."""
import os
import subprocess
import tempfile
import time
from urllib.error import HTTPError
from urllib.request import urlopen

from playwright.sync_api import sync_playwright

ADDR = "127.0.0.1:18993"
BASE = "http://" + ADDR
FILMS = {n: dict(id="tmdb:movie:%d" % n, tmdb=str(n), kind="movie", title=t, year=1975, overview="x")
         for n, t in ((578, "Jaws"), (579, "Amélie & l'été"), (580, "東京"))}
SHOW = dict(id="tmdb:tv:77", tmdb="77", kind="tv", title="Garden Show", year=2024, overview="x")


def info(route):
    kind, number = route.request.url.split("?")[0].split("/")[-2:]
    row = SHOW if kind == "tv" else FILMS.get(int(number))
    if not row:
        return route.fulfill(status=502)
    card = {k: row.get(k) for k in ("title", "year", "overview", "poster", "backdrop")}
    seasons = [dict(season=n, episodes=8, year="2024", finished=True) for n in (1, 2)] if kind == "tv" else []
    route.fulfill(json=dict(card=card, genres=[], makers=[], cast=[], related=[], crew=[],
                            season_list=seasons, facts={}, seasons=2, minutes=100))


with tempfile.TemporaryDirectory() as tmp, sync_playwright() as pw:
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update(REQUEST_BIND=ADDR, REQUEST_AUTH="off", REQUEST_DATA_DIR=tmp, REQUEST_ENABLE_CINEMA="true", REQUEST_ENABLE_ARCHIVE="false")
    app = subprocess.Popen(["target/debug/request"], env=env)
    try:
        for _ in range(80):
            try:
                urlopen(BASE + "/readyz", timeout=2).close()
                break
            except OSError:
                time.sleep(.1)
        # Only real pages answer. A mistyped file or API path is still missing.
        for path, status in (("/movie/578/jaws", 200), ("/tv/77", 200), ("/library", 200), ("/nothing-here", 404),
                             ("/api/v1/nothing", 404), ("/_app/missing.js", 404)):
            try:
                with urlopen(BASE + path, timeout=5) as answer:
                    assert answer.status == status, path
            except HTTPError as error:
                assert error.code == status, (path, error.code)
        browser = pw.chromium.launch()
        page = browser.new_page(service_workers="block")
        page.set_default_timeout(7000)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.route("https://**", lambda r: r.abort())
        page.route("**/api/v1/cinema/discover/**", lambda r: r.fulfill(
            json=[SHOW] if "/series" in r.request.url else list(FILMS.values())))
        page.route("**/api/v1/cinema/title/**", info)
        page.route("**/api/v1/cinema/episodes/**", lambda r: r.fulfill(json=[]))
        page.route("**/api/v1/debrid/capabilities", lambda r: r.fulfill(
            json=dict(stream_poc=True, movie_requests=True, show_requests=True)))
        page.route("**/api/v1/watching", lambda r: r.fulfill(json=[]))
        ui = page.locator(".fn:not(.desktop, dialog .fn)").first

        def at(path, heading=None):
            page.wait_for_function("p => location.pathname + location.search === p", arg=path)
            if heading:
                ui.locator("h1").filter(has_text=heading).wait_for()
                page.wait_for_function("t => document.title === 'Request · ' + t", arg=heading)

        def tab(name):
            ui.locator(".fntabs button").filter(has_text=name).click()
            page.wait_for_function("!document.documentElement.dataset.move")

        # Before hydration the menu is visible but cannot accept a dead tap.
        shell = browser.new_page(java_script_enabled=False)
        shell.goto(BASE)
        assert shell.locator(".fnbar").get_attribute("inert") is not None
        shell.close()
        # Moving around writes the address.
        page.goto(BASE)
        ui.locator(".fntile").first.wait_for()
        at("/")
        tab("Movies")
        at("/movies")
        ui.locator(".fntile").filter(has_text="Jaws").first.click()
        at("/movie/578/jaws", "Jaws")
        # A refresh stays, and Back still works after it.
        page.reload()
        at("/movie/578/jaws", "Jaws")
        ui.locator(".fnbill").wait_for()
        page.go_back()
        at("/movies")
        ui.get_by_role("heading", name="Movies to explore").wait_for()
        assert ui.locator(".fntabs [aria-current]").inner_text() == "Movies"
        page.go_forward()
        at("/movie/578/jaws", "Jaws")
        # The page's own Back link goes somewhere sensible too.
        ui.locator(".fnback").click()
        at("/movies")
        # Opened cold, as from a bookmark or a message. The name in it doesn't matter.
        page.goto(BASE + "/movie/579/old-name")
        at("/movie/579/amelie-lete", "Amélie & l'été")
        page.goto(BASE + "/movie/580")
        at("/movie/580", "東京")
        page.goto(BASE + "/tv/77/garden-show?season=2")
        at("/tv/77/garden-show?season=2", "Garden Show")
        assert ui.get_by_role("radio", name="Season 2").is_checked()
        ui.get_by_role("radio", name="Season 1").check(force=True)
        at("/tv/77/garden-show?season=1")
        # A title that can't be found leaves a working page.
        page.goto(BASE + "/movie/999999")
        ui.get_by_text("That title couldn’t be opened").wait_for()
        at("/movies")
        # Searches can be shared.
        ui.get_by_role("button", name="Search everything").click()
        ui.get_by_label("Find a title").fill("Jaws")
        at("/movies?q=Jaws")
        page.reload()
        ui.get_by_role("heading", name="Search results").wait_for()
        assert ui.get_by_label("Find a title").input_value() == "Jaws"
        # The audiobook side has addresses as well, and the old ones still work.
        page.goto(BASE + "/tv-shows")
        at("/tv-shows")
        ui.get_by_role("button", name="Downloads").click()
        page.locator("main").wait_for()
        at("/downloads")
        page.reload()
        page.locator("main").wait_for()
        at("/downloads")
        page.go_back()
        at("/tv-shows")
        page.locator("main").wait_for(state="hidden")
        with page.expect_response("**/api/v1/integrations"):
            page.goto(BASE + "/audiobooks/settings")
        page.locator("main").wait_for()
        at("/audiobooks/settings")
        # A genre, an author and a search for a book have their own.
        page.route("**/api/v1/books/browse?*", lambda r: r.fulfill(json=[]))
        page.route("**/api/v1/books/author?*", lambda r: r.fulfill(json=dict(works=[], more=False)))
        page.route("**/api/v1/books/search?*", lambda r: r.fulfill(json=[]))
        main = page.locator("main")
        page.goto(BASE + "/audiobooks/genre/science-fiction")
        main.locator("h1").filter(has_text="Science fiction").wait_for()
        at("/audiobooks/genre/science-fiction")
        page.goto(BASE + "/audiobooks/author/Ursula%20K.%20Le%20Guin")
        main.locator("h1").filter(has_text="Ursula K. Le Guin").wait_for()
        at("/audiobooks/author/Ursula%20K.%20Le%20Guin")
        page.goto(BASE + "/audiobooks/search?q=dune")
        main.locator("h1").filter(has_text="dune").wait_for()
        assert main.get_by_label("Search catalog").input_value() == "dune"
        # A genre nobody has heard of, and the old addresses, lead to the tab.
        for old in ("/audiobooks/genre/unknown", "/audiobooks/find", "/?view=books"):
            page.goto(BASE + old)
            at("/audiobooks")
        page.goto(BASE + "/?view=downloads")
        at("/downloads")
        page.goto(BASE + "/?open=tv/77&season=2")
        at("/tv/77/garden-show?season=2", "Garden Show")
        assert not errors, errors
        browser.close()
    except Exception:
        try:
            print("At:", page.url, "| errors:", errors, "|", ui.inner_text(timeout=1500)[:400].replace("\n", " | "))
        except Exception as why:
            print("No page to describe:", why)
        raise
    finally:
        app.terminate()
        app.wait(timeout=10)
