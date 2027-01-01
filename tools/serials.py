"""Makes src/archive/serials.json: cliffhanger serials that are at the Internet Archive chapter by chapter.
SERIALS says how many chapters each has, so a copy with one missing shows. Run it from the repository root: python3 tools/serials.py"""
import collections
import http.client
import json
import re
import time
from urllib.parse import quote, urlencode
from urllib.request import Request, urlopen

WHO = {"User-Agent": "Request/0.1 (https://github.com/Northcoded/request)"}
SERIALS = """Fantômas|1913|5
The Perils of Pauline|1914|9
The Exploits of Elaine|1914|14
Les Vampires|1915|10
Judex|1917|12
The Mystery of the Double Cross|1917|15
Tih Minh|1918|12
The Master Mystery|1918|15
The Trail of the Octopus|1919|15
Lightning Bryce|1919|15
Barrabas|1920|12
A Woman in Grey|1920|15
Plunder|1923|15
The Power God|1925|15
Officer 444|1926|10
The King of the Kongo|1929|10
Tarzan the Tiger|1929|15
The Indians Are Coming|1930|12
The Lone Defender|1930|12
The Phantom of the West|1931|10
King of the Wild|1931|12
The Mystery Trooper|1931|10
The Sign of the Wolf|1931|10
The Vanishing Legion|1931|12
The Galloping Ghost|1931|12
The Lightning Warrior|1931|12
Battling with Buffalo Bill|1931|12
Danger Island|1931|12
Detective Lloyd|1932|12
The Airmail Mystery|1932|12
Heroes of the West|1932|12
The Jungle Mystery|1932|12
The Lost Special|1932|12
The Shadow of the Eagle|1932|12
The Last of the Mohicans|1932|12
The Hurricane Express|1932|12
The Devil Horse|1932|12
The Last Frontier|1932|12
Clancy of the Mounted|1933|12
The Phantom of the Air|1933|12
Gordon of Ghost City|1933|12
The Perils of Pauline|1933|12
The Whispering Shadow|1933|12
The Three Musketeers|1933|12
Fighting with Kit Carson|1933|12
The Wolf Dog|1933|12
Mystery Squadron|1933|12
Tarzan the Fearless|1933|15
The Lost Jungle|1934|12
Burn 'Em Up Barnes|1934|12
Law of the Wild|1934|12
Mystery Mountain|1934|12
The Return of Chandu|1934|12
Pirate Treasure|1934|12
The Vanishing Shadow|1934|12
The Red Rider|1934|15
Tailspin Tommy|1934|12
The Phantom Empire|1935|12
The Miracle Rider|1935|15
The Adventures of Rex and Rinty|1935|12
The Fighting Marines|1935|12
The Lost City|1935|12
Queen of the Jungle|1935|12
The New Adventures of Tarzan|1935|12
Rustlers of Red Dog|1935|12
The Call of the Savage|1935|12
The Roaring West|1935|15
Tailspin Tommy in the Great Air Mystery|1935|12
The Adventures of Frank Merriwell|1936|12
Flash Gordon|1936|13
The Phantom Rider|1936|15
Ace Drummond|1936|13
Darkest Africa|1936|15
Undersea Kingdom|1936|12
The Vigilantes Are Coming|1936|12
Robinson Crusoe of Clipper Island|1936|14
The Clutching Hand|1936|15
The Black Coin|1936|15
Custer's Last Stand|1936|15
Shadow of Chinatown|1936|15
Blake of Scotland Yard|1937|15
Jungle Jim|1937|12
Secret Agent X-9|1937|12
Wild West Days|1937|13
Radio Patrol|1937|12
Tim Tyler's Luck|1937|12
Dick Tracy|1937|15
The Painted Stallion|1937|12
SOS Coast Guard|1937|12
Zorro Rides Again|1937|12
Jungle Menace|1937|15
The Mysterious Pilot|1937|15
Flash Gordon's Trip to Mars|1938|15
Flaming Frontiers|1938|15
Red Barry|1938|13
The Lone Ranger|1938|15
The Fighting Devil Dogs|1938|12
Dick Tracy Returns|1938|15
Hawk of the Wilderness|1938|12
The Secret of Treasure Island|1938|15
The Great Adventures of Wild Bill Hickok|1938|15
The Spider's Web|1938|15
Buck Rogers|1939|12
The Phantom Creeps|1939|12
Scouts to the Rescue|1939|12
The Oregon Trail|1939|15
The Lone Ranger Rides Again|1939|15
Daredevils of the Red Circle|1939|12
Dick Tracy's G-Men|1939|15
Zorro's Fighting Legion|1939|12
Flying G-Men|1939|15
Mandrake the Magician|1939|12
Overland with Kit Carson|1939|15
Flash Gordon Conquers the Universe|1940|12
The Green Hornet|1940|13
The Green Hornet Strikes Again|1940|15
Junior G-Men|1940|12
Winners of the West|1940|13
Drums of Fu Manchu|1940|15
Adventures of Red Ryder|1940|12
King of the Royal Mounted|1940|12
Mysterious Doctor Satan|1940|15
The Shadow|1940|15
Terry and the Pirates|1940|15
Deadwood Dick|1940|15
The Green Archer|1940|15
Adventures of Captain Marvel|1941|12
Jungle Girl|1941|15
King of the Texas Rangers|1941|12
Dick Tracy vs Crime Inc|1941|15
Riders of Death Valley|1941|15
Sea Raiders|1941|12
Sky Raiders|1941|12
White Eagle|1941|15
The Spider Returns|1941|15
The Iron Claw|1941|15
Holt of the Secret Service|1941|15
Spy Smasher|1942|12
Perils of Nyoka|1942|15
King of the Mounties|1942|12
Don Winslow of the Navy|1942|12
Gang Busters|1942|13
Junior G-Men of the Air|1942|12
Overland Mail|1942|15
Captain Midnight|1942|15
Perils of the Royal Mounted|1942|15
The Secret Code|1942|15
The Valley of Vanishing Men|1942|15
Batman|1943|15
The Phantom|1943|15
G-Men vs the Black Dragon|1943|15
Daredevils of the West|1943|12
Secret Service in Darkest Africa|1943|15
The Masked Marvel|1943|12
The Adventures of Smilin' Jack|1943|13
Don Winslow of the Coast Guard|1943|13
Adventures of the Flying Cadets|1943|13
Captain America|1944|15
The Tiger Woman|1944|12
Haunted Harbor|1944|15
Zorro's Black Whip|1944|12
The Great Alaskan Mystery|1944|13
Raiders of Ghost City|1944|13
Mystery of the Riverboat|1944|13
The Desert Hawk|1944|15
Black Arrow|1944|15
Manhunt of Mystery Island|1945|15
Federal Operator 99|1945|12
The Purple Monster Strikes|1945|15
Jungle Queen|1945|13
The Master Key|1945|13
Secret Agent X-9|1945|13
The Royal Mounted Rides Again|1945|13
Brenda Starr Reporter|1945|13
The Monster and the Ape|1945|15
Jungle Raiders|1945|15
Who's Guilty|1945|15
The Phantom Rider|1946|12
King of the Forest Rangers|1946|12
Daughter of Don Q|1946|12
The Crimson Ghost|1946|12
The Scarlet Horseman|1946|13
Lost City of the Jungle|1946|13
The Mysterious Mr M|1946|13
Hop Harrigan|1946|15
Chick Carter Detective|1946|15
Son of the Guardsman|1946|15
Son of Zorro|1947|13
Jesse James Rides Again|1947|13
The Black Widow|1947|13
Jack Armstrong|1947|15
The Vigilante|1947|15
The Sea Hound|1947|15
Brick Bradford|1947|15
G-Men Never Forget|1948|12
Dangers of the Canadian Mounted|1948|12
Adventures of Frank and Jesse James|1948|13
Tex Granger|1948|15
Superman|1948|15
Congo Bill|1948|15
Federal Agents vs Underworld Inc|1949|12
Ghost of Zorro|1949|12
King of the Rocket Men|1949|12
The James Brothers of Missouri|1949|12
Radar Patrol vs Spy King|1949|12
Bruce Gentry|1949|15
Batman and Robin|1949|15
Adventures of Sir Galahad|1949|15
The Invisible Monster|1950|12
Desperadoes of the West|1950|12
Flying Disc Man from Mars|1950|12
Cody of the Pony Express|1950|15
Atom Man vs Superman|1950|15
Pirates of the High Seas|1950|15
Don Daredevil Rides Again|1951|12
Government Agents vs Phantom Legion|1951|12
Roar of the Iron Horse|1951|15
Mysterious Island|1951|15
Captain Video|1951|15
Radar Men from the Moon|1952|12
Zombies of the Stratosphere|1952|12
King of the Congo|1952|15
Blackhawk|1952|15
Son of Geronimo|1952|15
Jungle Drums of Africa|1953|12
Canadian Mounties vs Atomic Invaders|1953|12
The Lost Planet|1953|15
The Great Adventures of Captain Kidd|1953|15
Trader Tom of the China Seas|1954|12
Man with the Steel Whip|1954|12
Gunfighters of the Northwest|1954|15
Riding with Buffalo Bill|1954|15
Panther Girl of the Kongo|1955|12
King of the Carnival|1955|12
The Adventures of Captain Africa|1955|15
Perils of the Wilderness|1956|15
Blazing the Overland Trail|1956|15"""
SMALL = {"the", "a", "of", "and", "in", "vs", "versus", "les"}
WORDS = {w: n for n, w in enumerate("zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen".split())}


def get(path):
    for turn in range(4):
        try:
            with urlopen(Request("https://archive.org/" + path, headers=WHO), timeout=60) as r:
                return json.load(r)
        except (OSError, ValueError, http.client.HTTPException):
            time.sleep(15 * (turn + 1))
    return {}


def words(text):
    text = re.sub(r"([a-z])([A-Z0-9])", r"\1 \2", str(text).replace("’", "'"))
    text = re.sub(r"(\d)([A-Za-z])", r"\1 \2", text)
    text = re.sub(r"'", "", text.lower())
    return re.findall(r"[^\W_]+", text)


def core(name):
    return [w for w in words(name) if w not in SMALL]


def number(name, most):
    """Which chapter a file or an item is, and what it is called."""
    text = re.sub(r"([a-z])(\d)", r"\1 \2", re.sub(r"[_+]|%20", " ", name))
    text = re.sub(r"\b(19[1-5]\d|20[012]\d|\d{3,4}p|\d{3,4} ?kb|mp ?4|mpeg ?\d?|x ?264|h ?264)\b", " ", text, flags=re.I)
    found = re.search(r"\b(?:chapters?|chap|chpt|ch|episodes?|epis|eps?|e|parts?|pt|c|serial)[\s.\-#:]*(\d{1,2})(?!\d)", text, re.I) \
        or re.search(r"\bs\s*\d+\s*e\s*(\d{1,2})\b", text, re.I) or re.search(r"(?<![\d.])(\d{1,2})\s*(?:of|-of-)\s*\d{1,2}\b", text) \
        or re.search(r"\b(?:chapter|episode|part)\s+(%s)\b" % "|".join(WORDS), text, re.I) or re.search(r"(?<![\d.])(\d{1,2})(?![\d])", text)
    if not found:
        return None, ""
    n = WORDS.get(found[1].lower()) or int(re.sub(r"\D", "", found[1]) or 0)
    return (n if 1 <= n <= most else None), text[found.end():]


def called(rest, title):
    """The chapter's own name out of what comes after its number."""
    rest = re.sub(r"\.\w{2,4}$|\(.*?\)|\[.*?\]|\b512 ?kb\b|\bof \d+\b|\.ia$|_512kb", " ", rest, flags=re.I)
    rest = re.sub(r"([a-z])([A-Z])", r"\1 \2", rest)
    rest = re.sub(r"[\"“”]", "", re.sub(r"\s+", " ", rest.replace(".", " "))).strip(" -:–,~")
    w = words(rest)
    if not 1 < len(rest) < 60 or not any(len(x) > 2 for x in w) or set(core(rest)) <= set(core(title)) or re.search(r"\b(kb|xvid|dvd|vhs|rip|serial|colori[sz]ed|chapter|episode|edit|edited|part|restored|hd|converted)\b", rest, re.I):
        return ""
    return rest if rest != rest.lower() and rest != rest.upper() else rest.title().replace("'S", "'s")


def videos(data):
    """Each video once, in the version a browser plays."""
    best = {}
    for f in data.get("files", []):
        name, kind = f["name"], str(f.get("format", "")).lower()
        if f.get("private") or not name.lower().endswith((".mp4", ".m4v")) or not ("h.264" in kind or "mpeg4" in kind or "mp4" in kind):
            continue
        if not f.get("sha1") or not f.get("size"):
            continue
        try:
            long = float(f.get("length") or 0)
        except ValueError:
            long = sum(float(p) * 60 ** k for k, p in enumerate(reversed(str(f["length"]).split(":"))))
        stem = re.sub(r"(_512kb|\.ia|_edit)?\.\w+$", "", re.sub(r"\.(mpe?g|avi|mkv|divx|wmv|mov)(?=\.|_512)", "", name, flags=re.I), flags=re.I)
        rank = (2 if "512kb" in name.lower() else 1 if name.lower().endswith(".ia.mp4") else 0)
        if stem not in best or rank < best[stem][0]:
            best[stem] = (rank, dict(file=name, seconds=round(long), bytes=int(f["size"]), sha1=f["sha1"]))
    return best


def asked(title):
    """Every word of it, with an apostrophe and without."""
    out = []
    for w in title.split():
        bare = re.sub(r"[^\w-]", "", w).lower()
        if bare in SMALL or not bare:
            continue
        either = {bare, w.lower().replace("’", "'")} | ({w.lower()[:-2]} if w.lower().endswith("'s") else set())
        out.append("(%s)" % " OR ".join('"%s"' % e for e in sorted(either)))
    return out


metadata = {}
rows, none = [], []
for line in SERIALS.split("\n"):
    title, year, most = line.split("|")
    year, most = int(year), int(most)
    wanted = core(title)
    query = "mediatype:movies AND title:(%s) AND NOT title:(trailer OR trailers)" % " AND ".join(asked(title))
    if len(wanted) < 3:
        query += " AND (title:(chapter OR chapters OR episode OR serial OR ep OR %d) OR subject:(serial OR serials OR cliffhanger OR chapterplay OR cliffhangers) OR description:(serial OR chapters))" % year
    docs = get("advancedsearch.php?" + urlencode([("q", query), ("rows", 90), ("output", "json"), ("sort[]", "downloads desc")] + [("fl[]", f) for f in ("identifier", "title", "year", "item_size", "downloads")])).get("response", {}).get("docs", [])
    time.sleep(.8)
    others = [core(o.split("|")[0]) for o in SERIALS.split("\n") if len(core(o.split("|")[0])) > len(wanted) and set(wanted) < set(core(o.split("|")[0]))]
    sets, loose, names = [], collections.defaultdict(list), {}
    for doc in docs:
        doc["title"] = str(doc["title"])
        said = words(doc["title"])
        # "Batman" is not "Batman and Robin", and a remake has its own year.
        if any(set(o) <= set(said) for o in others) or not set(wanted) <= set(said):
            continue
        years = [int(w) for w in said if re.fullmatch(r"19[1-5]\d", w)]
        if years and all(abs(y - year) > 1 for y in years) or (doc.get("item_size") or 0) < 4e7:
            continue
        item = doc["identifier"]
        if item not in metadata:
            metadata[item] = get("metadata/" + quote(item))
            time.sleep(.7)
        data = metadata[item]
        if (data.get("metadata") or {}).get("access-restricted-item") == "true":
            continue
        have = {}
        every = videos(data)
        for stem, (_, v) in every.items():
            if not 420 <= v["seconds"] <= 3900:
                continue
            n, rest = number(stem.rpartition("/")[2], most)
            if len(every) == 1:
                n, rest = number(str(doc["title"]), most)
            if n is None:
                continue
            if name := called(rest, title):
                names.setdefault(n, name)
            if n not in have or v["bytes"] > have[n]["bytes"]:
                have[n] = dict(v, item=item)
        colour = bool(re.search(r"colou?ri[sz]ed", doc["title"] + item, re.I))
        if len(have) > 2:
            sets.append((len(have), not colour, doc.get("downloads") or 0, have))
        elif have and len(every) < 3:
            for n, v in have.items():
                loose[n].append((not colour, doc.get("downloads") or 0, v))
    whole = {n: max(v, key=lambda x: x[:2])[2] for n, v in loose.items()}
    best = max(sets, key=lambda s: s[:3], default=(0, 0, 0, {}))[3]
    if len(whole) > len(best):
        best, whole = whole, best
    # A hole in the best copy is filled from another one.
    for more in [whole] + [s[3] for s in sorted(sets, key=lambda s: s[:3], reverse=True)]:
        for n, v in more.items():
            best.setdefault(n, v)
    missing = [n for n in range(1, most + 1) if n not in best]
    print(title, year, "%d of %d" % (len(best), most), "missing %s" % missing if best and missing else "", len(docs), flush=True)
    # However few there are, the household sees them, and what is missing.
    if not best:
        none.append("%s (%d)" % (title, year))
        continue
    rows.append(dict(id="%s-%d" % ("-".join(words(title)), year), title=title, year=year, of=most,
                     chapters=[dict(n=n, **({"name": names[n]} if n in names else {}), **best[n]) for n in sorted(best)]))
with open("src/archive/serials.json", "w") as out:
    out.write("[\n" + ",\n".join(json.dumps(r, ensure_ascii=False, separators=(",", ":")) for r in rows) + "\n]\n")
print(len(rows), "serials,", sum(len(r["chapters"]) < r["of"] for r in rows), "with a chapter missing. Not there by chapter:", "; ".join(none))
