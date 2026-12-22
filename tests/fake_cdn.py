"""A file server shaped like TorBox's: the download link carries the account key."""
import re

SIZE = 300_000
DATA = bytes(i * 7 % 251 for i in range(SIZE))
seen = []       # Range header of every read
cut_next = []   # Put a byte count here to drop the next read after that many bytes
broken = []     # Non-empty: refuse every read


def link(port, key):
    return "http://127.0.0.1:%d/dld/fixture?token=%s" % (port, key)


def serve(handler):
    """Answers a /dld/ request. Returns False for any other path."""
    if not handler.path.startswith("/dld/"):
        return False
    wanted = handler.headers["Range"]
    seen.append(wanted)
    if broken:
        handler.send_response(403)
        handler.send_header("Content-Length", "0")
        handler.end_headers()
        return True
    start, end = 0, SIZE - 1
    if wanted:
        first, last = re.fullmatch(r"bytes=(\d*)-(\d*)", wanted).groups()
        if first:
            start, end = int(first), min(int(last or end), end)
        else:
            start = SIZE - int(last)
        if start >= SIZE:
            handler.send_response(416)
            handler.send_header("Content-Range", "bytes */%d" % SIZE)
            handler.send_header("Content-Length", "0")
            handler.end_headers()
            return True
    body = DATA[start:end + 1]
    handler.send_response(206 if wanted else 200)
    if wanted:
        handler.send_header("Content-Range", "bytes %d-%d/%d" % (start, end, SIZE))
    handler.send_header("Content-Type", "video/x-matroska")
    handler.send_header("Content-Length", str(len(body)))
    handler.end_headers()
    if cut_next:
        body = body[:cut_next.pop()]
        handler.close_connection = True
    try:
        handler.wfile.write(body)
    except (BrokenPipeError, ConnectionResetError):
        pass
    return True
