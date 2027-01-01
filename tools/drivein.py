"""Makes src/archive/drivein.json: what ran before the film at a drive-in. Snack bar ads, curtains, newsreels, cartoons
and trailers at the Internet Archive, with their length, size and checksum. Run it from the repository root: python3 tools/drivein.py"""
import json
import re
import time
from urllib.parse import urlencode
from urllib.request import Request, urlopen

WHO = {"User-Agent": "Request/0.1 (https://github.com/Northcoded/request)"}


def get(path):
    for turn in range(5):
        try:
            with urlopen(Request("https://archive.org/" + path, headers=WHO), timeout=60) as r:
                return json.load(r)
        except (OSError, ValueError):
            time.sleep(15 * (turn + 1))
    return None


def search(q, rows):
    found = get("advancedsearch.php?" + urlencode([("q", "mediatype:movies AND " + q), ("rows", rows), ("output", "json"), ("sort[]", "downloads desc")]
                                                  + [("fl[]", f) for f in ("identifier", "title", "year")]))
    time.sleep(1)
    return found["response"]["docs"]


def seconds(v):
    try:
        out = 0.0
        for part in str(v).split(":"):
            out = out * 60 + float(part)
        return round(out)
    except ValueError:
        return 0


def clip(item):
    """The copy a browser and Jellyfin both play."""
    data = get("metadata/" + item) or {}
    time.sleep(.5)
    best = None
    for f in data.get("files") or []:
        name, kind = f["name"], str(f.get("format")).lower()
        if f.get("private") == "true" or not name.lower().endswith((".mp4", ".m4v")) or not f.get("sha1") or not f.get("size"):
            continue
        rank = (3 if "h.264" in kind else 1 if "512kb" in kind else 2, seconds(f.get("length")))
        if best is None or rank > best[0]:
            best = (rank, f)
    if not best:
        return None
    f = best[1]
    return dict(item=item, file=f["name"], seconds=seconds(f.get("length")), bytes=int(f["size"]), sha1=f["sha1"])


def plain(title, kind):
    """"Goodnight-Replace Speaker 4" is "Replace Speaker 4": the kind is written beside it anyway."""
    if kind in ("newsreel", "cartoon", "trailer"):
        return title
    title = re.sub(r"^(goodnight|(our )?feature presentation|(previews of )?coming attractions|our next attraction)\s*-\s*", "", title, flags=re.I)
    title = re.sub(r"(?<!Drive)(?<=[a-z,])-(?=[A-Z])", ": ", title)
    title = re.sub(r"\s*\(Drive-In Movie Ads\)|^ACT1 NowPlaying ", "", title).replace("DRIVE-IN INTERMISSION", "Drive-in Intermission")
    return title[:1].upper() + title[1:]


def tidy(title):
    title = re.sub(r"\s*\(from Drive-In Movie Ads\)|^drive[- ]in\s*[-:]+\s*|,?\s*\d{4}/\d\d/\d\d$", "", str(title), flags=re.I)
    title = re.sub(r"\s*[-–]*\s*[\[(]?(original |official |theatrical )*(movie )?trailer[\])]?.*$", "", title, flags=re.I) or title
    return re.sub(r"\s*[\[(](19|20)\d\d[\])]?\s*$|[\[\]]", "", title).strip(" -:")[:90]


rows, had = [], set()


def add(kind, doc, low, high, year=None, **more):
    if doc["identifier"] in had:
        return
    had.add(doc["identifier"])
    c = clip(doc["identifier"])
    if c:
        # Much shorter or longer than it should be: only for those who pick it.
        if not low <= c["seconds"] <= high or c["bytes"] > 400_000_000:
            more["grim"] = True
        rows.append(dict(kind=kind, title=plain(tidy(doc["title"]), kind), **({"year": year} if year else {}), **c, **more))


for d in search("collection:DriveInMovieAds", 300):
    t = str(d["title"]).lower()
    if "goodnight" in t or "good night" in t:
        add("goodnight", d, 4, 120)
    elif "feature presentation" in t:
        add("curtain", d, 4, 90)
    elif "attraction" in t or "prevue" in t:
        add("previews", d, 4, 90)
    elif "welcome" in t or "on with the show" in t:
        add("welcome", d, 4, 240)
    elif "intermission" in t:
        add("intermission", d, 60, 900)
    else:
        add("ad", d, 8, 240)
GRIM = re.compile(r"nazi|murder|execut|hiroshima|atomic|a-bomb|assassin|war|bomb|dead|death|kill|explode|crash|riot|vietnam|troops|sinks|sunk|battle|jap\b|japs\b|panay|disaster|tragedy", re.I)
for d in search("collection:universal_newsreels", 260):
    year = re.search(r"(19[2-6]\d)", str(d.get("year") or d["title"]))
    add("newsreel", d, 30, 660, int(year[1]) if year else None, **({"grim": True} if GRIM.search(str(d["title"])) else {}))
for f in json.load(open("src/archive/films.json")):
    if f.get("short") and "animation" in f["genres"] and "ask" not in f and 1919 <= f["year"] <= 1965:
        add("cartoon", dict(identifier=f["items"][0], title=f["title"]), 200, 1100, f["year"])
for start in range(1930, 2000, 5):
    for d in search("collection:movie_trailers AND title:(trailer) AND year:[%d TO %d] AND item_size:[3000000 TO 900000000]" % (start, start + 4), 26):
        add("trailer", d, 40, 330, int(str(d["year"])[:4]))
rows.sort(key=lambda r: (r["kind"], r.get("year", 0), r["title"]))
with open("src/archive/drivein.json", "w") as out:
    out.write("[\n" + ",\n".join(json.dumps(r, ensure_ascii=False, separators=(",", ":")) for r in rows) + "\n]\n")
print(len(rows), {k: sum(r["kind"] == k for r in rows) for k in sorted({r["kind"] for r in rows})})
