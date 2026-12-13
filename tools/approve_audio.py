"""Print a catalog entry for a personal recording. Input files are never changed."""
import argparse
import hashlib
import json
import os
import tempfile
import re
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("root", type=Path, help="Host inbox directory")
parser.add_argument("key", help="Exact LibriVox or Open Library request key")
parser.add_argument("title", help="Destination folder label")
parser.add_argument("tracks", nargs="+", help="Inbox-relative files in playback order")
parser.add_argument("--rights", required=True, help="Basis for authorized use")
parser.add_argument("--export-index", type=Path, help="Publish a completed audiobook-dl export to a private index")
parser.add_argument("--asin", help="Exact ten-character audiobook edition ASIN")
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
record = dict(key=args.key, title=args.title, engine="local", rights=args.rights, tracks=tracks)
if args.asin:
    if not re.fullmatch(r"[a-zA-Z0-9]{10}", args.asin):
        parser.error("Expected a ten-character audiobook ASIN")
    record["asin"] = args.asin.upper()
if args.export_index is None:
    print(json.dumps([record], indent=2))
else:
    index = args.export_index.resolve(strict=True)
    if index.is_relative_to(root) or root.is_relative_to(index):
        parser.error("Separate the private index and media inbox")
    if not re.fullmatch(r"(?:librivox:[1-9][0-9]{0,15}|/works/OL[1-9][0-9]{0,15}W)", args.key):
        parser.error("Invalid recording or work key")
    def safe(text):
        return bool(text) and not text.startswith(".") and len(text.encode()) <= 150 and not any(
            c in "/\\" or not c.isprintable() for c in text)
    if (not safe(args.title) or not args.rights.strip() or len(tracks)>500
            or len({t["path"] for t in tracks}) != len(tracks)
            or any(not 0 < t["bytes"] <= 10_000_000_000 or
                   not all(map(safe, Path(t["path"]).parts)) for t in tracks)
            or sum(t["bytes"] for t in tracks)>20_000_000_000):
        parser.error("Invalid title, rights, path, size or track list")
    record["engine"] = "audiobook-dl"
    payload = json.dumps(record, indent=2).encode()
    if len(payload)>1_000_000:
        parser.error("Export record too large")
    dest = index / (hashlib.sha256(payload).hexdigest() + ".json")
    with tempfile.NamedTemporaryFile(dir=index, delete=False) as tmp:
        tmp.write(payload)
        tmp.flush()
        os.fsync(tmp.fileno())
    os.replace(tmp.name, dest)
    print(dest)
