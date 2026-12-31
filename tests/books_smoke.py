"""What is known about a book: Audible, Open Library, Wikidata, TMDB and the Guardian, each answering in its real shape."""
import json, os, socket, subprocess, tempfile, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.error import HTTPError
from urllib.parse import parse_qs, urlencode, urlsplit
from urllib.request import urlopen

asked = []


def product(title, author, language, count):
    score = lambda v: dict(average_rating=v, num_ratings=count)
    return dict(title=title, language=language, authors=[dict(name=author)], narrators=[dict(name="Wil Wheaton")], runtime_length_min=659,
                publisher_summary="<p>Six days ago.</p>", rating=dict(overall_distribution=score(4.806), performance_distribution=score(4.758), story_distribution=score(4.817)))


def names(prop, *ids):
    return {prop: [dict(rank="normal", mainsnak=dict(datavalue=dict(value=dict(id=i)))) for i in ids]}


def plain(prop, value):
    return {prop: [dict(rank="normal", mainsnak=dict(datavalue=dict(value=value)))]}


PAGES = {
    "Q1": dict(labels=dict(en=dict(value="The Martian")), sitelinks=dict(a=1, b=1), claims={**names("P31", "Q7725634"), **names("P166", "Q50"), **names("P179", "Q9")}),
    "Q2": dict(labels=dict(en=dict(value="The Martian")), sitelinks={}, claims=names("P31", "Q13442814")),
    "Q3": dict(labels=dict(en=dict(value="The Martian")), claims={**plain("P4947", "286217"), **names("P144", "Q1")}),
    "Q4": dict(labels=dict(en=dict(value="A series spin-off")), claims={**plain("P4983", "77"), **names("P144", "Q9")}),
}


class Fake(BaseHTTPRequestHandler):
    def do_GET(self):
        url = urlsplit(self.path)
        q = {k: v[0] for k, v in parse_qs(url.query).items()}
        asked.append(self.path)
        code, out = 200, {}
        if url.path == "/1.0/catalog/products":
            assert q["title"] == "The Martian" and "rating" in q["response_groups"], q
            out = dict(products=[product("The Martian: A Guide", "Someone Else", "english", 9000), product("Der Marsianer", "Andy Weir", "german", 9000), product("The Martian", "Andy Weir", "english", 2517)])
        elif url.path == "/works/OL17091839W/ratings.json":
            out = dict(summary=dict(average=4.4028, count=355))
        elif url.path == "/w/api.php" and q["action"] == "query":
            what = q["gsrsearch"]
            hits = ["Q2", "Q1"] if what == "The Martian Andy Weir haswbstatement:P50" else ["Q4", "Q3"] if what == "haswbstatement:P144=Q1|P144=Q9 haswbstatement:P4947|P4983" else []
            out = dict(query=dict(pages=[dict(title=x, revisions=[dict(slots=dict(main=dict(content=json.dumps(dict(PAGES[x], id=x)))))]) for x in hits]))
        elif url.path == "/w/api.php":
            out = dict(entities=dict(Q50=dict(labels=dict(en=dict(value="Hugo Award for Best Novel")))))
        elif url.path == "/3/movie/286217":
            out = dict(title="The Martian", release_date="2015-09-30", vote_count=20000, vote_average=7.7, poster_path="/p.jpg", backdrop_path="/b.jpg")
        elif url.path == "/search":
            assert q["section"] == "books", q
            out = dict(response=dict(status="ok", results=[dict(webTitle="x", webPublicationDate="2014-02-07T07:00:00Z", webUrl="https://www.theguardian.com/books/x",
                fields=dict(headline="The Martian by Andy Weir – review", trailText="A castaway on Mars.", byline="A Critic"))]))
        else:
            code = 404
        body = json.dumps(out).encode()
        self.send_response(code)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(("127.0.0.1", 0), Fake) as fake:
    threading.Thread(target=fake.serve_forever, daemon=True).start()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    here = "http://127.0.0.1:%d/" % fake.server_port
    env.update(REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=tmp, REQUEST_ENABLE_CINEMA="true", REQUEST_ENABLE_ARCHIVE="false", REQUEST_TMDB_TOKEN="fixture", REQUEST_GUARDIAN_API_KEY="fixture",
               **{"REQUEST_%s_API_URL" % x: here for x in ("AUDIBLE", "OPENLIBRARY", "WIKIDATA", "TMDB", "GUARDIAN")})
    app = subprocess.Popen(["target/debug/request"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def about(part, **more):
        ask = dict(title="The Martian: A Novel", author="Andy Weir", work="/works/OL17091839W", **more)
        try:
            with urlopen("http://%s/api/v1/books/about/%s?%s" % (address, part, urlencode(ask)), timeout=30) as r:
                return json.loads(r.read())
        except HTTPError as e:
            return e.code

    try:
        for _ in range(100):
            try:
                urlopen("http://%s/readyz" % address)
                break
            except OSError:
                time.sleep(0.1)
        sound = about("sound")
        assert sound["overall"] == dict(value=4.8, count=2517) and sound["readers"] == ["Wil Wheaton"] and sound["minutes"] == 659, sound
        assert about("readers") == dict(value=4.4, count=355)
        world = about("world")
        assert world["honours"] == [dict(body="Hugo Award", won=1, nominated=1, best="Best Novel")], world
        # The film of this very book wins over a show made from the rest of the series.
        assert [(x["kind"], x["tmdb"], x["title"], x["year"]) for x in world["screen"]] == [("movie", "286217", "The Martian", 2015)], world
        assert about("review")["text"] == "A castaway on Mars."
        n = len(asked)
        assert about("world") == world and len(asked) == n  # Remembered.
        assert about("gossip") == 404
        print("books smoke passed")
    finally:
        app.terminate()
        app.wait()
