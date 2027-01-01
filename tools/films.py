"""Makes src/archive/films.json: films that are whole at the Internet Archive, with their number at TMDB.
People at Wikidata linked them by hand (CC0). Every item is then looked up at archive.org, thirty at a time.
Run it from the repository root now and then: python3 tools/films.py"""
import collections
import json
import time
from urllib.parse import urlencode
from urllib.request import Request, urlopen

WHO = {"User-Agent": "Request/0.1 (https://github.com/Northcoded/request)"}
LINKED = "?f wdt:P724 ?ia; wdt:P4947 ?t. "
# What a shelf is called, and the genres at Wikidata that belong on it.
GENRES = dict(noir=("film noir", "neo-noir"), horror=("horror", "monster", "zombie", "vampire"), scifi=("science fiction",), western=("western",),
              comedy=("comedy", "comedic", "slapstick", "parody"), crime=("crime", "gangster", "heist", "detective"), mystery=("mystery", "suspense", "thriller"),
              romance=("romance", "romantic"), adventure=("adventure", "action", "swashbuckler"), war=("war film",), musical=("musical",), drama=("drama",),
              documentary=("documentary",), fantasy=("fantasy",), exploitation=("exploitation", "b movie"), animation=("animated", "anime"), silent=("silent",))


def sparql(what, where):
    query = "SELECT DISTINCT %s WHERE { %s }" % (what, LINKED + where)
    for turn in range(5):
        try:
            with urlopen(Request("https://query.wikidata.org/sparql", urlencode(dict(query=query, format="json")).encode(), WHO), timeout=100) as r:
                return [{k: v["value"] for k, v in row.items()} for row in json.load(r)["results"]["bindings"]]
        except OSError:
            time.sleep(10 * (turn + 1))
    raise SystemExit("Wikidata didn't answer")


def many(path):
    out = collections.defaultdict(set)
    for r in sparql("?f ?g", "?f %s ?g FILTER(LANG(?g)='en')" % path):
        out[r["f"]].add(r["g"].lower())
    return out


def there(names):
    """What archive.org says about these items. Anything it leaves out is gone."""
    query = [("q", "mediatype:movies AND identifier:(%s)" % " OR ".join('"%s"' % n for n in names)), ("rows", len(names)), ("output", "json")]
    query += [("fl[]", f) for f in ("identifier", "downloads", "item_size", "format", "access-restricted-item", "collection", "licenseurl")]
    for turn in range(5):
        try:
            with urlopen(Request("https://archive.org/advancedsearch.php?" + urlencode(query), headers=WHO), timeout=60) as r:
                return json.load(r)["response"]["docs"]
        except (OSError, ValueError):
            time.sleep(20 * (turn + 1))
    raise SystemExit("archive.org didn't answer")


links = sparql("?f ?ia ?t ?n", "?f wikibase:sitelinks ?n")
names = {r["f"]: r["g"] for r in sparql("?f ?g", "?f rdfs:label ?g FILTER(LANG(?g)='en')")}
years, minutes = {}, {}
for r in sparql("?f ?y", "?f wdt:P577 ?d BIND(YEAR(?d) AS ?y)"):
    years[r["f"]] = min(int(r["y"]), years.get(r["f"], 9999))
for r in sparql("?f ?m", "?f wdt:P2047 ?m"):
    minutes[r["f"]] = max(int(float(r["m"])), minutes.get(r["f"], 0))
genres, kinds, makers, lands = many("wdt:P136/rdfs:label"), many("wdt:P31/rdfs:label"), many("wdt:P57/rdfs:label"), many("wdt:P495/rdfs:label")
directors = {r["f"]: r["g"] for r in sparql("?f ?g", "?f wdt:P57/rdfs:label ?g FILTER(LANG(?g)='en')")}

found, wanted = {}, sorted({r["ia"] for r in links if '"' not in r["ia"]})
for n in range(0, len(wanted), 30):
    for d in there(wanted[n:n + 30]):
        found[d["identifier"]] = d
    time.sleep(.8)

films = {}
for r in links:
    f, item = r["f"], found.get(r["ia"])
    kind = kinds[f]
    if f not in names or f not in years or not item or item.get("access-restricted-item") in ("true", True):
        continue
    # Films only. A series, a song or a photograph can have a number at TMDB too.
    if not any("film" in k or "short" in k for k in kind) or any("series" in k or "project" in k or "music" in k for k in kind):
        continue
    formats = " ".join(item.get("format") or []).lower() if isinstance(item.get("format"), list) else str(item.get("format")).lower()
    if not any(w in formats for w in ("h.264", "mpeg4", "webm")):
        continue
    # Nothing is left out for what it is. The household judges these before they join a shelf.
    places = item.get("collection") or []
    places = {places} if isinstance(places, str) else set(places)
    ask = None
    if any("propaganda" in g for g in genres[f]) and lands[f] & {"nazi germany", "german reich", "germany"} and 1933 <= years[f] <= 1945:
        ask = "propaganda"
    elif any("porn" in g or "sexploitation" in g or g == "erotic film" for g in genres[f]):
        ask = "adult"
    elif years[f] >= 1978 and not item.get("licenseurl") and ("feature_films" not in places or "feature_films_unsorted" in places):
        ask = "recent"
    long = minutes.get(f, 0)
    size = item.get("item_size") or 0
    short = any("short" in k for k in kind) or "short film" in genres[f] or 0 < long < 40
    # A feature this small is a clip or a trailer.
    if size < (20e6 if short else 180e6):
        continue
    film = films.setdefault(int(r["t"]), dict(t=names[f], y=years[f], n=int(r["n"]), i=[]))
    film["i"].append((item.get("downloads") or 0, r["ia"]))
    # One copy with an open licence, or on the Archive's own film shelves, is enough.
    film["ask"] = ask if "ask" not in film or ask is None else film["ask"]
    if long:
        film["m"] = long
    if short:
        film["s"] = 1
    if f in directors:
        film["d"] = directors[f]
    said = genres[f] | kind
    film["g"] = [k for k, w in GENRES.items() if any(x in g for g in said for x in w)]
    if film["y"] < 1927 and "silent" not in film["g"]:
        film["g"].append("silent")
rows = []
for tmdb, f in sorted(films.items()):
    # The copy most people watched comes first.
    items = [i for _, i in sorted(set(f["i"]), reverse=True)[:4]]
    rows.append(dict(id=tmdb, title=f["t"], year=f["y"], fame=f["n"], seen=max(f["i"])[0], items=items, genres=f["g"],
                     **({"minutes": f["m"]} if "m" in f else {}), **({"short": True} if "s" in f else {}), **({"by": f["d"]} if "d" in f else {}),
                     **({"ask": f["ask"]} if f["ask"] else {})))
with open("src/archive/films.json", "w") as out:
    out.write("[\n" + ",\n".join(json.dumps(r, ensure_ascii=False, separators=(",", ":")) for r in rows) + "\n]\n")
print(len(rows), "films,", sum("short" in r for r in rows), "of them short,", sum("ask" in r for r in rows), "to judge, from", len(wanted), "items,", len(found), "still there")
