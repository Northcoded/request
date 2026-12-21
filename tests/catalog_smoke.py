import gzip
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0,str(Path(__file__).resolve().parents[1]/"deploy"))
from build_catalog import build

with TemporaryDirectory() as tmp:
    folder=Path(tmp)
    with gzip.open(folder/"title.ratings.tsv.gz","wt") as f:
        f.write("tconst\taverageRating\tnumVotes\n")
        for i in range(5):
            f.write(f"tt{i}\t8.5\t{1000+i}\n")
    with gzip.open(folder/"title.basics.tsv.gz","wt") as f:
        f.write("tconst\ttitleType\tprimaryTitle\toriginalTitle\tisAdult\tstartYear\tendYear\truntimeMinutes\tgenres\n")
        for i,kind in enumerate(["movie","tvSeries","movie","movie","tvEpisode"]):
            f.write(f"tt{i}\t{kind}\tFilm {i}\tOriginal\t{int(i==3)}\t1994\t\\N\t90\tComedy,Mystery\n")
    assert build(folder,1)==2
    old=(folder/"titles.json").read_bytes()
    assert [v["id"] for v in json.loads(old)]==["imdb:tt2","imdb:tt1"]
    (folder/"title.basics.tsv.gz").write_bytes(b"corrupt")
    try:
        build(folder,1)
    except gzip.BadGzipFile:
        pass
    else:
        raise AssertionError("Expected invalid archive to fail")
    assert (folder/"titles.json").read_bytes()==old
print("Local catalogue smoke passed")
