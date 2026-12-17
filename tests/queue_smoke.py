"""Run after cargo build against a temporary, loopback-only database."""
import concurrent.futures
import json
import os
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
from contextlib import contextmanager

@contextmanager
def server(directory, enabled):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    env = dict(os.environ, REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=directory,
               REQUEST_ENABLE_LAN_QUEUE=str(enabled).lower())
    process = subprocess.Popen(["target/debug/request"], env=env)
    try:
        root = "http://" + address
        for _ in range(100):
            try:
                urllib.request.urlopen(root + "/readyz", timeout=1).close()
                break
            except urllib.error.URLError:
                time.sleep(.05)
        yield root + "/api/v1/"
    finally:
        process.terminate()
        process.wait(timeout=5)

def call(path, body=None, status=200):
    request = urllib.request.Request(base + path, data=None if body is None else json.dumps(body).encode(),
                                     headers={"Content-Type": "application/json"})
    try:
        response = urllib.request.urlopen(request, timeout=5)
    except urllib.error.HTTPError as error:
        response = error
    with response:
        assert response.status == status, (path, response.status)
        return json.load(response) if status == 200 else None

with tempfile.TemporaryDirectory() as directory:
    book = {"key": "librivox:42", "title": "Fixture"}
    with server(directory, True) as base:
        with concurrent.futures.ThreadPoolExecutor(8) as pool:
            jobs = list(pool.map(lambda _: call("requests", book), range(16)))
        assert len({j["job_id"] for j in jobs}) == 1
        snapshot = call("queue")
        assert snapshot["counts"] == {"requested": 1}
        job = "activity/%d/" % jobs[0]["job_id"]
        call(job + "cancel", {}, 204)
        call(job + "retry", {}, 204)
        call(job + "cancel", {}, 409)
    with server(directory, True) as base:
        assert call("queue")["requests"][0]["attempt"] == 1
        stream = urllib.request.Request(base + "events?after=0", headers={"Last-Event-ID": str(snapshot["cursor"])})
        with urllib.request.urlopen(stream, timeout=5) as response:
            data = (json.loads(line[5:]) for line in response if line.startswith(b"data:"))
            assert [next(data)["state"], next(data)["state"]] == ["cancelled", "requested"]
        for n in range(101):
            call("requests", dict(book, key=f"/works/OL{n+1}W"))
        page = call("activity")
        assert len(page) == 100
        assert len(call("activity?before=%d" % page[-1]["job_id"])) == 3
        assert call("queue")["counts"] == {"requested": 102}
        clear = "queue/history/clear"
        old = jobs[0]["job_id"]
        current = page[0]["job_id"]
        assert call(clear, {"ids":[old, old, current]}) == [old]
        assert call(clear, {"ids":[old]}) == []
        call(clear, {"ids":[]},400)
        assert call("queue")["counts"] == {"requested":102}
    with server(directory, True) as base:
        assert len(call("activity?before=%d" % page[-1]["job_id"])) == 2
    with server(directory, False) as base:
        call(clear, {"ids":[current]},403)
        assert call("queue") == dict(enabled=False, cursor=0, counts={}, requests=[])
        call("events", status=403)
        call("requests", book, 403)
print("Queue smoke test passed")
