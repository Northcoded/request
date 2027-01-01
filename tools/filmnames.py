"""Films by every English name they have at Wikidata (CC0), where a name that is the same everywhere is "mul", for the tools that match titles at the Internet Archive.
The answer is kept in a file in the temporary folder, because asking takes minutes."""
import collections
import http.client
import json
import re
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen

WHO = {"User-Agent": "Request/0.1 (https://github.com/Northcoded/request)"}
ROMAN = dict(ii="2", iii="3", iv="4", v="5", vi="6", vii="7", viii="8", ix="9", x="10")
SMALL = {"the", "a", "an", "and", "part"}


def ask(url, data=None):
    for turn in range(6):
        try:
            with urlopen(Request(url, data, WHO), timeout=100) as r:
                return json.load(r)
        except (OSError, ValueError, http.client.HTTPException):
            time.sleep(8 * (turn + 1))
    raise SystemExit(url.split("?")[0] + " didn't answer")


def sparql(where, what):
    return ask("https://query.wikidata.org/sparql", urlencode(dict(query="SELECT %s WHERE { %s }" % (what, where), format="json")).encode())["results"]["bindings"]


def search(query, *more, rows=2000):
    """Everything a search at the Archive finds, however much that is."""
    cursor, docs = None, []
    while True:
        d = ask("https://archive.org/services/search/v1/scrape?" + urlencode(dict(q=query, fields=",".join(("identifier", "title", *more)), count=rows, **({"cursor": cursor} if cursor else {}))))
        docs += [i for i in d["items"] if i.get("title")]
        cursor = d.get("cursor")
        time.sleep(1)
        if not cursor:
            return docs


def many(ids, threads=5):
    """What the Archive says about each item, one after the other."""
    with ThreadPoolExecutor(threads) as pool:
        yield from zip(ids, pool.map(lambda i: ask("https://archive.org/metadata/" + i), ids))


def key(name):
    words = re.findall(r"[^\W_]+", re.sub(r"['’`.]", "", name.replace("&", " and ").lower()))
    return "".join(ROMAN.get(w, w) if n else w for n, w in enumerate(words) if w not in SMALL or len(words) < 2)


def _names(start):
    return start, sparql("""?f wdt:P4947 ?t; wdt:P577 ?d; wikibase:sitelinks ?n. hint:Prior hint:rangeSafe true.
        FILTER(?d>="%d-01-01T00:00:00Z"^^xsd:dateTime&&?d<"%d-01-01T00:00:00Z"^^xsd:dateTime) ?f rdfs:label|skos:altLabel ?l FILTER(LANG(?l)="en"||LANG(?l)="mul")""" % (start, start + 1), "?t ?l ?n")


def films():
    """{key: {tmdb: [year, how well known]}}"""
    kept = Path(tempfile.gettempdir()) / "request-filmnames.json"
    if kept.exists():
        return {k: {int(t): v for t, v in found.items()} for k, found in json.loads(kept.read_text()).items()}
    out = collections.defaultdict(dict)
    with ThreadPoolExecutor(3) as pool:
        for start, found in pool.map(_names, range(1910, 2027)):
            for r in found:
                if r["t"]["value"].isdigit():
                    out[key(r["l"]["value"])].setdefault(int(r["t"]["value"]), [start, int(r["n"]["value"])])
    kept.write_text(json.dumps(out))
    return dict(out)


def best(found, year=None, last=2100, near=1):
    """The film a name belongs to: the one from that year, or else the best known one up to `last`."""
    right = [(t, v) for t, v in (found or {}).items() if (abs(v[0] - year) <= near if year else v[0] <= last)]
    if not right:
        return None
    t, v = max(right, key=lambda x: x[1][1])
    return t, v[0]


def labels(ids):
    """The names as Wikidata writes them."""
    out, ids = {}, sorted(set(ids))
    for n in range(0, len(ids), 200):
        for r in sparql("VALUES ?t { %s } ?f wdt:P4947 ?t; rdfs:label ?l FILTER(LANG(?l)='en'||LANG(?l)='mul')" % " ".join('"%d"' % i for i in ids[n:n + 200]), "?t ?l"):
            if r["l"]["xml:lang"] == "en" or int(r["t"]["value"]) not in out:
                out[int(r["t"]["value"])] = r["l"]["value"]
    return out


def write(path, rows):
    with open(path, "w") as out:
        out.write("[\n" + ",\n".join(json.dumps(r, ensure_ascii=False, separators=(",", ":")) for r in rows) + "\n]\n")
