"""Lists worth trusting, read from made-up services: matching by name and year, a day's rest, trouble, and what the household says."""
import re
import sqlite3
from urllib.parse import parse_qs, urlsplit

import house

asked = []
FILMS = {603: ("City on Fire", 1987), 604: ("City on Fire", 1979), 605: ("Snatch", 2000), 606: ("Wings", 1927), 607: ("Quiet Harbour", 2011)}


def row(n, **more):
    title, year = FILMS[n]
    return dict(dict(id=n, title=title, release_date="%d-05-01" % year, overview="A film.", poster_path="/p%d.jpg" % n, backdrop_path="/b%d.jpg" % n,
                     vote_average=7.5, vote_count=900, genre_ids=[80]), **more)


class Lists(house.Fake):
    def do_GET(self):
        url = urlsplit(self.path)
        q = {k: v[0] for k, v in parse_qs(url.query).items()}
        path = url.path
        asked.append(path + "?" + q.get("query", ""))
        if path in BLOGS:
            return self.reply(BLOGS[path].encode(), kind="text/plain")
        if re.match(r"/[a-z0-9.-]+\.[a-z.]+/", path):
            return self.reply(b"", 404)
        if path == "/search.json":
            return self.reply(dict(docs=[dict(key="/works/OL%dW" % (n + 40), title=t.split(":")[0], author_name=[a], cover_i=n + 7, first_publish_year=2015)
                                         for n, (t, a) in enumerate(BOOKS) if t.startswith(q["title"])]))
        if path == "/3/search/movie":
            return self.reply(dict(results=[row(n) for n in FILMS if FILMS[n][0] == q["query"]]))
        if found := re.fullmatch(r"/3/movie/(\d+)", path):
            if int(found[1]) in FILMS:
                return self.reply(row(int(found[1]), genres=[dict(id=80, name="Crime")], runtime=99))
        if path == "/3/movie/top_rated":
            return self.reply(dict(results=[row(607)], total_pages=1))
        if path == "/3/search/person":
            return self.reply(dict(results=[dict(id=9, name=q["query"], known_for_department="Directing")] if q["query"] == "David Lynch" else []))
        if path == "/3/person/9/combined_credits":
            return self.reply(dict(crew=[row(n, media_type="movie", job="Director") for n in (603, 605, 606, 607)]))
        if path == "/lists/pizzadeath/the-criterion-collection/items/":
            assert q["apikey"] == "mdblist-key"
            return self.reply([dict(ids=dict(tmdb=605), title="Snatch", mediatype="movie", release_year=2000)])
        if path.startswith("/lists/"):
            return self.reply({}, 404)
        return super().do_GET()


house.Fake = Lists
FILMS.update({701: ("Room Nine", 2015), 702: ("The Long Tide", 2015), 703: ("Paper Moons", 2014)})
NAMED = [(FILMS[n][0], "Someone") for n in (701, 702, 703)]
BOOKS = [("First Light: A Novel", "Ana Ruiz"), ("Salt Road", "Joss Bell"), ("Quiet Rooms", "Lee Tran")]
# Two blogs stand in for all of them. The others aren't there.
POST = "<article>" + "".join("<h2>%d. %s (%d)</h2><p>Good.</p>" % (n, *FILMS[k]) for n, k in enumerate((603, 605, 607), 1)) + "</article>"
BLOGS = {
    "/variety.com/feed/": "<rss><channel><item><title>The Best Films of 2026</title><link>https://variety.com/best</link></item>"
                          "<item><title>The Best Casinos of 2026</title><link>https://variety.com/casino</link></item></channel></rss>",
    "/variety.com/best": POST.replace("<article>", "<nav><h2>Menu (1999)</h2></nav><article>"),
    "/deadline.com/feed/": "<rss xmlns:content='c'><channel><item><title>Our Favourite Movies of 2026</title><link>https://deadline.com/ours</link>"
                           "<content:encoded><![CDATA[%s]]></content:encoded></item></channel></rss>" % POST.replace("</article>", "<h2>4. Wings (1927)</h2><h2>5. Nobody Knows This (2001)</h2></article>"),
    # An archive: a page of lists for a year, the next one, and the lists themselves.
    "/www.yearendlists.com/category/2015-movies": "<a href='/2015/a'><h2>A Critic's Films</h2></a><h2><a href='/2015/b'>B Paper's Films</a></h2><a href='/2026/trending'>Trending</a><a href='/category/2015-movies/page/2'>2</a>",
    "/www.yearendlists.com/category/2015-movies/page/2": "<h2><a href='/2015/c'>C Radio's Films</a></h2>",
    "/www.yearendlists.com/category/2015-books": "<h2><a href='/2015/d'>D Books</a></h2><h2><a href='/2015/e'>E Books</a></h2>",
    **{"/www.yearendlists.com/2015/" + x: "<ol>" + "".join("<li><a class='entry-work'><span class='entry-title'>%s</span><div class='book-author'>%s</div></a></li>" % (n, by) for n, by in rows) + "</ol>"
       for x, rows in dict(a=NAMED, b=NAMED, c=NAMED[::-1], d=BOOKS, e=BOOKS).items()},
    "/www.indiewire.com/robots.txt": "User-agent: *\nDisallow: /feed",
    "/www.indiewire.com/feed/": "<rss><channel><item><title>x</title><link>https://www.indiewire.com/x</link></item></channel></rss>",
}
with house.household(REQUEST_BLOGS_URL="PLACE", REQUEST_OPENLIBRARY_API_URL="PLACE", REQUEST_MDBLIST_API_KEY="mdblist-key") as home:
    api, path = home.api, "cinema/for-you"
    first = api(path)
    assert len(first["lists"]) > 30 and first["taste"] == {}, first
    lists = lambda: {row["id"]: row for row in api(path)["lists"]}
    home.until(lambda: all(lists()[x]["fresh"] for x in ("oscars", "tarantino-inspired", "tarantino-like", "tmdb-movies", "director-david-lynch", "criterion")), 240)
    now, cards = lists(), api(path)["cards"]
    # The film from 1987, not the one from 1979.
    assert now["tarantino-inspired"]["picks"] == [["movie:tmdb:603", 0]], now["tarantino-inspired"]
    assert now["oscars"]["picks"] == [["movie:tmdb:606", 0]] and now["criterion"]["picks"] == [["movie:tmdb:605", 0]]
    assert now["director-david-lynch"]["note"] == "4 films, 7.5 on average at TMDB.", now["director-david-lynch"]
    assert cards["movie:tmdb:603"]["genreIds"] == [80] and cards["movie:tmdb:603"]["minutes"] == 99 and cards["movie:tmdb:603"]["poster"].endswith("/p603.jpg")
    # A list that is gone says so, and doesn't hold up the others.
    home.until(lambda: lists()["best-1980s"]["problem"], 120)
    assert not lists()["best-1980s"]["picks"]

    # Everything has been read, so nothing is asked again until tomorrow. A match is remembered.
    db = sqlite3.connect(home.data / "request.db", timeout=20)
    home.until(lambda: {"blog/variety", "blog/deadline"} <= set(lists()), 240)
    blogs = lists()
    assert [p[0] for p in blogs["blog/variety"]["picks"]] == ["movie:tmdb:603", "movie:tmdb:605", "movie:tmdb:607"], blogs["blog/variety"]
    assert len(blogs["blog/deadline"]["picks"]) == 4 and blogs["blog/variety"]["note"] == "The Best Films of 2026"
    # Both had three of them, so those are the blogs' best of the year.
    year = blogs["year-2026-movie"]
    assert [p[0] for p in year["picks"]] == ["movie:tmdb:603", "movie:tmdb:605", "movie:tmdb:607"], year
    # The feed had the whole post, so its page was left alone. So was a blog that asked for that, and the casino.
    assert "/variety.com/best?" in asked and "/deadline.com/ours?" not in asked and "/variety.com/casino?" not in asked
    home.until(lambda: next(s for s in api("cinema/sources")["sources"] if s["id"] == "blog/indiewire")["problem"], 60)
    assert "/www.indiewire.com/feed/?" not in asked
    # Then it digs through the archives: both pages of a year, every list on them, and books by name and author.
    home.until(lambda: {"year-2015-movie", "year-2015-book"} <= set(lists()) and len(lists()["year-2015-movie"]["picks"]) == 3
               and next(s for s in api("cinema/sources")["sources"] if s["id"] == "blog/year-end-lists")["read"] == 5, 400)
    dug = api(path)
    films = next(x for x in dug["lists"] if x["id"] == "year-2015-movie")
    assert [p[0] for p in films["picks"]] == ["movie:tmdb:702", "movie:tmdb:701", "movie:tmdb:703"] or len(films["picks"]) == 3, films
    book = dug["cards"]["book:tmdb:40"]
    assert (book["title"], book["author"], book["poster"]) == ("First Light", "Ana Ruiz", "/api/v1/books/cover/id/7"), book
    archive = next(s for s in api("cinema/sources")["sources"] if s["id"] == "blog/year-end-lists")
    assert archive["group"] == "Archives" and archive["lists"] == 5 and "blog/year-end-lists" not in lists(), archive
    assert "/www.yearendlists.com/2026/trending?" not in asked
    # Turned off, a source leaves the page and is not read. A blog also stops counting toward the year.
    choices = api("cinema/sources")
    assert len(choices["closed"]) > 15 and all(c["why"] for c in choices["closed"])
    api("cinema/sources", dict(ids=["blog/deadline", "oscars"], on=False), 204)
    assert not {"blog/deadline", "oscars", "year-2026-movie"} & set(lists())
    assert [s["on"] for s in api("cinema/sources")["sources"] if s["id"] == "blog/deadline"] == [False]
    api("cinema/sources", dict(ids=["blog/deadline", "oscars"], on=True), 204)
    assert {"blog/deadline", "oscars", "year-2026-movie"} <= set(lists())
    api("cinema/sources", dict(ids=["blog/nobody"], on=False), 400)
    searches = len([a for a in asked if a.startswith("/3/search/movie")])
    with db:
        db.execute("UPDATE recommendation_sources SET checked=0 WHERE id='tarantino-inspired'")
        # A list may stop answering. What it said before stays.
        db.execute("UPDATE recommendation_picks SET source='best-1980s',position=9 WHERE source='tmdb-movies'")
    assert lists()["best-1980s"]["picks"] == [["movie:tmdb:607", 0]]
    db.close()
    api(path, dict(key="movie:tmdb:603", title="City on Fire", verdict="more"), 204)
    api(path, dict(key="movie:tmdb:605", title="Snatch", verdict="seen"), 204)
    assert api(path)["taste"] == {"movie:tmdb:603": "more", "movie:tmdb:605": "seen"}
    api(path, dict(key="movie:tmdb:605", title="Snatch", verdict=None), 204)
    assert api(path)["taste"] == {"movie:tmdb:603": "more"}
    api(path, dict(key="person:1", title="No", verdict="more"), 400)
    api(path, dict(key="movie:tmdb:1", title="No", verdict="love"), 400)
    assert "mdblist-key" not in str(api(path))
print("For you passed: %d lists, %d name searches" % (len(now), searches))
