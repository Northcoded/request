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
with house.household(REQUEST_MDBLIST_API_KEY="mdblist-key") as home:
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
    home.until(lambda: db.execute("SELECT count(*) FROM recommendation_sources").fetchone()[0] == len(now), 240)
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
