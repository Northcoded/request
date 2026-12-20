"""Prove only 43-character stream capabilities bypass Pocket ID, not app routes.

No live OIDC service is contacted. This is deliberately not an end-to-end
provider login or playback test.
"""
import os
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request


def status(base, path, method="GET"):
    request = urllib.request.Request(base + path, method=method)
    try:
        with urllib.request.urlopen(request, timeout=5) as response:
            return response.status
    except urllib.error.HTTPError as error:
        return error.code


with tempfile.TemporaryDirectory() as temp:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        bind = "127.0.0.1:%d" % sock.getsockname()[1]
    base = "http://" + bind
    env = dict(os.environ,
        REQUEST_BIND=bind, REQUEST_DATA_DIR=temp,
        REQUEST_ENABLE_STREAM_POC="true",
        REQUEST_PUBLIC_URL="https://request.example.invalid",
        REQUEST_OIDC_ISSUER="https://id.example.invalid",
        REQUEST_OIDC_CLIENT_ID="fixture-client",
        REQUEST_OIDC_CLIENT_SECRET="fixture-secret")
    process = subprocess.Popen(["target/debug/request"], env=env,
        stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    try:
        for _ in range(100):
            try:
                if status(base, "/readyz") == 200:
                    break
            except urllib.error.URLError:
                if process.poll() is not None:
                    raise AssertionError(process.stderr.read().decode())
                time.sleep(.1)
        else:
            raise AssertionError("Request not ready")
        token = "x" * 43
        assert status(base, "/stream/" + token) == 404
        assert status(base, "/stream/" + token, "HEAD") == 404
        assert status(base, "/stream/not-a-capability") == 401
        assert status(base, "/api/v1/debrid/transfers") == 401
        assert status(base, "/api/v1/stream-poc/movies/1") == 401
        assert status(base, "/stream/" + token, "POST") == 403
        print("Pocket ID scope smoke passed: only read-only valid-shape stream capabilities bypass session")
    finally:
        process.terminate()
        process.wait(timeout=9)
