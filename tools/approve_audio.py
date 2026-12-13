"""Print a catalog entry for a personal recording. Input files are never changed."""
import argparse
import hashlib
import json
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("root", type=Path, help="Host inbox directory")
parser.add_argument("key", help="Exact LibriVox or Open Library request key")
parser.add_argument("title", help="Destination folder label")
parser.add_argument("tracks", nargs="+", help="Inbox-relative files in playback order")
parser.add_argument("--rights", required=True, help="Basis for authorized use")
args = parser.parse_args()
root = args.root.resolve(strict=True)
tracks = []
for name in args.tracks:
    path = root / name
    if (path.resolve(strict=True) != path or not path.is_relative_to(root)
            or not path.is_file() or path.stat().st_nlink != 1
            or path.suffix not in {".mp3", ".m4b", ".m4a", ".ogg", ".opus", ".flac"}):
        parser.error(f"Unsupported or unsafe input {name}")
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    tracks.append(dict(path=str(path.relative_to(root)), bytes=path.stat().st_size,
                       sha256=digest.hexdigest()))
print(json.dumps([dict(key=args.key, title=args.title, engine="local",
                       rights=args.rights, tracks=tracks)], indent=2))
