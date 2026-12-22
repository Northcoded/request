"""Exercise search, monitoring and recommendations using only loopback fixtures."""
import json
import ready
import os
import socket
import subprocess
import tempfile
import threading
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

book = dict(title="North", asin="B123456789", authors=[dict(name="Jo Snow")],
            narrators=[dict(name="Rae")], runtime_length_min=127,
            series=[dict(title="Ice", sequence="2")])
calls = []


class Provider(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def answer(self, value):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(value if isinstance(value, bytes) else json.dumps(value).encode())

    def do_POST(self):
        calls.append(self.path)
        body = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        if self.path == "/api/v0/searches":
            return self.answer(dict(id="ab-12"))
        if self.path == "/api/generate":
            assert "North" in body["prompt"] and "South" in body["prompt"]
            return self.answer(dict(response=json.dumps(dict(indices=[0, 0, 999]))))
        assert self.path == "/v1/graphql" and self.headers["Authorization"] == "Bearer fixture"
        doc = dict(id=17, title="East", author_names=["Ann"])
        self.answer(dict(data=dict(search=dict(results=dict(hits=[dict(document=doc)])))))

    def do_GET(self):
        calls.append(self.path)
        path = self.path.split("?")[0]
        if path == "/api/v1/indexer":
            return self.answer([dict(id=5, name="Books", enable=True, protocol="torrent", supportsSearch=True,
                                     capabilities=dict(categories=[dict(id=3000, subCategories=[dict(id=3030)])]))])
        if path == "/api/v1/indexerstatus":
            return self.answer([])
        if path == "/api/v1/search":
            assert self.headers["X-Api-Key"] == "fixture" and "categories=3030" in self.path
            return self.answer([dict(indexerId=5, protocol="torrent", title="North M4B", seeders=4, infoHash="c"*40)])
        if path in ("/torznab", "/newznab"):
            assert "apikey=fixture" in self.path and "cat=3030" in self.path
            if path == "/newznab" and "broken" in self.path:
                return self.answer(b"<error/>")
            return self.answer(b'<rss xmlns:t="urn:test"><channel><item><title>North MP3</title>'
                               b'<t:attr name="seeders" value="7"/></item></channel></rss>')
        if path == "/api/v0/searches/ab-12":
            return self.answer(dict(isComplete=True))
        if path.endswith("/responses"):
            return self.answer([dict(username="hidden-peer", files=[
                dict(filename="hidden-dir/North.mp3", size=100), dict(filename="skip.txt")])])
        if path == "/1.0/catalog/products":
            return self.answer(dict(products=[book]))
        if path == "/books/B123456789":
            return self.answer(book)
        assert path == "/books/v1/volumes"
        self.answer(dict(items=[dict(id="abc", volumeInfo=dict(title="West", authors=["Ann"]))]))


with tempfile.TemporaryDirectory() as root:
    server = ThreadingHTTPServer(("127.0.0.1", 0), Provider)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{server.server_port}"
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = f"127.0.0.1:{sock.getsockname()[1]}"
    opts = dict(BIND=address, DATA_DIR=root, ENABLE_LAN_QUEUE="true", ENABLE_AUDIBLE="true",
                ENABLE_WATCHES="true", ENABLE_DISCOVERY_AI="true", OLLAMA_MODEL="test",
                HARDCOVER_TOKEN="fixture")
    for service in ("AUDIBLE", "AUDNEXUS", "GOOGLE", "PROWLARR", "SLSKD", "HARDCOVER", "OLLAMA",
                    "TORZNAB", "NEWZNAB"):
        opts[service+"_URL"] = base + ("/"+service.lower() if service.endswith("ZNAB") else "")
        opts[service+"_API_KEY"] = "fixture"
    env = {k: v for k, v in os.environ.items() if not k.startswith("REQUEST_")}
    env.update({"REQUEST_"+k: v for k, v in opts.items()}, REQUEST_AUTH="off")
    proc = subprocess.Popen(["target/debug/request"], env=env)

    def api(path, data=None, method=None, status=200):
        req = urllib.request.Request("http://"+address+"/api/v1/"+path,
            data=json.dumps(data).encode() if data is not None else None,
            method=method, headers={"Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=15) as resp:
                assert resp.status == status
                return json.loads(resp.read() or "null")
        except urllib.error.HTTPError as exc:
            assert exc.code == status, exc

    try:
        ready.wait(address)
        api("requests", dict(key="google:abc", title="South"))
        res = api("explore?q=North")
        assert not res["issues"] and len(res["hits"]) == 6, res
        assert res["hits"][0]["reader"] == "Rae" and res["hits"][0]["position"] == "2"
        assert not any("searches" in x for x in calls)
        res = api("explore?q=B123456789&soul=true")
        assert len(res["hits"]) == 8 and not res["issues"], res
        assert all(not h["release"] for h in res["hits"])
        assert not any(s in json.dumps(res) for s in ("fixture", "hidden-", "c"*40))
        api("explore/select", dict(id="made-up"), status=409)
        assert api("explore?q=broken")["issues"] == ["Newznab · Indexer returned no RSS feed"]
        calls.clear()
        watch = dict(kind="series", term="Ice")
        api("watches", watch, status=201)
        api("watches", watch, status=409)
        for _ in range(25):
            home = api("explore/home")
            if home["recent"]:
                break
            time.sleep(.5)
        assert [h["title"] for h in home["recent"]] == ["North"], home
        assert not any("searches" in x or "znab" in x for x in calls)
        assert api("explore/recommend", {}) == home["recent"]
        api("watches/1", method="DELETE", status=204)
        assert not api("explore/home")["recent"]
        print("Discovery smoke test passed")
    finally:
        proc.terminate()
        proc.wait()
        server.shutdown()
