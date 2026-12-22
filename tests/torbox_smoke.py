"""TorBox adapter smoke test: synthetic API, loopback only, no TorBox account."""
import http.client
import fake_cdn
import json
import os
import socket
import subprocess
import tempfile
import threading
import time
import urllib.error
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

HASH = "a" * 40
submitted = []
deleted = []


class FakeTorBox(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def answer(self, data, code=200):
        body = json.dumps(data).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        assert self.headers["Authorization"] == "Bearer fixture-secret"
        body = self.rfile.read(int(self.headers["Content-Length"]))
        if self.path == "/v1/api/torrents/createtorrent":
            assert b'name="magnet"' in body and b'name="seed"' in body
            assert b"magnet:?xt=urn:btih:" in body and b"\r\n3\r\n" in body
            if b":" + b"b" * 40 in body:
                return self.answer({"success": False, "error": "RATE_LIMIT_EXCEEDED"}, 429)
            if b":" + b"c" * 40 in body:
                return self.answer({"success": False, "error": "SERVICE_UNAVAILABLE"}, 503)
            assert ("magnet:?xt=urn:btih:" + HASH).encode() in body
            submitted.append(body)
            return self.answer({"success": True, "data": {"torrent_id": 42}})
        assert self.path == "/v1/api/torrents/controltorrent"
        command = json.loads(body)
        assert command == {"torrent_id": 42, "operation": "delete"}
        deleted.append(command)
        return self.answer({"success": True, "data": "deleted"})

    def do_GET(self):
        if fake_cdn.serve(self):
            return
        parsed = urlparse(self.path)
        query = parse_qs(parsed.query)
        if parsed.path == "/v1/api/torrents/mylist":
            assert self.headers["Authorization"] == "Bearer fixture-secret"
            assert "token=" not in self.path
            assert query["id"] == ["42"]
            return self.answer({"success": True, "data": {
                "id": 42, "download_present": True, "download_state": "completed",
                "progress": 1, "files": [{"id": 7, "name": "recording.mp3", "size": 12345}]
            }})
        assert parsed.path == "/v1/api/torrents/requestdl", parsed.path
        assert "Authorization" not in self.headers
        assert parse_qs(urlparse(self.path).query)["token"] == ["fixture-secret"]
        assert query["torrent_id"] == ["42"] and query["file_id"] == ["7"]
        return self.answer({"success": True, "data": fake_cdn.link(self.server.server_port, "fixture-secret")})


def call(base, path, method="GET", body=None, expected=200):
    data = json.dumps(body).encode() if body is not None else (b"" if method == "POST" else None)
    request = urllib.request.Request(base + path, data=data, method=method)
    if body is not None:
        request.add_header("Content-Type", "application/json")
    try:
        with urllib.request.urlopen(request, timeout=10) as response:
            status, payload = response.status, response.read()
    except urllib.error.HTTPError as error:
        status, payload = error.code, error.read()
    assert status == expected, (path, status, expected, payload[:500])
    return json.loads(payload) if payload else None


with tempfile.TemporaryDirectory() as temp:
    server = ThreadingHTTPServer(("127.0.0.1", 0), FakeTorBox)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with socket.socket() as port:
        port.bind(("127.0.0.1", 0))
        bind = "127.0.0.1:%d" % port.getsockname()[1]
    base = "http://" + bind
    env = dict(os.environ, REQUEST_AUTH="off", REQUEST_BIND=bind,
        REQUEST_DATA_DIR=str(Path(temp) / "request"),
        REQUEST_ENABLE_TORBOX="true", REQUEST_TORBOX_API_KEY="fixture-secret",
        REQUEST_TORBOX_API_URL="http://127.0.0.1:%d/" % server.server_port)

    def start():
        process = subprocess.Popen(["target/debug/request"], env=env,
            stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        for _ in range(100):
            try:
                with urllib.request.urlopen(base + "/readyz", timeout=1):
                    return process
            except urllib.error.URLError:
                if process.poll() is not None:
                    raise AssertionError(process.stderr.read().decode())
                time.sleep(.05)
        raise AssertionError("Request never became ready")

    process = start()
    try:
        caps = call(base, "/api/v1/debrid/capabilities")
        assert caps["enabled"] and caps["torrents"] and not caps["usenet"]
        assert "fixture-secret" not in json.dumps(caps)
        path = "/api/v1/debrid/transfers"
        body = dict(title="Self-generated recording", media_type="audiobook",
                    hash=HASH.upper(), rights="I own this recording", authorized=True)
        call(base, path, method="POST", body=dict(body, authorized=False), expected=403)
        call(base, path, method="POST", body=dict(body, hash="bad"), expected=400)
        created = call(base, path, method="POST", body=body, expected=201)
        assert created["state"] == "queued" and created["remote_id"] == 42, created
        tid = created["id"]
        call(base, path, method="POST", body=body, expected=409)
        assert len(submitted) == 1, len(submitted)
        status = call(base, path + f"/{tid}")
        assert status["transfer"]["state"] == "ready" and status["files"][0]["id"] == 7
        call(base, path + f"/{tid}/files/8", expected=404)

        connection = http.client.HTTPConnection(bind, timeout=10)
        connection.request("GET", path + f"/{tid}/files/7")
        redirect = connection.getresponse()
        # The link holds the account key, so the file comes through Request instead.
        assert redirect.status == 200, redirect.status
        assert "fixture-secret" not in str(redirect.getheaders())
        assert redirect.read() == fake_cdn.DATA
        connection.close()

        call(base, path, method="POST",
            body=dict(body, hash="b" * 40), expected=429)
        call(base, path, method="POST",
            body=dict(body, hash="c" * 40), expected=503)
        records = call(base, path)
        assert {r["state"] for r in records} >= {"ready", "failed", "uncertain"}
        assert len(submitted) == 1

        process.terminate()
        process.wait(timeout=8)
        process = start()
        assert any(r["id"] == tid and r["remote_id"] == 42 for r in call(base, path))
        call(base, path + f"/{tid}/delete", method="POST", expected=204)
        call(base, path + f"/{tid}/delete", method="POST", expected=204)
        assert len(deleted) == 1
        call(base, path + f"/{tid}", expected=410)
        print("TorBox fake-provider smoke passed: auth, submit, dedupe, errors, status, links, restart and delete")
    finally:
        process.terminate()
        process.wait(timeout=8)
        server.shutdown()
