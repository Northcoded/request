"""Finds the websites films had when they came out: their address from Wikidata, and the day closest to the
premiere from the Wayback Machine. It asks once a second and goes on where it stopped. tools/finds.py makes the list."""
import json
import re
import tempfile
import time
from pathlib import Path
from urllib.parse import urlencode

import filmnames

KEPT = Path(tempfile.gettempdir()) / "request-finds"
KEPT.mkdir(exist_ok=True)
wanted, asked = KEPT / "sites.json", KEPT / "sites-asked.json"
if not wanted.exists():
    out = []
    for y in range(1994, 2011):
        first = {}
        for r in filmnames.sparql("""?f wdt:P4947 ?t; wdt:P577 ?d; wdt:P856 ?u; wikibase:sitelinks ?n. hint:Prior hint:rangeSafe true.
            FILTER(?d>="%d-01-01T00:00:00Z"^^xsd:dateTime&&?d<"%d-01-01T00:00:00Z"^^xsd:dateTime)""" % (y, y + 1), "?t ?u ?n ?d"):
            k = (r["t"]["value"], r["u"]["value"])
            if k not in first or r["d"]["value"] < first[k][2]:
                first[k] = [*k, r["d"]["value"][:10], int(r["n"]["value"])]
        out += first.values()
    wanted.write_text(json.dumps(out))
got = json.loads(asked.read_text()) if asked.exists() else {}
sites = [s for s in json.loads(wanted.read_text()) if s[3] >= 10 and s[2] < "2008"]
for n, (tmdb, url, day, _) in enumerate(sites):
    at = tmdb + " " + url
    if at in got:
        continue
    found = filmnames.ask("https://archive.org/wayback/available?" + urlencode(dict(url=url, timestamp=day.replace("-", ""))))
    got[at] = (found.get("archived_snapshots") or {}).get("closest")
    if n % 50 == 0:
        asked.write_text(json.dumps(got))
        print(n, "of", len(sites), flush=True)
    time.sleep(1)
asked.write_text(json.dumps(got))
out, had = [], set()
for tmdb, url, day, _ in sites:
    c = got.get(tmdb + " " + url)
    m = c and c.get("status") == "200" and re.match(r"https?://web\.archive\.org/web/(\d{14})/(.*)$", c["url"])
    # Years later it was usually sold to somebody else.
    if m and tmdb.isdigit() and tmdb not in had and abs(int(m[1][:4]) * 12 + int(m[1][4:6]) - int(day[:4]) * 12 - int(day[5:7])) <= 14:
        had.add(tmdb)
        out.append([int(tmdb), int(day[:4]), m[2], m[1]])
(KEPT / "sites-found.json").write_text(json.dumps(out))
print(len(out), "websites from when the film was new")
