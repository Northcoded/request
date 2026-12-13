"""Print a catalog entry for a personal recording. Input files are never changed."""
import argparse
from datetime import datetime, timezone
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
parser.add_argument("tracks", nargs="*", help="Inbox-relative files in playback order")
parser.add_argument("--rights", required=True, help="Basis for authorized use")
parser.add_argument("--export-index", type=Path, help="Publish a completed audiobook-dl export to a private index")
parser.add_argument("--asin", help="Exact ten-character audiobook edition ASIN")
parser.add_argument("--parts", help="Inbox-relative directory of numbered, authorized MP3 files")
parser.add_argument("--expected-parts", type=int, help="Known complete part count, including the last part")
parser.add_argument("--offline-index", type=Path, help="Publish only to the private offline backup index")
kind = parser.add_mutually_exclusive_group()
kind.add_argument("--owned", action="store_true", help="Permanent local backup")
kind.add_argument("--expires", help="Loan deadline, ISO 8601 with UTC offset")
args = parser.parse_args()
deadline = None
if args.offline_index:
    if args.export_index or not (args.owned or args.expires):
        parser.error("Offline backups require --owned or --expires and cannot use --export-index")
    if args.expires:
        try:
            due = datetime.fromisoformat(args.expires.replace("Z", "+00:00"))
            if due.tzinfo is None or due <= datetime.now(timezone.utc):
                raise ValueError
            deadline = int(due.timestamp())
        except ValueError:
            parser.error("Use a future deadline including timezone, e.g. 2030-01-15T14:00:00-05:00")
elif args.owned or args.expires:
    parser.error("Ownership and deadlines require --offline-index")
root = args.root.resolve(strict=True)
if args.parts:
    if args.tracks:
        parser.error("Choose either ordered track paths or --parts")
    folder = root / args.parts
    if not folder.is_dir() or folder.resolve()!=folder or not folder.is_relative_to(root):
        parser.error("Expected an inbox directory without symlinks")
    parts = {}
    for part in folder.iterdir():
        if part.suffix.lower() != ".mp3":
            continue
        match = re.search(r"([0-9]+)$", part.stem)
        if not match or part.is_symlink() or not part.is_file():
            parser.error(f"Expected a regular numbered part: {part.name}")
        number = int(match[1])
        if number in parts or not 1 <= number <= 500:
            parser.error(f"Duplicate or invalid part number {number}")
        parts[number] = str(part.relative_to(root))
    count = args.expected_parts if args.expected_parts is not None else len(parts)
    if not 1 <= count <= 500 or sorted(parts) != list(range(1,count+1)):
        parser.error("Missing or unexpected parts. Numbering must start at 1 without gaps")
    args.tracks = [parts[i] for i in sorted(parts)]
elif not args.tracks or args.expected_parts is not None:
    parser.error("Supply ordered track paths or use --parts with an optional expected count")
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
if args.parts and len({track["sha256"] for track in tracks}) != len(tracks):
    parser.error("Duplicate audio content detected. Review parts before importing")
record = dict(key=args.key, title=args.title, engine="local", rights=args.rights, tracks=tracks)
if args.asin:
    if not re.fullmatch(r"[a-zA-Z0-9]{10}", args.asin):
        parser.error("Expected a ten-character audiobook ASIN")
    record["asin"] = args.asin.upper()
if not (args.export_index or args.offline_index):
    print(json.dumps([record], indent=2))
else:
    index = (args.offline_index or args.export_index).resolve(strict=True)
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
    if args.offline_index:
        record = dict(kind="owned" if args.owned else "loan", expires=deadline, source=record)
    else:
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
