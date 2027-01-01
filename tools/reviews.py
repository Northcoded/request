"""Makes src/archive/reviews.json: which films each Siskel & Ebert recording at the Internet Archive reviews,
by its title, its file names or what the uploader wrote. Run it from the repository root: python3 tools/reviews.py"""
import html
import json
import re
import time
from urllib.parse import urlencode
from urllib.request import Request, urlopen

WHO = {"User-Agent": "Request/0.1 (https://github.com/Northcoded/request)"}
SHOW = re.compile(r"siskel|ebert|sneak previews", re.I)


def get(path):
    for turn in range(5):
        try:
            with urlopen(Request("https://archive.org/" + path, headers=WHO), timeout=60) as r:
                return json.load(r)
        except (OSError, ValueError):
            time.sleep(15 * (turn + 1))
    raise SystemExit("archive.org didn't answer")


def films(text):
    """'Jaws' (Roy Scheider) from a description, or Jaws, Nashville & Tommy from a title."""
    text = html.unescape(re.sub(r"<[^>]+>", " ", text)).replace("’", "'").replace("‘", "'")
    quoted = re.findall(r"(?:^|[\s:(,])'((?:[^']|'(?=[a-z]{1,2}\b))+?)'(?=[\s,.;:()!?]|$)", text)
    return [q.strip() for q in quoted if 1 < len(q.strip()) < 80]


def listed(title):
    """The films after the year or the dash of 'Siskel & Ebert (1989) - Batman, Honey I Shrunk the Kids'."""
    found = re.match(r".*?ebert[^-(:]*(?:\((\d{4})\))?\s*[-:]?\s*(.+)$", title, re.I)
    if not found or re.match(r"^[\d/(]|^(january|february|march|april|may|june|july|august|september|october|november|december)\b", found[2], re.I):
        return []
    return [p.strip(" .") for p in re.split(r"\s*[,|]\s*|\s+&\s+(?=[A-Z])|\s+and\s+(?=[A-Z])", found[2]) if len(p.strip(" .")) > 1]


def year(*texts):
    for t in texts:
        if found := re.search(r"\b(19[78]\d|199\d|200\d|2010)\b", str(t or "")):
            return int(found[1])
    return None


query = dict(q='mediatype:movies AND title:(siskel OR "sneak previews") AND NOT title:("howard stern" OR "tonight show" OR beta OR tape)', rows=600, output="json")
docs = get("advancedsearch.php?" + urlencode(query) + "&fl[]=identifier&fl[]=title")["response"]["docs"]
rows = []
for doc in docs:
    data = get("metadata/" + doc["identifier"])
    time.sleep(.6)
    meta = data.get("metadata") or {}
    title, about = str(doc["title"]), " ".join(meta["description"]) if isinstance(meta.get("description"), list) else str(meta.get("description") or "")
    if not SHOW.search(title):
        continue
    videos = [f for f in data.get("files", []) if f["name"].lower().endswith((".mp4", ".mkv", ".avi", ".m4v", ".mpg", ".mpeg")) and f.get("source") == "original"]
    if len(videos) > 5:
        # A set: every file says what it is about.
        for f in videos:
            folder, _, name = f["name"].rpartition("/")
            stem = re.sub(r"\.\w+$", "", name)
            said = listed(stem) if "ebert" in stem.lower() else [stem.strip()]
            if said and year(stem, folder):
                rows.append(dict(item=doc["identifier"], file=f["name"], year=year(stem, folder), films=said))
        continue
    said = films(about) or listed(title)
    when = year(title, meta.get("date"), about)
    if said and when:
        rows.append(dict(item=doc["identifier"], title=title, year=when, films=said))
rows.sort(key=lambda r: (r["year"], r["item"], r.get("file", "")))
with open("src/archive/reviews.json", "w") as out:
    out.write("[\n" + ",\n".join(json.dumps(r, ensure_ascii=False, separators=(",", ":")) for r in rows) + "\n]\n")
print(len(rows), "recordings,", sum(len(r["films"]) for r in rows), "reviews")
