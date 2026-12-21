"""Build a private offline shortlist from two downloaded IMDb datasets."""
import argparse
import gzip
import heapq
import json
import os
from pathlib import Path
import re
import tempfile


def rows(path, fields):
    with gzip.open(path, "rt", encoding="utf-8") as src:
        if src.readline().rstrip("\n").split("\t") != fields.split():
            raise ValueError("Unexpected dataset header in " + str(path))
        for line in src:
            values = line.rstrip("\n").split("\t")
            if len(values) != len(fields.split()):
                raise ValueError("Invalid record in " + str(path))
            yield values


def build(folder, limit):
    ratings = {}
    for key, score, votes in rows(folder / "title.ratings.tsv.gz", "tconst averageRating numVotes"):
        if int(votes) >= 100:
            ratings[key] = int(votes), float(score)
    types = {"movie":"movie","tvMovie":"movie","tvSeries":"tv","tvMiniSeries":"tv"}
    header = "tconst titleType primaryTitle originalTitle isAdult startYear endYear runtimeMinutes genres"
    heaps = {"movie":[], "tv":[]}
    for key, kind, title, _, adult, year, _, runtime, genres in rows(folder / "title.basics.tsv.gz", header):
        if adult != "0" or kind not in types or key not in ratings or not year.isdigit():
            continue
        if not re.fullmatch(r"tt[0-9]+",key) or not 1 <= len(title) <= 240:
            continue
        votes, score = ratings[key]
        entry = dict(id="imdb:"+key,imdb=key,kind=types[kind],title=title,year=int(year),
                     minutes=int(runtime) if runtime.isdigit() else None,
                     genres=[] if genres==r"\N" else genres.split(","),rating=score)
        heap = heaps[types[kind]]
        item = (votes,key,entry)
        if len(heap) < limit:
            heapq.heappush(heap,item)
        else:
            heapq.heappushpop(heap,item)
    output = [v for _,_,v in sorted(heaps["movie"]+heaps["tv"],reverse=True)]
    if not output:
        raise ValueError("No eligible records. Keeping the existing catalogue.")
    with tempfile.NamedTemporaryFile(dir=folder,mode="w",delete=False) as temp:
        json.dump(output,temp,ensure_ascii=False,separators=(",",":"),allow_nan=False)
    os.chmod(temp.name,0o644)
    os.replace(temp.name,folder / "titles.json")
    return len(output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder",type=Path)
    parser.add_argument("--limit",type=int,default=10000,help="Most voted titles per media type")
    args = parser.parse_args()
    if not 1 <= args.limit <= 25000:
        parser.error("Choose 1 to 25000 titles per type")
    print("Titles indexed:",build(args.folder,args.limit))
