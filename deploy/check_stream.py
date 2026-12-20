"""Verify a Request STRM with two bounded byte reads. Never display signed URLs."""
import argparse
import http.client
import re
import sys
from pathlib import Path
from urllib.parse import urlsplit


class CheckError(Exception):
    pass


def check(condition, message):
    if not condition:
        raise CheckError(message)


def fetch(url, start, cdn):
    parts = urlsplit(url)
    check(parts.scheme in ("http", "https") and parts.hostname and
          parts.username is None and not parts.fragment, "Invalid URL")
    if cdn:
        check(parts.scheme == "https" and parts.port in (None, 443)
              and re.fullmatch(r"(?:[a-z0-9-]+\.)+torbox\.app", parts.hostname),
              "Unexpected CDN destination, stopped before contacting it")
    client = (http.client.HTTPSConnection if parts.scheme == "https"
              else http.client.HTTPConnection)
    conn = client(parts.hostname, parts.port, timeout=12)
    try:
        target = parts.path + ("?" + parts.query if parts.query else "")
        conn.request("GET", target, headers={"Range": f"bytes={start}-{start + 1023}",
                                            "Accept-Encoding": "identity"})
        response = conn.getresponse()
        if not cdn:
            check(response.status == 307, f"Expected Request redirect, got HTTP {response.status}")
            location = response.getheader("Location")
            check(location, "Missing redirect destination")
            return location
        check(response.status == 206, f"Expected partial content, got HTTP {response.status}")
        match = re.fullmatch(rf"bytes {start}-{start + 1023}/([0-9]+)",
                             response.getheader("Content-Range", ""))
        check(match and int(match[1]) >= start + 1024, "Wrong Content-Range")
        check(len(response.read(1025)) == 1024, "Incorrect range length")
        return int(match[1])
    finally:
        conn.close()


def probe(base, path):
    check(path.suffix == ".strm" and not path.is_symlink() and path.is_file()
          and path.stat().st_size <= 2048, "Expected a small regular .strm file")
    url = path.read_text(encoding="utf-8").strip()
    prefix = base.rstrip("/") + "/stream/"
    check(url.startswith(prefix) and re.fullmatch(r"[A-Za-z0-9_-]{43}", url[len(prefix):]),
          "File does not point to this Request stream endpoint")
    def read_at(offset):
        return fetch(fetch(url, offset, False), offset, True)
    total = read_at(0)
    check(total >= 2048, "File too small for two ranges")
    check(read_at(total - 1024) == total, "File size changed across requests")
    return total


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base", help="Trusted Request base URL, without credentials")
    parser.add_argument("file", type=Path, help="One published Request .strm path")
    args = parser.parse_args()
    try:
        size = probe(args.base, args.file)
    except CheckError as error:
        sys.exit(str(error))
    except (OSError, ValueError, http.client.HTTPException):
        sys.exit("File or HTTP error. Check permissions, DNS, TLS and connectivity.")
    print(f"Verified first and last 1024 bytes via HTTP 206 ({size} bytes total).")
