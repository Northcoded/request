"""Compare warm artwork reads and verify cleanup after cargo build --locked.

Uses sparse 100 KiB files in a temporary data folder. This measures directory
size effects and HTTP delivery, not physical disk throughput or image decoding.
"""
import http.client
import os
from pathlib import Path
import socket
import statistics
import subprocess
import tempfile
import time

from ready import wait

SIZE = 100 * 1024
GIB = 1024 ** 3


def measure(count):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / "covers"
        root.mkdir()
        for i in range(count):
            with (root / f"tmdb-w342-{i}-jpg").open("wb") as image:
                image.write(b"\xff\xd8\xff")
                image.truncate(SIZE)
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            addr = "127.0.0.1:%d" % sock.getsockname()[1]
        env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
        env.update(REQUEST_DATA_DIR=tmp, REQUEST_BIND=addr, REQUEST_AUTH="off")
        app = subprocess.Popen(["target/debug/request"], env=env)
        client = http.client.HTTPConnection(addr, timeout=5)
        try:
            wait(addr)
            expected = count if count * SIZE <= 5 * GIB else (9 * GIB // 2) // SIZE
            deadline = time.monotonic() + 30
            while len(os.listdir(root)) != expected:
                assert time.monotonic() < deadline, "Artwork cleanup did not reach its target"
                time.sleep(.2)

            def hit(i):
                start = time.perf_counter()
                client.request("GET", f"/api/v1/art/w342/{count - 1 - i % 256}.jpg")
                response = client.getresponse()
                assert response.status == 200 and len(response.read()) == SIZE
                return (time.perf_counter() - start) * 1000

            for i in range(256):
                hit(i)
            times = sorted(hit(i) for i in range(1000))
            assert len(os.listdir(root)) == expected
            print(f"{count} files, {expected} retained, median {statistics.median(times):.3f} ms, "
                  f"p95 {times[949]:.3f} ms", flush=True)
        finally:
            client.close()
            app.terminate()
            app.wait(timeout=15)


if __name__ == "__main__":
    for size in (4000, 52000, 55000):
        measure(size)
