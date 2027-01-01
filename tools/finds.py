"""Makes the lists in src/archive/finds: what is at the Internet Archive that goes with a film, and which film.
Searches are kept in a folder in the temporary one, so a second run only matches again.
Run it from the repository root: python3 tools/finds.py [kind ...]"""
import html
import json
import re
import sys
import tempfile
from pathlib import Path

import filmnames

KEPT = Path(tempfile.gettempdir()) / "request-finds"
KEPT.mkdir(exist_ok=True)
OUT = Path("src/archive/finds")
MORE = "description", "date", "year", "item_size", "downloads", "subject"
TAPED = ('title:("blank tape" OR "blank vhs" OR "vhs tape" OR "home recording" OR "home recordings" OR "recorded from tv" OR "recorded off" OR "off air" OR "taped from" OR "tv recording" OR '
         '"tv recordings" OR "vhs recording" OR "vhs recordings" OR betamax OR woc OR "with commercials" OR "original commercials" OR "with ads" OR "tape transfer" OR unlabeled OR "mystery tape" OR "dvd transfer")')
BIG = "mediatype:movies AND item_size:[250000000 TO 900000000000] AND "
ALL = {}
MONTHS = "January February March April May June July August September October November December".split()


def said(v):
    return " ".join(map(str, v)) if isinstance(v, list) else str(v or "")


def lines(d):
    text = said(d.get("description"))
    text = re.sub(r"<(br|/p|/div|/li|/h\d)[^>]*>", "\n", text, flags=re.I)
    return [re.sub(r"\s+", " ", x).strip() for x in html.unescape(re.sub(r"<[^>]+>", " ", text)).split("\n") if x.strip()]


def found(name, query, *fields):
    """What a search finds, kept for the next run."""
    path = KEPT / (name + ".json")
    if not path.exists():
        path.write_text(json.dumps(filmnames.search(query, *(fields or MORE))))
    return json.loads(path.read_text())


def item(i):
    """What the Archive says about one item, kept too."""
    path = KEPT / "items" / (i + ".json")
    if not path.exists():
        path.parent.mkdir(exist_ok=True)
        path.write_text(json.dumps(filmnames.ask("https://archive.org/metadata/" + i)))
    return json.loads(path.read_text())


def day(text):
    """(when it was, as somebody reads it)"""
    text = str(text or "")
    m = re.match(r"(\d{4})(?:-(\d\d))?(?:-(\d\d))?", text)
    if not m or not 1900 <= int(m[1]) <= 2024:
        return None, ""
    y, mo, d = int(m[1]), int(m[2] or 0), int(m[3] or 0)
    if not 1 <= mo <= 12 or (mo, d) == (1, 1):
        return y, str(y)
    return y, "%s %s%d" % (MONTHS[mo - 1], "%d, " % d if d else "", y)


NETWORKS = [
    ("TBS", r"\bW?TBS\b|superstation"), ("TNT", r"\bTNT\b"), ("USA Network", r"\bUSA\b(?! (today|for|vs))"), ("HBO", r"\bHBO\b"), ("Showtime", r"\bShowtime\b"), ("Cinemax", r"\bCinemax\b"),
    ("The Movie Channel", r"\bThe Movie Channel\b|\bTMC\b"), ("Encore and Starz", r"\bStarz\b|\bEncore\b(?! presentation)"), ("AMC", r"\bAMC\b|American Movie Classics"), ("TCM", r"\bTCM\b|Turner Classic"),
    ("Sci-Fi Channel", r"\bsci-?\s?fi channel\b|\bSCI ?FI\b|\bSyFy\b"), ("Comedy Central", r"comedy central"), ("Disney Channel", r"disney channel"), ("Cartoon Network", r"cartoon network"),
    ("Nickelodeon", r"nickelodeon|\bnick\b"), ("Family Channel", r"family channel|abc family|fox family"), ("Lifetime", r"\bLifetime\b"), ("FX", r"\bFX\b|\bfXM\b"), ("MTV and VH1", r"\bMTV\b|\bVH-?1\b"),
    ("YTV and Teletoon", r"\bYTV\b|teletoon"), ("CBC", r"\bCBC\b"), ("CTV, Global and Citytv", r"\bCTV\b|\bGlobal( TV)?\b|city ?tv|\bCFCF\b|\bCKWS\b|\bCHCH\b|\bBCTV\b|\bCITY\b"), ("TVOntario", r"\bTVO\b|tvontario"),
    ("WGN", r"\bWGN\b"), ("WPIX", r"\bWPIX\b"), ("The WB and UPN", r"\bThe WB\b|\bWB ?\d+\b|\bUPN\b"), ("PBS", r"\bPBS\b|\bW(NET|GBH|TTW)\b"),
    ("FOX", r"\bFOX\b"), ("NBC", r"\bNBC\b"), ("ABC", r"\bABC\b"), ("CBS", r"\bCBS\b"), ("BBC and ITV", r"\bBBC ?\d?\b|\bITV\b|channel 4|channel 5"), ("Other channels", r"\b[WK][A-Z]{2,3}(-?TV)?\b|channel \d+|\bTV\b"),
]
NETWORKS = [(n, re.compile(x, 0 if n in ("USA Network", "FOX", "AMC", "TCM", "FX", "Lifetime", "Encore and Starz", "Nickelodeon", "CTV, Global and Citytv", "Other channels", "The WB and UPN", "ABC", "TBS", "Showtime") else re.I)) for n, x in NETWORKS]


def network(*texts):
    for text in texts:
        for name, sign in NETWORKS[:-1]:
            if sign.search(text):
                return name
    return "Other channels"


NAMED = re.compile(r"([^()\[\]|;•\n\"“”]{2,90}?)[\"”]?\s*[(\[](?:[A-Za-z' ]{0,20})((?:19|20)\d\d)[^)\]]{0,25}[)\]]")
SMALLTALK = re.compile(r"\b(promos?|trailers?|commercials?|previews?|spots?|ads?|teaser|bumper|credits|ending|clip|advert|advertis\w+|coming soon|up next|intro|outro|scene|sneak|premiere ad|vhs ad|toys?|opening)\b", re.I)
LEAD = re.compile(r"^.*?(?:\d{1,2}[:.]\d\d(?:[:.]\d\d)?(?: ?[ap]m)?|^\W*\d{1,2}[.):]|^\W*[-–*•]+)\s*[-–:]?\s*", re.I)


def pieces(name):
    """A name, and what is left when the words before it turn out to be something else."""
    name = re.sub(r"^\W+|\W+$", "", name)
    yield name
    short = LEAD.sub("", name)
    if short != name:
        yield short
    for cut in (r"\s[-–—|/]\s|:\s|,\s| then | and then | followed by |\. ",):
        parts = re.split(cut, name)
        if len(parts) > 1:
            yield parts[-1]


def films_in(text, last=2012):
    """Films a text names with their years."""
    out = []
    for m in NAMED.finditer(text):
        y = int(m[2])
        if y > last:
            continue
        for name in pieces(m[1]):
            k = filmnames.key(name)
            hit = len(k) > 1 and filmnames.best(ALL.get(k), y)
            if hit:
                out.append((hit, m.start()))
                break
    return out


SETS = {
    "woc-movies-1990": None, "woc-movies-1991-pt1": None, "woc-movies-1991-pt2": None, "woc-movies-1992": None, "woc-movies-1996": None, "woc-movies-1997": None,
}


def pick_file(files, name):
    """The version of a video a browser plays."""
    mine = [f for f in files if f.get("original") == name and f["name"].lower().endswith(".mp4")]
    return min(mine, key=lambda f: (not f["name"].endswith(".ia.mp4"), f["name"]))["name"] if mine else name


def still(i, files, name):
    stem = re.sub(r"\.\w{2,4}$", "", name)
    own = sorted(f["name"] for f in files if f["name"].startswith("%s.thumbs/%s_" % (i, stem)) and f["name"].endswith(".jpg"))
    return own[len(own) // 4] if own else ""


def set_rows(i, title, whole_year, downloads):
    """A row for each film in an item of many files."""
    data = item(i)
    files = data.get("files", [])
    place = said(data.get("metadata", {}).get("title")) + " " + said(data.get("metadata", {}).get("description"))[:300]
    for f in files:
        name = f["name"]
        if f.get("source") != "original" or not re.search(r"\.(mp4|mkv|mpe?g|avi|ts|m4v|mov)$", name, re.I) or not re.fullmatch(r"[\d.]+", str(f.get("length", ""))) or float(f["length"]) < 2400:
            continue
        bare = re.sub(r"\.\w{2,4}$", "", name.split("/")[-1]).replace("_", " ")
        m = re.match(r"\[((?:19|20)\d\d)-(\w\w)-([\w &]+)\] (.*)$", bare)
        if m:
            when = "%s%s%s" % (m[1], "-" + m[2] if m[2].isdigit() else "", "-" + m[3][:2] if m[3][:2].isdigit() else "")
            hits = [h for h, _ in films_in(m[4].split("[")[0] + " ", int(m[1]))] or [h for h, _ in films_in(m[4], int(m[1]))]
            tags = re.findall(r"\[([^\]]+)\]", m[4])
            net, label = network(" ".join(tags)), re.sub(r"\s*\[.*", "", m[4])
        else:
            when, net = str(whole_year or ""), network(bare, place)
            hits, label = [h for h, _ in films_in(bare + " ", 2012)], re.sub(r"^\d{4}\. ", "", bare)
            if not hits:
                y = re.match(r"(\d{4})\. ", bare)
                hit = filmnames.best(ALL.get(filmnames.key(re.sub(r"\(.*", "", label))), int(y[1]) if y else None, whole_year or 2005)
                hits = [hit] if hit else []
        yield dict(item=i, file=pick_file(files, name), title=label.strip(" -"), films=hits, what=[net, day(when)[1]], shelf=net, seen=downloads, art=still(i, files, name))


def tape():
    docs = {}
    for name, query in (("vhsvault", BIG + "collection:vhsvault"), ("vhsmovies", BIG + "collection:(vhsmovies OR vhstvshows OR vhskids)"),
                        ("words", BIG + "NOT collection:(tvnews OR tvarchive OR vhsvault) AND " + TAPED),
                        ("subjects", BIG + 'NOT collection:(tvnews OR tvarchive OR vhsvault) AND subject:("with commercials" OR "original commercials" OR "off air" OR "off-air" OR "tv recording" OR '
                         '"home recording" OR "vhs recording" OR "recorded from tv" OR "blank tape" OR woc OR betamax)')):
        for d in found(name, query, *MORE, "collection"):
            docs.setdefault(d["identifier"], d)
    print(len(docs), "tapes to read")
    rows, sets = [], set()
    multi = KEPT / "sets.json"
    for i in list(SETS) + (json.loads(multi.read_text()) if multi.exists() else []):
        got = list(set_rows(i, "", day(docs.get(i, {}).get("date"))[0], docs.get(i, {}).get("downloads") or 0))
        if sum(bool(r["films"]) for r in got) > 1 or i in SETS:
            rows += got
            sets.add(i)
    OFF = re.compile(r"\b(woc|w/?o/?c|wc|with (the )?(original )?(commercials|ads)|w/ ?(ads|commercials)|(un)?edited for tv|broadcast|aired|airing|recorded|recordings?|taped|off[- ]air|blank (vhs|tape)|betamax|vcr|home ?tape|"
                     r"(original )?commercials|tv version|promo breaks)\b", re.I)
    STORE = re.compile(r"\b(opening to|closing to|vhs rip|dvd rip|dvdrip|vhsrip|bluray|screener|full vhs|retail|(19|20)\d\d (uk |us |canadian )?vhs|laser ?disc|dvd iso|trailers)\b", re.I)
    for i, d in docs.items():
        if i in sets:
            continue
        title, about = said(d["title"]), lines(d)
        low = title + " " + " ".join(about)[:3000]
        if not OFF.search(low) or STORE.search(title) or re.search(r"\b(commercials|promos|bumpers|ad breaks?|station ids?|news(cast)?|trailers?)\b", title, re.I) and not re.search(r"\b(with|w/|original|and)\b.{0,12}commercials|movie", title, re.I):
            continue
        y, when = day(d.get("date") or d.get("year"))
        gb = (d.get("item_size") or 0) / 1e9
        if y and y > 2012:
            # The day of the upload.
            y, when = None, ""
        hits = {}
        for hit, _ in films_in(title, y or 2012):
            hits[hit[0]] = (hit, None)
        for n, line in enumerate(about[:120]):
            around = line if len(line) < 400 else ""
            for hit, at in films_in(line, y or 2012):
                near = (line[max(0, at - 30):at + 130] if len(line) >= 400 else around)
                hits.setdefault(hit[0], (hit, "mention" if SMALLTALK.search(near) else None))
        # A tape that names its films without their years, one to a line.
        if re.search(r"blank|tape|recording|movies|vhs #", title, re.I):
            for line in [re.sub(r"\s*\(.*", "", x) for x in about[:60] if len(x) < 70] + re.split(r",\s|;\s|\s[-/+&]\s|:\s", title):
                for name in pieces(line) if line else ():
                    k = filmnames.key(name)
                    hit = filmnames.best(ALL.get(k), None, y or 2000) if len(k) > 8 and len(name.split()) > 1 else None
                    if hit and ALL[k][hit[0]][1] >= 12:
                        hits.setdefault(hit[0], (hit, None))
                        break
        sure = [h for h, why in hits.values() if not why]
        if not hits or len(sure) > 14:
            continue
        net = network(title, " ".join(about)[:1200])
        # Two hours fit in less than this only when it isn't all of the film.
        small = gb < .25 * max(1, len(sure))
        for group, why in ((sure, "clip" if small else None), ([h for h, w in hits.values() if w], "mention")):
            if group:
                rows.append(dict(item=i, title=title if why == "mention" or not sure else "", films=group, what=[net, when], shelf=net, seen=d.get("downloads") or 0, **({"ask": why} if why else {})))
                break
    finish("tape", rows)


def nearby(name, y, before=1, after=1, least=0):
    """The film by this name from around a year."""
    right = [(t, v) for t, v in ALL.get(filmnames.key(name), {}).items() if y - before <= v[0] <= y + after and v[1] >= least]
    if right:
        t, v = max(right, key=lambda x: x[1][1])
        return t, v[0]
    return None


def listed(text, y, before=1, after=1, least=0):
    """Films in a list of names. Some names have commas of their own, so the longest that fits wins."""
    bits = [b for b in re.split(r"(\s*(?:,|;|\||/|&| and |\"|“|”|'(?=[A-Z])|(?<=[a-z!?.])'(?=[\s,(.])|\n|\. |\bplus\b)\s*)", text) if b is not None]
    out, n = [], 0
    while n < len(bits):
        for end in range(min(len(bits), n + 7), n, -1):
            name = re.sub(r"\s*\([^)]*\)?$|^(and|the movies:?|this week:?|reviews?( include| of)?|included:?)\s+", "", "".join(bits[n:end]).strip(" ,;|/&'\"“”:.-"), flags=re.I)
            hit = len(filmnames.key(name)) > 1 and nearby(name, y, before, after, least)
            if hit:
                if hit not in out:
                    out.append(hit)
                n = end - 1
                break
        n += 1
    return out


DATED = re.compile(r"\b(\d{1,2})/(\d{1,2})/(\d{4})\b|\b(" + "|".join(MONTHS) + r")\s+(?:(\d{1,2})(?:st|nd|rd|th)?,?\s+)?((?:19|20)\d\d)\b|\b((?:19|20)\d\d)-(\d\d)(?:-(\d\d))?\b")


def when(*texts):
    """A day somebody wrote, as year-month-day."""
    for text in texts:
        m = DATED.search(text)
        if m and m[1]:
            return "%s-%02d-%02d" % (m[3], int(m[1]), int(m[2]))
        if m and m[4]:
            return "%s-%02d%s" % (m[6], MONTHS.index(m[4]) + 1, "-%02d" % int(m[5]) if m[5] else "")
        if m:
            return m[7] + "-" + m[8] + ("-" + m[9] if m[9] else "")
    for text in texts:
        m = re.search(r"\b(19[3-9]\d|20[01]\d)\b", text)
        if m:
            return m[1]
    return ""


SHOWS = [("Siskel & Ebert", r"siskel (&|and) ebert"), ("Ebert & Roeper", r"ebert (&|and) roeper"), ("Roger Ebert & the Movies", r"roger ebert (&|and) the movies"), ("Sneak Previews", r"sneak previews s\d|sneak previews.*(siskel|ebert|lyons|gabler)"),
         ("At the Movies", r"at the movies.*(siskel|ebert|roeper|phillips|lyons|mankiewicz|scott)")]


def single(title):
    """The one film a short clip is about. Nobody wrote down when it was on."""
    name = re.sub(r"(?<=[a-z])(?=[A-Z])", " ", title)
    for _, x in SHOWS:
        name = re.sub(x, " ", name, flags=re.I)
    name = re.sub(r"[(\[].*$|\b(reviews?|the movies|part \d.*)\b", " ", name, flags=re.I).strip(" -:–")
    right = [(t, v) for t, v in ALL.get(filmnames.key(name), {}).items() if 1974 <= v[0] <= 2010 and v[1] >= 6]
    if len(filmnames.key(name)) < 2 or not right:
        return []
    t, v = max(right, key=lambda x: x[1][1])
    return [(t, v[0])]


def review():
    docs = found("review", 'mediatype:movies AND (title:(siskel OR ebert OR "sneak previews" OR "at the movies") OR subject:("siskel and ebert" OR "siskel & ebert"))', *MORE)
    rows = []
    for d in docs:
        title, about = said(d["title"]), " ".join(lines(d))
        show = next((n for n, x in SHOWS if re.search(x, title, re.I)), None)
        if not show or re.search(r"reichs|outakes|blooper", title, re.I):
            continue
        on = when(title, about)
        y = int(on[:4]) if on and 1975 <= int(on[:4]) <= 2011 else None
        hits = []
        if y:
            named = re.sub(r"^.*?(?:\d{4}\)?\s*[-:–]|ebert|roeper|S\d+E\d+\s*-)\s*[:–-]?\s*", "", title, count=1, flags=re.I)
            hits = listed(named, y)
            m = re.search(r"(review(s|ed)?( include[sd]?)?( of)?|this week|included)\s*:?\s*(.{5,900}?)(\(C\)|$|Please|Thanks)", about, re.I)
            if m:
                hits += [h for h in listed(m[5], y, least=3) if h not in hits]
        whole = said(d["title"])
        rows.append(dict(item=d["identifier"], title=whole, films=hits, what=[show, day(on)[1]], shelf=show, seen=d.get("downloads") or 0, ))
        if not hits:
            rows[-1]["films"] = single(title)
    # One upload holds many episodes, and says in the names of its files which ones.
    for i in [d["identifier"] for d in docs if re.search(r"complete siskel", said(d["title"]), re.I)]:
        rows = [r for r in rows if r["item"] != i]
        data = item(i)
        for f in data.get("files", []):
            if f.get("source") != "original" or not re.search(r"\.(mp4|mkv|avi|mpe?g|m4v|mov|webm)$", f["name"], re.I):
                continue
            bare = re.sub(r"\.\w{2,4}$", "", f["name"].split("/")[-1]).replace("_", " ")
            on = when(bare)
            y = int(on[:4]) if on else None
            rows.append(dict(item=i, file=pick_file(data["files"], f["name"]), title=bare, films=(listed(re.sub(r"^.*?\d{4}\)?\s*[-:–]?\s*", "", bare), y) if y else []) or single(bare), what=["Siskel & Ebert", day(on)[1]], shelf="Siskel & Ebert", art=still(i, data["files"], f["name"])))
    finish("review", rows)


PLAYS = [("Lux Radio Theatre", r"lux( radio)? ?(theat(er|re)|presents)?"), ("Screen Guild Theater", r"(the )?(lady esther |gulf |camel )?(presents )?(the )?(camel )?screen guild( theat(er|re)| players)?"), ("Screen Directors Playhouse", r"(nbc )?screen director'?s'? (playhouse|guild)"),
         ("Academy Award Theater", r"academy award( theat(er|re))?"), ("Hollywood Star Playhouse", r"hollywood star playhouse"), ("Hollywood Star Time", r"hollywood star ?time"), ("Campbell Playhouse", r"(the )?campbell playhouse")]
SOUND = re.compile(r"\.(mp3|ogg|m4a|flac)$", re.I)


def play(name, on):
    """The film a play on the radio was made from."""
    y = int(on[:4]) if on else 1952
    if not 1930 <= y <= 1960:
        y = 1952
    name = re.sub(r"\b(with|starring|guests?|w/)\b.*$|\([^)]*\)|\[[^\]]*\]|\b(afrs|rehearsal|episode|ep)\b.*$", "", name, flags=re.I)
    for n in pieces(name.strip(" -_.,'\"")):
        right = [(t, v) for t, v in ALL.get(filmnames.key(n), {}).items() if 1915 <= v[0] <= y + 1 and v[1] >= 2]
        if right and len(filmnames.key(n)) > 2:
            # Most plays came a few years after the film.
            t, v = max(right, key=lambda x: (y - x[1][0] <= 14, x[1][1], x[1][0]))
            return t, v[0]
    return None


def radio():
    docs = found("radio", 'mediatype:audio AND title:(lux OR "screen guild" OR "screen directors playhouse" OR "screen director\'s playhouse" OR "academy award" OR "hollywood star playhouse" OR "hollywood star time" OR '
                 '"hollywood startime" OR "campbell playhouse" OR "screen guild players") AND title:(radio OR theater OR theatre OR playhouse OR award OR time OR players OR startime)', *MORE)
    rows = []
    for d in docs:
        title = said(d["title"])
        show = next(((n, m) for n, x in PLAYS for m in [re.search(x, title, re.I)] if m), None)
        if not show or re.search(r"podcast|nominee|discussed|winners|oscars? \d{4}|20[12]\d (academy|oscar)", title, re.I):
            continue
        name, m = show
        rest = (title[:m.start()] + " " + title[m.end():])
        mb = (d.get("item_size") or 0) / 1e6
        many = mb > 150 or not filmnames.key(re.sub(r"[\W\d]+|season|single|episodes?|complete|collection|series", " ", rest, flags=re.I))
        if not many:
            on = when(rest, " ".join(lines(d))[:400])
            hit = play(DATED.sub(" ", rest), on)
            rows.append(dict(item=d["identifier"], title=re.sub(r"\s+", " ", DATED.sub(" ", rest)).strip(" -–:_.\"'()") or title, films=[hit] if hit else [], what=[name, day(on)[1]], shelf=name, seen=d.get("downloads") or 0))
            continue
        if (d.get("downloads") or 0) < 400:
            continue
        data = item(d["identifier"])
        here = [f for f in data.get("files", []) if f.get("source") == "original" and SOUND.search(f["name"])]
        if not 2 <= len(here) <= 2000:
            continue
        for f in here:
            bare = re.sub(r"[_]+", " ", SOUND.sub("", f["name"].split("/")[-1]))
            on = re.search(r"\b(\d\d(?:\d\d)?)-(\d\d)-(\d\d)\b", bare)
            on = "%s-%s-%s" % (on[1] if len(on[1]) == 4 else "19" + on[1], on[2], on[3]) if on else when(bare)
            own = next((n for n, x in PLAYS if re.search(x, bare, re.I)), name)
            # "RadioTheatre1938-12-12-197TheScarletPimpernel", "460407 Hangover Square", "SDP 51-09-07 Broken Arrow {James Stewart}"
            rest = bare if " " in bare.strip() else re.sub(r"(?<=[a-z!?.])(?=[A-Z0-9])|(?<=\d)(?=[A-Z][a-z])", " ", bare)
            six = re.search(r"\b([3-5]\d)([01]\d)([0-3]\d)\b", rest)
            on = on or ("19%s-%s-%s" % six.groups() if six else "")
            rest = re.sub(r"\b(?:19)?[3-5]\d-[01x][\dx]-[0-3x][\dx]\b(\W*\d{1,4}\b)?|\b[3-5]\d[01]\d[0-3]\d\b|\{[^}]*\}|\b(radio theat(re|er)|sgt|sdp|aat|hst|hsp|lrt|otrr)\b", " ", rest, flags=re.I)
            for _, x in PLAYS:
                rest = re.sub(x, " ", rest, flags=re.I)
            rest = re.sub(r"\b\d{2,4}-\d\d-\d\d\b|\(?\bep ?\d+\)?|^\W*([01]\d-[0-3]\d)?\W*(\d{1,4}r?\b(?! (leagues|men|sons|grand|arms|street|boys)))?|\bxx\b", " ", DATED.sub(" ", rest), flags=re.I)
            label = re.sub(r"\s*\([^)]*$", "", re.sub(r"\s+", " ", rest)).strip(" -–:_.,'\"()*")
            if not filmnames.key(label):
                continue
            hit = play(label, on)
            mine = [g["name"] for g in data["files"] if g.get("original") == f["name"] and g["name"].endswith(".mp3")]
            rows.append(dict(item=d["identifier"], file=f["name"] if f["name"].lower().endswith(".mp3") or not mine else mine[0], title=label, films=[hit] if hit else [], what=[own, day(on)[1]], shelf=own, seen=(d.get("downloads") or 0) // len(here)))
    finish("radio", rows)


MACHINES = [("Arcade", r"internetarcade"), ("Nintendo", r"^nes$"), ("Super Nintendo", r"^snes"), ("Game Boy", r"^(gameboy|gbcolor|gba)$"), ("Sega Genesis", r"genesis|megadriv"), ("Sega Master System", r"^(sms|smsj)"), ("Game Gear", r"gamegear"),
            ("PlayStation", r"^psx"), ("Atari 2600", r"a2600"), ("Atari 7800 and 5200", r"a7800|a5200"), ("ColecoVision", r"coleco"), ("Commodore 64", r"vice"), ("Amiga", r"sae"), ("Apple II", r"apple2"), ("Atari computers", r"a800|a130|atarist"),
            ("ZX Spectrum", r"spec|zx81"), ("Amstrad", r"cpc"), ("PC", r"dosbox|pc98"), ("Mac", r"mac"), ("Flash", r"ruffle|flash")]


def game():
    docs = found("game", "mediatype:software AND emulator:*", "emulator", "collection", "year", "downloads", "description")
    related = KEPT / "games-at-wikidata.json"
    if not related.exists():
        out = []
        named = " ?g rdfs:label ?l FILTER(LANG(?l)='en'||LANG(?l)='mul') OPTIONAL{?g wdt:P577 ?d}"
        for where in ("?g wdt:P31 wd:Q7889; wdt:P144 ?f. ?f wdt:P4947 ?t.", "?f wdt:P4947 ?t; wdt:P4969 ?g. ?g wdt:P31 wd:Q7889."):
            for r in filmnames.sparql(where + named, "DISTINCT ?t ?l ?d"):
                if r["t"]["value"].isdigit():
                    out.append([int(r["t"]["value"]), r["l"]["value"], r.get("d", {}).get("value", "")[:4], False])
        # Films and games of one series, asked for apart because together they are too much.
        series = {}
        for r in filmnames.sparql("?f wdt:P8345 ?s; wdt:P4947 ?t.", "DISTINCT ?t ?s"):
            if r["t"]["value"].isdigit():
                series.setdefault(r["s"]["value"], []).append(int(r["t"]["value"]))
        for r in filmnames.sparql("?g wdt:P8345 ?s; wdt:P31 wd:Q7889." + named, "DISTINCT ?s ?l ?d"):
            for t in series.get(r["s"]["value"], []):
                out.append([t, r["l"]["value"], r.get("d", {}).get("value", "")[:4], True])
        related.write_text(json.dumps(out))
    years = {t: v for found_ in ALL.values() for t, v in found_.items()}
    by = {}
    for t, label, y, series in json.loads(related.read_text()):
        if t not in years:
            continue
        # In a series the film is the one that came out just before the game.
        gap = int(y) - years[t][0] if y.isdigit() else 50
        good = (series, gap < -1 or gap > 12, abs(gap), -years[t][1])
        k = filmnames.key(label)
        if not series or -1 <= gap <= 4:
            if k not in by or good < by[k][0]:
                by[k] = (good, t)
    best = {}
    for d in docs:
        spots = d["collection"] if isinstance(d.get("collection"), list) else [d.get("collection") or ""]
        title = said(d["title"])
        if "demos" in " ".join(spots) or re.search(r"\b(demo|trainer|crack|intro|sid|disk ?mag)\b", title, re.I):
            continue
        emu = said(d.get("emulator"))
        machine = next((n for n, x in MACHINES if re.search(x, " ".join(spots) if n == "Arcade" else emu)), "Arcade" if "arcade" in " ".join(spots) else None)
        if not machine:
            continue
        name = re.sub(r"\s*[(\[].*$|\s+(v\d.*|disk \d.*|side \d.*)$|^(the )?(official )?(game of )?", "", title, flags=re.I).strip(" -")
        name = re.sub(r"[:\-–]?\s*(the )?(video|computer|official|movie|arcade)? ?game$", "", name, flags=re.I).strip()
        k = filmnames.key(name)
        hit, why = None, None
        y = d.get("year") if isinstance(d.get("year"), int) else None
        ym = re.search(r"(?<!\d)(19[78]\d|199\d|20[01]\d)(?!\d)", title + " " + d["identifier"])
        y = y or (int(ym[1]) if ym else None)
        # Two films can share a name. The one from around the game's own year is meant.
        same = [(t, v) for t, v in ALL.get(k, {}).items() if y and v[1] >= 10 and -4 <= y - v[0] <= 8]
        if k in by and same:
            t, v = max(same, key=lambda x: x[1][1])
            hit = (t, v[0])
        elif k in by and y and y - years[by[k][1]][0] < -5:
            hit, why = (by[k][1], years[by[k][1]][0]), "name"
        elif k in by:
            t = by[k][1]
            hit = (t, years[t][0])
        else:
            right = [(t, v) for t, v in ALL.get(k, {}).items() if v[1] >= 25 and len(k) > 5 and (not y or -1 <= y - v[0] <= 8)]
            if right and y and re.search(r"\b(film|movie|motion picture)\b", said(d.get("description")), re.I):
                t, v = max(right, key=lambda x: x[1][1])
                hit, why = (t, v[0]), None if re.search(r"(based (up)?on|from|of) the (\d{4} )?(hit |blockbuster |\w+ )?(film|movie|motion picture)", said(d.get("description")), re.I) else "name"
        if not hit:
            continue
        row = dict(item=d["identifier"], title=name, films=[hit], what=[machine, str(d["year"]) if d.get("year") else ""], shelf=machine, seen=d.get("downloads") or 0, **({"ask": why} if why else {}))
        # There are a dozen dumps of most cartridges. The one people play most stands for them.
        at = (hit[0], machine, k)
        if at not in best or row["seen"] > best[at]["seen"]:
            best[at] = row
    finish("game", list(best.values()))


def script():
    docs = found("script", 'mediatype:texts AND (title:(screenplay OR "shooting script" OR "movie script" OR "film script" OR "original script" OR "production script" OR "final draft") OR subject:(screenplay OR "movie script" OR "film script"))', *MORE)
    rows = []
    for d in docs:
        title, about = said(d["title"]), " ".join(lines(d))
        ym = re.search(r"[(\[](19[1-9]\d|20[0-2]\d)[)\]]", title)
        name = re.sub(r"[(\[].*$", "", title) if ym else re.sub(r"[\s:,–-]*\b(the )?(original |complete |full |movie |film |final |first |second |third |shooting |production |revised |undated|\d+(st|nd|rd|th) )*(draft|script|screenplay|scan|treatment)s?\b.*$|[(\[].*$|\.pdf.*$", "", title, flags=re.I)
        name = re.sub(r"\s+(movie|film|shooting|original)$", "", name.strip(" -:–,\"'"), flags=re.I)
        hit = None
        if ym:
            hit = nearby(name, int(ym[1]))
        elif name and name != title.strip() and len(filmnames.key(name)) > 3:
            on = re.search(r"\b(19[3-9]\d|20[0-2]\d)\b", about)
            right = [(t, v) for t, v in ALL.get(filmnames.key(name), {}).items() if v[1] >= 8]
            if on and right:
                right = [(t, v) for t, v in right if -2 <= v[0] - int(on[1]) <= 6] or right
            if right:
                t, v = max(right, key=lambda x: x[1][1])
                hit = (t, v[0])
        if not hit:
            continue
        book = re.search(r"\d+ p\.|\bby\b.*\bwith an introduction|cm\b", about[:200])
        draft = re.search(r"((\w+ )?(revised |final |first |second |third |shooting |white |yellow )*(draft|script))\s*:?\s*((" + "|".join(MONTHS) + r")[\w ,]*\d{4})", about, re.I)
        rows.append(dict(item=d["identifier"], title=name, films=[hit], what=["Published screenplay" if book else "Screenplay", draft[5] if draft else ""], shelf="%d0s" % (hit[1] // 10), seen=d.get("downloads") or 0))
    finish("script", rows)


def press():
    docs = found("press", 'mediatype:texts AND title:(pressbook OR "press book" OR "press kit" OR "press kits")', *MORE)
    rows = []
    for d in docs:
        title = said(d["title"])
        m = re.match(r"(.*?)\s*\((.*?),? ?(?:press ?book|press ?kit)s?(?: \d)?,?\s*(\d{4})\)", title, re.I)
        if m:
            hit, maker, y = nearby(m[1], int(m[3]), 2, 2), m[2], m[3]
            name = m[1]
        else:
            ym = re.search(r"\b(19[2-9]\d|20[0-2]\d)\b", title)
            name = re.sub(r"\s*\(.*|[\s:–-]*\b(movie |film |original |official |promotional )*press ?(kit|book).*$", "", title, flags=re.I).strip()
            hit, maker, y = nearby(name, int(ym[1])) if ym else None, "", ym[1] if ym else ""
            if not hit and not ym:
                right = [(t, v) for t, v in ALL.get(filmnames.key(name), {}).items() if v[1] >= 15 and len(filmnames.key(name)) > 4]
                if right and re.search(r"\b(film|movie|picture)", title + " ".join(lines(d)), re.I):
                    t, v = max(right, key=lambda x: x[1][1])
                    hit = (t, v[0])
            if not hit:
                continue
        rows.append(dict(item=d["identifier"], title=name, films=[hit] if hit else [], what=["Press kit" if "kit" in title.lower() else "Pressbook", maker, y], shelf=re.sub(r" (Pictures|Studios|Distribution|Corporation)$", "", maker) or "Press kits", seen=d.get("downloads") or 0))
    small = {}
    for r in rows:
        small[r["shelf"]] = small.get(r["shelf"], 0) + 1
    for r in rows:
        if small[r["shelf"]] < 8:
            r["shelf"] = "More studios"
    finish("press", rows)


PAPERS = [("Starlog", r"\bstarlog\b"), ("Fangoria", r"\bfangoria\b"), ("Famous Monsters of Filmland", r"famous monsters"), ("Cinefex", r"\bcinefex\b"), ("Cinefantastique", r"cinefantastique"), ("Video Review", r"^video review"), ("Video Watchdog", r"video\W+watchdog"),
          ("Starburst", r"starburst magazine"), ("Gorezone", r"gorezone"), ("American Cinematographer", r"american cinematographer"), ("Premiere", r"premiere magazine"), ("Nintendo Power", r"nintendo power"), ("Disney Adventures", r"disney adventures")]


def magazine():
    docs = found("magazine", 'mediatype:texts AND title:(starlog OR fangoria OR "video review" OR "premiere magazine" OR cinefantastique OR "famous monsters" OR cinefex OR "starburst magazine" OR "video watchdog" OR gorezone OR '
                 '"american cinematographer" OR "nintendo power" OR "disney adventures")', *MORE)
    rows = []
    for d in docs:
        title = said(d["title"])
        paper = next((n for n, x in PAPERS if re.search(x, title, re.I)), None)
        if not paper:
            continue
        about = " ".join(lines(d))
        on = when(title, said(d.get("date")).replace("-01-01", "") if said(d.get("date"))[5:10] == "01-01" else said(d.get("date")), about[:200])
        y = int(on[:4]) if on else None
        hits = []
        if y and y > 1930:
            # Names of films among the capitals of what is said about the issue.
            text = re.sub(r"Folder labels.*$", "", title + " . " + about[:3000])
            for run in re.findall(r"(?:[A-Z0-9][\w'’!:&-]*(?:\s+(?:of|the|and|in|to|a|on|for|from|at|with|&)\b(?=\s+(?:[A-Z]|the|a)))*\s*){1,9}", text):
                w = run.split()
                n = 0
                while n < len(w):
                    for end in range(min(len(w), n + 8), n, -1):
                        name = " ".join(w[n:end]).strip(" :,-")
                        k = filmnames.key(name)
                        hit = (end - n > 1 or name.isupper() or len(k) > 7) and len(k) > 3 and nearby(name, y, 1, 1, 12)
                        if hit:
                            if hit not in hits:
                                hits.append(hit)
                            n = end - 1
                            break
                    n += 1
        issue = re.search(r"(?:#|issue|iss|no\.?|number)\s*#?0*(\d{1,3})\b", title, re.I) or re.search(r"\b0*(\d{1,3})\b", re.sub(r"\b(19|20)\d\d\b(-\d\d)?|\bvol(ume)?\W*\d+", "", title, flags=re.I))
        rows.append(dict(item=d["identifier"], title=paper + (" " + issue[1] if issue else ""), films=hits[:20], what=[day(on)[1]], year=y, shelf=paper, seen=d.get("downloads") or 0))
    finish("magazine", rows)


PICTURE = re.compile(r"\.(jpe?g|png)$", re.I)


def cover():
    docs = found("cover", 'mediatype:(image OR texts) AND title:("vhs cover" OR "vhs covers" OR "laserdisc cover" OR "laserdisc covers" OR "vhs scan" OR "vhs scans" OR "vhs box" OR "vhs sleeve" OR "betamax cover" OR "vhs artwork")', *MORE, "mediatype")
    rows = []
    for d in docs:
        title = said(d["title"])
        ym = re.search(r"\b(19[2-9]\d|20[0-2]\d)\b", title)
        name = re.sub(r"\s*[(\[].*$|[:\s]*\b((uk|us|greek|australian|japanese|canadian|german|ex-rental|big box|original|custom|\d{4})\s+)*(vhs|laser ?disc|betamax)\b.*$", "", title, flags=re.I).strip(" -:")
        about = " ".join(lines(d))
        hit = nearby(name, int(ym[1])) if ym else None
        if not hit:
            last = int(ym[1]) if ym else 2006
            right = [(t, v) for t, v in ALL.get(filmnames.key(name), {}).items() if v[0] <= last and v[1] >= 4 and len(filmnames.key(name)) > 3]
            if right:
                t, v = max(right, key=lambda x: x[1][1])
                hit = (t, v[0])
        if not hit:
            rows.append(dict(item=d["identifier"], title=title, films=[], what=["VHS cover"], shelf="Other tapes", seen=d.get("downloads") or 0))
            continue
        data = item(d["identifier"])
        pics = [f for f in data.get("files", []) if f.get("source") == "original" and PICTURE.search(f["name"]) and "__ia_thumb" not in f["name"]]
        front = [f for f in pics if re.search(r"front|cover", f["name"], re.I)] or pics
        land = re.search(r"\b(UK|US|Greek|Australian|Japanese|Canadian|German)\b", title + " " + about[:80])
        # Some scans are tens of megabytes. Then the Archive's own smaller picture has to do.
        best = max(front, key=lambda f: int(f.get("size") or 0)) if front else None
        rows.append(dict(item=d["identifier"], title=name, films=[hit], what=["VHS cover", land[1] if land else ""], shelf="%d0s" % (hit[1] // 10), seen=d.get("downloads") or 0, art=best["name"] if best and int(best.get("size") or 0) < 12e6 else ""))
    finish("cover", rows)


def record():
    docs = found("record", 'mediatype:audio AND title:("read along" OR "read-along" OR "readalong" OR "book and record" OR "storyteller" OR "story record" OR "story of" OR "disneyland records" OR "disneyland record" OR "buena vista records")', *MORE)
    rows = []
    for d in docs:
        title, about = said(d["title"]), " ".join(lines(d))
        disney = re.search(r"disneyland record|buena vista record|walt disney", title + " " + about[:400], re.I)
        along = re.search(r"read.?along|book (and|&) (record|cassette|tape|cd)|book ?/ ?record", title, re.I)
        teller = re.search(r"story-?teller", title, re.I) and re.search(r"cassette|disney|buena vista|picture book", title + " " + about[:400], re.I)
        story = re.match(r"(the )?story of ", title, re.I) and disney
        if not (along or teller or disney and re.search(r"story|songs|read", title, re.I) or story) or re.search(r"\bpage \d|^\d+ read along|sermon|podcast|bible|quran", title, re.I) or len(title) > 150:
            continue
        name = re.sub(r"[(\[].*?[)\]]|^(walt )?disney'?s?'? ?(pixar)? ?(presents)?|^(walt disney'?s? )?(the )?story of (the )?(?=\w+ )|[\s:,–-]*\b(a )?(disney )?(read.?along|book (and|&)|storyteller|audio ?book|disneyland records?|story ?book|cassette|by disneyland).*$", "", title, flags=re.I).strip(" -:–,'")
        ym = re.search(r"\b(19[5-9]\d|20[0-2]\d)\b", title)
        last = int(ym[1]) if ym else 2015
        right = [(t, v) for t, v in ALL.get(filmnames.key(name), {}).items() if v[0] <= last and v[1] >= 15 and len(filmnames.key(name)) > 3]
        hit = None
        if right:
            # Of two by a name the animated one or the nearest in time was the record's.
            t, v = max(right, key=lambda x: (ym and last - x[1][0] <= 2, x[1][1]))
            hit = (t, v[0])
        rows.append(dict(item=d["identifier"], title=name if hit else title, films=[hit] if hit else [], what=["Read-along" if along else "Storyteller" if teller else "Disneyland Records", ym[1] if ym else ""], shelf="Read-alongs" if along else "Storyteller tapes" if teller else "Disneyland Records", seen=d.get("downloads") or 0))
    finish("record", rows)


def opening():
    docs = found("opening", 'mediatype:movies AND title:("opening to" OR "openings to" OR "opening and closing to")', *MORE)
    rows = []
    for d in docs:
        title = said(d["title"])
        m = re.search(r"opening(?:s)?(?: (?:&|and|\+) closing)? to (?:my |the )?(.*)$", title, re.I)
        if not m or re.search(r"youtube|ytpmv|ytp\b|fake|parody", title, re.I):
            continue
        rest = m[1]
        kind = next((k for k, x in (("Laserdisc", r"laser ?disc|\bld\b"), ("Blu-ray", r"blu-?ray"), ("DVD", r"\bdvd\b"), ("VHS", r"\bvhs\b|tape|video ?cassette")) if re.search(x, rest, re.I)), "VHS")
        ym = re.findall(r"\b(19[7-9]\d|20[0-2]\d)\b", rest)
        name = re.split(r"\s*[(\[]|\s+(?:19[7-9]\d|20[0-2]\d)\b|\s+(?:(?:uk|us|canadian|australian|demo|promo|rental|screener)\s+)*(?:vhs|dvd|blu-?ray|laser ?disc)\b", rest, flags=re.I)[0].strip(" -:\"'“”")
        last = int(ym[-1]) if ym else 2012
        right = [(t, v) for t, v in ALL.get(filmnames.key(name), {}).items() if v[0] <= last and v[1] >= 2 and len(filmnames.key(name)) > 1]
        hit = None
        if right:
            # A tape comes out a year after the film, or long after one everybody knows.
            t, v = max(right, key=lambda x: (x[1][1] * (4 if last - x[1][0] <= 2 else 1)))
            hit = (t, v[0])
        where = re.search(r"\b(UK|Canadian|Australian|Japan(ese)?|New Zealand|French|German|Mexican)\b", rest)
        rows.append(dict(item=d["identifier"], title=name or title, films=[hit] if hit else [], what=[kind + (" " + ym[-1] if ym else ""), where[1] if where else "", "Demo tape" if re.search(r"\b(demo|screener)\b", rest, re.I) else ""], year=None if hit else (int(ym[-1]) if ym else None), shelf=kind, seen=d.get("downloads") or 0))
    finish("opening", rows)


CUTS = [("TV versions", r"\btv (version|cut|edit)|broadcast version"), ("Workprints", r"work ?print|assembly cut|rough cut"), ("Fan edits", r"fan ?edit|despecialized|recut"), ("Laserdiscs", r"laser ?disc"), ("Director’s cuts", r"director'?s'? cut"),
        ("Extended cuts", r"extended|alternate|international cut|uncut"), ("Deleted scenes", r"deleted scenes")]


def cut():
    docs = found("cut", BIG.replace("900000000000", "90000000000") + 'title:("fan edit" OR fanedit OR "extended cut" OR "extended version" OR "tv version" OR "tv cut" OR "tv edit" OR workprint OR "director\'s cut" OR "alternate cut" OR '
                 '"deleted scenes" OR laserdisc OR "assembly cut" OR "international cut" OR despecialized)', *MORE)
    rows, left = [], 0
    for d in docs:
        title = said(d["title"])
        shelf = next((n for n, x in CUTS if re.search(x, title, re.I)), None)
        if not shelf or re.search(r"karaoke|nsfw|season|episode|s\d\de\d\d|collection|opening to", title, re.I):
            left += 1
            continue
        ym = re.search(r"\b(19[2-9]\d|20[0-2]\d)\b", title)
        name = re.split(r"\s*[(\[]|[\s:,–|-]+(?:the |full |complete |uncut |original |theatrical |rare )*(?:" + "|".join(x for _, x in CUTS) + r"|(?:19|20)\d\d)\b", re.sub(r"^\s*([(\[][^)\]]*[)\]]\s*)+|^(full )?laser ?disc:?\s*", "", title, flags=re.I), flags=re.I)[0].strip(" -:\"'")
        hit = nearby(name, int(ym[1])) if ym else None
        if not hit:
            right = [(t, v) for t, v in ALL.get(filmnames.key(name), {}).items() if v[1] >= 10 and len(filmnames.key(name)) > 4 and (not ym or v[0] <= int(ym[1]))]
            if right:
                t, v = max(right, key=lambda x: x[1][1])
                hit = (t, v[0])
        if not hit:
            left += 1
            continue
        rows.append(dict(item=d["identifier"], title=title, films=[hit], what=[shelf[:-1] if shelf != "Deleted scenes" else shelf], shelf=shelf, seen=d.get("downloads") or 0))
    print(left, "aren't a cut of a film anybody could name")
    finish("cut", rows)


def site():
    """Websites films had when they came out, as the Wayback Machine kept them. tools/sites.py asks it."""
    rows = []
    NAMES = {}
    for k, found_ in ALL.items():
        for t in found_:
            NAMES.setdefault(t, []).append(k)
    for t, y, url, stamp in json.loads((KEPT / "sites-found.json").read_text()):
        host, _, path = re.sub(r"^https?://(www\.)?", "", url).partition("/")
        names = filmnames.key(" ".join(NAMES.get(t, [""])))
        own = path.strip("/") or any(filmnames.key(part) in names or part[:6] in names for part in host.split(":")[0].split(".")[:-1] if len(part) > 3)
        rows.append(dict(item="https://web.archive.org/web/%s/%s" % (stamp, url), **({} if own else {"ask": "home"}), title="", films=[(t, y)], what=[day(stamp[:4] + "-" + stamp[4:6])[1]], shelf=stamp[:4]))
    finish("site", rows)


def finish(kind, rows, top=None):
    """Names, order, and the file."""
    names = filmnames.labels([f[0] for r in rows for f in r["films"]])
    out, had = [], set()
    for r in sorted(rows, key=lambda r: (-(r.get("seen") or 0), r["item"], r.get("file", ""))):
        if (r["item"], r.get("file", "")) in had:
            continue
        had.add((r["item"], r.get("file", "")))
        line = {k: v for k, v in r.items() if v not in ("", None, [], 0)}
        line["films"] = [f[0] for f in r["films"]]
        if r["films"] and not r.get("title"):
            own = [names.get(f[0], "") for f in r["films"]]
            line["title"] = " / ".join(own[:4]) + (" and %d more" % (len(own) - 4) if len(own) > 4 else "")
        if len(r["films"]) == 1:
            line.setdefault("year", r["films"][0][1])
        if isinstance(r.get("what"), list):
            line["what"] = " · ".join(w for w in r["what"] if w and w != "Other channels")
        if not line["films"]:
            del line["films"]
        line["title"] = line["title"][:160]
        out.append(line)
    OUT.mkdir(exist_ok=True)
    (OUT / (kind + ".jsonl")).write_text("".join(json.dumps(r, ensure_ascii=False, separators=(",", ":")) + "\n" for r in out))
    films = {f for r in out if "ask" not in r for f in r.get("films", [])}
    print(kind, len(out), "rows,", sum("ask" in r for r in out), "to judge,", len(films), "films", flush=True)


KINDS = dict(tape=tape, radio=radio, review=review, game=game, site=site, script=script, press=press, magazine=magazine, cover=cover, record=record, opening=opening, cut=cut)
if __name__ == "__main__":
    ALL.update(filmnames.films())
    for k in sys.argv[1:] or KINDS:
        KINDS[k]()
