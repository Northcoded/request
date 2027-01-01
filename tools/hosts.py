"""Makes src/archive/hosts.json: films as horror hosts showed them, from titles at the Internet Archive.
What is left of a title without the host is looked up among the films at Wikidata (CC0). A title that matches
none stays in the list as it is. Run it from the repository root: python3 tools/hosts.py"""
import collections
import http.client
import json
import re
import time
from concurrent.futures import ThreadPoolExecutor
from urllib.parse import urlencode
from urllib.request import Request, urlopen

WHO = {"User-Agent": "Request/0.1 (https://github.com/Northcoded/request)"}
# Who, what to search for, and what a title needs to say to be theirs. That part is then taken out of it.
HOSTS = [
    ("Svengoolie", "title:svengoolie", r"(rich koz |jerry bishop |(the )?(son|house) of )?svengoolie('s)?( presents| show)?|screaming yellow theat(er|re)"),
    ("Mystery Science Theater 3000", 'title:mst3k OR title:"mystery science theater"', r"mst ?3 ?k|mystery science theat(er|re)( 3000)?"),
    ("Joe Bob Briggs", 'title:"joe bob" OR title:monstervision OR title:"monster vision"',
     r"(tnt'?s? )?monster ?vision( with| presents)?( joe bob briggs)?|(with |hosted by )?joe bob briggs?('s)?( presents)?( last)?( drive.in)?( theat(er|re))?"),
    ("USA Up All Night", 'title:"up all night"', r"(w/? |with )?rhonda shear|(with )?gilbert gottfried|usa'?s? (network )?up all night( with)?"),
    ("Elvira", 'title:elvira OR title:"movie macabre"', r"elvira'?s? ?movie macabre|movie macabre|elvira ?thriller ?video|(hosted by|presented by) elvira|elvira( mistress of the dark)? (presents|hosts)|elvira'?s? midnight madness"),
    ("Commander USA", 'title:"commander usa"', r"commander usa('?s)?( groovie movies?)?"),
    ("Creature Features", 'title:"creature features" OR title:"creature feature"', r"^creature features?( hosted by al omega)?|bob wilkins|john stanley"),
    ("The Ghoul", 'title:"son of ghoul" OR title:"the ghoul show" OR title:"the ghoul shows" OR title:ghoulardi', r"(the )?ghoul shows?|(the )?son of ghoul( show)?|ghoulardi"),
    ("Big Chuck and Lil’ John", 'title:"big chuck" OR title:hoolihan OR title:BCLJ', r"\bbc ?& ?lj\b|\bbclj\b|(hoolihan ?(&|and) ?)?big chuck( ?,? ?(&|and) lil'? john)?( show)?s?|hoolihan ?& ?bc"),
    ("Chiller Theatre", 'title:"chiller theatre" OR title:"chiller theater" OR title:"chilly billy"', r"chiller (night )?theat(er|re)|chilly billy"),
    ("Cinema Insomnia", 'title:"cinema insomnia" OR title:"mr lobo"', r"cinema insomnia( presents)?|mr\.? lobo"),
    ("Zacherley", "title:zacherley OR title:zacherle", r"(hosted by |john )?zacherley?"),
    ("RiffTrax", "title:rifftrax", r"rifftrax( live| presents)?"),
    ("More hosts", 'title:("horror host" OR "sammy terry" OR "count gore" OR morgus OR "paul bearer" OR "sir graves" OR "bowman body" OR crematia OR madblood OR "vampira show" OR '
     '"grampa presents" OR "grampa\'s sci fi" OR "super scary saturday" OR "fright night theater" OR "shock theater" OR "shock theatre" OR "count floyd" OR "saturday nightmares" OR '
     '"nightmare theater" OR "nightmare theatre" OR "deadly earnest" OR "off beat cinema" OR "dr shock" OR "host of horror" OR "ned the dead")',
     r"\(?horror host\)?|sammy terry|count gore( de vol)?( presents)?|(doctor |dr\.? )?morgus( presents)?|dr\.? paul bearer|sir graves ghastly|bowman body|crematia( mortem)?|(doctor |dr\.? )?madblood|"
     r"vampira show|gran?[dm]?pa presents|grampa'? ?s sci fi hits|(grandpa al lewis )?super scary saturday|fright night theat(er|re)|(midnight )?shock theat(er|re)|count floyd|saturday nightmares|"
     r"nightmare theat(er|re)|deadly earnest|off beat cinema|dr\.? shock|host of horror|ned the dead"),
]
# Openings, interviews, games and podcasts.
OTHER = re.compile(r"\b(interview|tribute|trailer|intro|outro|opening|closing|promos?|bumpers?|commercials? only|clips?|excerpt|memorial|convention|expo|panel|patreon|podcast|reaction|review|"
                   r"behind the scenes|documentary|fan ?film|vlog|unboxing|quiet time|segments?|news story|credits|soundboard|commentary|arango|dublado|livestream)\b", re.I)
JUNK = re.compile(r"\b(with commercials|\d+(st|nd|rd|th) anniversary|sci ?fi|\dx|ifc|boo ?nanza|amvest|w/?o/?c|woc|wc|vhs(rip)?|dvd(rip)?|hd(tv)?|vob|ntsc|xvid|divx|mp ?4|\d{3,4}p|\d+ ?fps|clean copy|replace version|(full|complete) (broadcast|episode|show|movie|film)s?|"
                  r"broadcast( editions?)?|commercials?|no ads|with ads|uncut|restored|remastered|merged?|incomplete|partial|upgrade[d]?|better copy|project mstie|cc|comedy central|sci ?fi channel|syfy|"
                  r"metv|me ?tv|tnt|tbs|wfld|wciu|channel \d+|aired|recorded|airdate|original|version|episode|ep|special|presents|hosted by|hosts?|the movie|horror|double feature|replay|air ?check|tape \d+|part \d+|"
                  r"s ?\d+ ?-?e ?\d+|ktma|k\d\d|friday|saturday|sunday|monday|tuesday|wednesday|thursday|january|february|march|april|may|june|july|august|september|october|november|december|"
                  r"jan|feb|mar|apr|jun|jul|aug|sept?|oct|nov|dec)\b", re.I)
ROMAN = dict(ii="2", iii="3", iv="4", v="5", vi="6", vii="7", viii="8", ix="9", x="10")
# A film made later than this was never on, unless the title says its year.
LAST = {"Svengoolie": 1999, "Mystery Science Theater 3000": 1999, "Joe Bob Briggs": 1999, "USA Up All Night": 1997, "Commander USA": 1988, "RiffTrax": 2020, "Cinema Insomnia": 1990}
# There is a film by every name. These are about the tape.
TAPE = {"collection", "special", "news", "return", "revenge", "doublefeature", "show", "live", "compilation", "tape", "raw", "lastdance", "episodes", "various", "movie", "movies", "christmas",
        "halloweenspecial", "gohome", "best", "horrorhost", "vampire", "dayofreckoning", "host", "bits", "anniversary", "big", "picture", "bigpicture", "finalshow", "lost", "lostepisodes", "highlights"}
SMALL = {"the", "a", "an", "and", "part"}


def ask(url, data=None):
    for turn in range(5):
        try:
            with urlopen(Request(url, data, WHO), timeout=100) as r:
                return json.load(r)
        except (OSError, ValueError, http.client.HTTPException):
            time.sleep(12 * (turn + 1))
    raise SystemExit(url.split("?")[0] + " didn't answer")


def key(name):
    words = re.findall(r"[^\W_]+", re.sub(r"['’`.]", "", name.replace("&", " and ").lower()))
    return "".join(ROMAN.get(w, w) if n else w for n, w in enumerate(words) if w not in SMALL or len(words) < 2)


films = collections.defaultdict(dict)


def names(start):
    where = """?f wdt:P4947 ?t; wdt:P577 ?d; wikibase:sitelinks ?n. hint:Prior hint:rangeSafe true.
        FILTER(?d>="%d-01-01T00:00:00Z"^^xsd:dateTime&&?d<"%d-01-01T00:00:00Z"^^xsd:dateTime) ?f rdfs:label|skos:altLabel ?l FILTER(LANG(?l)="en")""" % (start, start + 1)
    return start, ask("https://query.wikidata.org/sparql", urlencode(dict(query="SELECT ?t ?l ?n WHERE { %s }" % where, format="json")).encode())["results"]["bindings"]


with ThreadPoolExecutor(4) as pool:
    for start, found in pool.map(names, range(1910, 2022)):
        for r in found:
            # A few were typed in wrong.
            if r["t"]["value"].isdigit():
                films[key(r["l"]["value"])].setdefault(int(r["t"]["value"]), [start, int(r["n"]["value"]), r["l"]["value"]])
print(len(films), "names of films", flush=True)
labels = {}


def match(text, last):
    """The film a piece of a title is about: (tmdb, year), and how sure that is."""
    years = [int(y) for y in re.findall(r"\b(19[1-9]\d|20[012]\d)\b", text)]
    bare = re.sub(r"\b(19[1-9]\d|20[012]\d)\b", " ", text)
    pieces = [bare] + re.split(r"\s+[-–|]\s+|:\s+|\(|\)|,\s|\s/\s", bare)
    # The name with something around it. Three words or more, or it could be anything.
    every, sure = bare.split(), len(pieces)
    pieces += [" ".join(every[a:a + n]) for n in range(len(every) - 1, 2, -1) for a in range(len(every) - n + 1)]
    for n, piece in enumerate(pieces):
        k = key(piece)
        if len(k) < 3 or k.isdigit() or k in TAPE or n >= sure and len(k) < 12:
            continue
        found = films.get(k)
        if not found:
            continue
        # The year in the title is the film's, or the night it was on.
        right = [(t, v) for t, v in found.items() if any(abs(v[0] - y) <= 1 for y in years)]
        if not right:
            right = [(t, v) for t, v in found.items() if v[0] <= last]
            if years and max(years) < 1978:
                right = []
        if right:
            t, v = max(right, key=lambda x: x[1][1])
            return t, v[0]
    return None


rows, kept = [], set()
for host, query, mine in HOSTS:
    page, docs = 1, []
    while True:
        d = ask("https://archive.org/advancedsearch.php?" + urlencode([("q", "mediatype:movies AND (%s)" % query),
                ("rows", 200), ("page", page), ("output", "json"), ("sort[]", "identifier asc")] + [("fl[]", f) for f in ("identifier", "title", "item_size", "downloads", "access-restricted-item")]))["response"]
        docs += d["docs"]
        time.sleep(1)
        if len(docs) >= d["numFound"] or not d["docs"]:
            break
        page += 1
    is_mine, got = re.compile(mine, re.I), 0
    for d in docs:
        said = re.sub(r"\s+", " ", str(d["title"])).strip()
        if d["identifier"] in kept or not is_mine.search(said):
            continue
        # Nothing is left out. Someone looks at these before they join a shelf.
        doubt = "locked" if str(d.get("access-restricted-item")).lower() == "true" else "about" if OTHER.search(said) else "clip" if (d.get("item_size") or 0) < 250e6 else None
        kept.add(d["identifier"])
        got += 1
        text = re.sub(r"[\"“”]", "", is_mine.sub(" ", said))
        text = re.sub(r"\b\d{1,4}[-/. ]\d{1,2}[-/. ]\d{2,4}\b|\b(19|20)\d\d[-/ ]\d\d([-/ ]\d\d)?\b(?! ?\))", lambda m: " ", text) if host != "Svengoolie" else text
        text = re.sub(r"^\W*[sk]?\d{1,4}\b(?=\W+\w)|\bC\. ?H\. ?U\. ?D\.", lambda m: " " if m[0][0] not in "C" else "C.H.U.D.", text) if host in ("Mystery Science Theater 3000", "RiffTrax") else re.sub(r"C\. ?H\. ?U\. ?D\.", "C.H.U.D.", text)
        text = re.sub(r"^[\s:–-]*\(?#?\d{3,4}\)?\s*[-–: ]\s*(?=\D)|\b(19|20)\d\d [01]\d( [0-3]\d)?( \d\d[ap]m)?\b|\bs ?\d+ ?ep ?\d+\b|\b\d{1,2}/\d{1,2}/\d{2,4}\b", " ", text, flags=re.I)
        if host in ("Mystery Science Theater 3000", "RiffTrax"):
            # "Turkey Day '91 #8: 207-Wild Rebels (2pm)", "518 - Atomic Brain - Project MSTie"
            text = re.sub(r"^.{0,40}?\b[sk]?\d{3,4}\s*[-–:]\s*|^\W*\d{3,4}\s+|-\s*project mstie.*$|\(\w{3,5}\)", " ", text, flags=re.I)
        plain = re.sub(r"\s+", " ", JUNK.sub(" ", text)).strip(" -:–,.()|#")
        m = None if doubt else match(text.strip(" -:–,.()"), LAST.get(host, 1994)) or match(plain, LAST.get(host, 1994))
        row = dict(host=host, item=d["identifier"], seen=d.get("downloads") or 0, **({"ask": doubt} if doubt else {}))
        if m:
            row.update(tmdb=m[0], year=m[1])
        else:
            row["title"] = said[:140]
        rows.append(row)
    print(host, len(docs), "found,", got, "kept,", sum("tmdb" in r for r in rows if r["host"] == host), "matched,", sum("ask" in r for r in rows if r["host"] == host), "to judge", flush=True)
# The names as Wikidata writes them.
ids = sorted({r["tmdb"] for r in rows if "tmdb" in r})
for n in range(0, len(ids), 200):
    where = "VALUES ?t { %s } ?f wdt:P4947 ?t; rdfs:label ?l FILTER(LANG(?l)='en')" % " ".join('"%d"' % i for i in ids[n:n + 200])
    for r in ask("https://query.wikidata.org/sparql", urlencode(dict(query="SELECT ?t ?l WHERE { %s }" % where, format="json")).encode())["results"]["bindings"]:
        labels[int(r["t"]["value"])] = r["l"]["value"]
for r in rows:
    if "tmdb" in r:
        r["title"] = labels[r["tmdb"]]
rows.sort(key=lambda r: ([h[0] for h in HOSTS].index(r["host"]), "ask" in r, "tmdb" not in r, key(r["title"]), -r["seen"]))
with open("src/archive/hosts.json", "w") as out:
    out.write("[\n" + ",\n".join(json.dumps(r, ensure_ascii=False, separators=(",", ":")) for r in rows) + "\n]\n")
print(len(rows), "recordings,", sum("tmdb" in r for r in rows), "matched to", len(ids), "films")
