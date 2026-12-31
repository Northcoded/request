"""Award names from a stand-in Wikidata, answering in the shape the real one does."""
import json, os, socket, subprocess, tempfile, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.error import HTTPError
from urllib.parse import parse_qs, urlsplit
from urllib.request import urlopen

NAMES = dict(Q1="Academy Award for Best Picture", Q2="Academy Award for Best Film Editing", Q3="Golden Globe Award for Best Director",
             Q4="MTV Movie Award for Best Villain", Q5="Academy Award for Best Visual Effects")
LISTS = {("Q189505", "P166"): ["Q2"], ("Q189505", "P1411"): ["Q1", "Q2", "Q3"], ("Q700", "P166"): ["Q4"]}
FILMS = {"tt0073195": ["Q189505"], "tt4154796": ["Q900", "Q700"]}  # The second hit is the original of a re-release.
PEOPLE = ["Q801", "Q802"]
asked, mode = [], {"code": 200, "people": 200}


def claim(prop, q, rank="normal", work=None):
    extra = dict(qualifiers=dict(P1686=[dict(datavalue=dict(value=dict(id=work)))])) if work else {}
    return dict(extra, mainsnak=dict(snaktype="value", property=prop, datavalue=dict(value={"entity-type": "item", "id": q}, type="wikibase-entityid")), rank=rank)


class Fake(BaseHTTPRequestHandler):
    def do_GET(self):
        url = urlsplit(self.path)
        q = {k: v[0] for k, v in parse_qs(url.query).items()}
        if "apikey" in q:
            said = "Nominated for 1 Oscar. 71 wins & 132 nominations total" if q["i"] == "tt4154796" else "N/A"
            return self.answer(200, dict(Response="True", imdbRating="8.4", Awards=said))
        asked.append(q)
        assert url.path == "/w/api.php" and "github.com" in self.headers["User-Agent"], (self.path, self.headers)
        if q["action"] == "query":
            what = q["gsrsearch"]
            if what == "linksto:Q700 haswbstatement:P1411|P166 haswbstatement:P31=Q5":
                if mode["people"] != 200:
                    return self.answer(mode["people"], {})
                hits = {x: dict(P1411=[claim("P1411", "Q1", work="Q55"), claim("P1411", "Q5", work="Q700")]) for x in PEOPLE}
            else:
                hits = {x: {p: [claim(p, y) for y in LISTS.get((x, p), [])] + [claim(p, "Q9", "deprecated"), dict(mainsnak=dict(snaktype="somevalue"), rank="normal")]
                            for p in ("P166", "P1411")} for x in FILMS.get(what.split("P345=")[-1], [])}
            out = dict(query=dict(pages=[dict(ns=0, title=x, revisions=[dict(slots=dict(main=dict(
                contentmodel="wikibase-item", content=json.dumps(dict(type="item", id=x, claims=c)))))]) for x, c in hits.items()])) if hits else dict(batchcomplete=True)
        else:
            assert q["languagefallback"] == "1"
            out = dict(entities={i: dict(id=i, labels=dict(en=dict(language="en", value=NAMES[i]))) for i in q["ids"].split("|")}, success=1)
        self.answer(mode["code"], out)

    def answer(self, code, out):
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
    env.update(REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=tmp, REQUEST_ENABLE_CINEMA="true", REQUEST_ENABLE_ARCHIVE="false",
               REQUEST_OMDB_API_KEY="fixture", REQUEST_OMDB_API_URL="http://127.0.0.1:%d/" % fake.server_port,
               REQUEST_WIKIDATA_API_URL="http://127.0.0.1:%d/" % fake.server_port)
    app = subprocess.Popen(["target/debug/request"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def awards(imdb):
        try:
            with urlopen("http://%s/api/v1/cinema/awards/%s" % (address, imdb), timeout=30) as r:
                return r.status, json.loads(r.read())
        except HTTPError as e:
            return e.code, None

    try:
        for _ in range(100):
            try:
                urlopen("http://%s/readyz" % address)
                break
            except OSError:
                time.sleep(0.1)
        jaws = (200, [dict(body="Oscar", won=1, nominated=2, best="Best Film Editing"),
                      dict(body="Golden Globe", won=0, nominated=1, best="Best Director")])
        found = awards("tt0073195")
        assert found == jaws, found
        assert len(asked) == 2
        assert awards("tt0073195") == jaws and len(asked) == 2  # Remembered.
        assert awards("tt0000001") == (200, []) and len(asked) == 3  # Unknown there.
        mode["code"] = 500
        assert awards("tt0000002")[0] >= 500 and awards("tt0000002")[0] >= 500 and len(asked) == 5  # Asked again.
        mode["code"] = 429
        assert awards("tt0000002")[0] == 429 and len(asked) == 6
        assert awards("tt0000003")[0] == 429 and len(asked) == 6  # A refusal is left alone for a while.
        # Its own page only has a small prize. The nomination is on the pages of the people who were up for it.
        mode["code"] = 200
        def check():
            with urlopen("http://%s/api/v1/checks" % address, timeout=60) as r:
                return next(x for x in json.loads(r.read()) if x["name"] == "Award names")
        # A refusal half way still leaves the film's leading award, and Settings says what happened.
        mode["people"] = 429
        row = check()
        assert row["state"] == "bad" and "refused the next" in row["message"], row
        assert awards("tt4154796") == (200, [dict(body="Oscar", won=0, nominated=1, best=None)])
        mode["people"] = 200
        # The check on book details asks Wikidata about a book at the same time.
        films = lambda: sum("P50" not in q.get("gsrsearch", "") for q in asked)
        before = films()
        row = check()
        assert row["state"] == "ok" and films() == before + 4, row
        found = awards("tt4154796")
        assert found == (200, [dict(body="Oscar", won=0, nominated=1, best="Best Visual Effects")]), found
        print("awards smoke passed")
    finally:
        app.terminate()
        app.wait()
