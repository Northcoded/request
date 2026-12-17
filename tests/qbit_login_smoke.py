"""Verify login diagnostics and cooldown against a private loopback fixture."""
import json
import os
import socket
import subprocess
import tempfile
import threading
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class WebUI(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        assert self.path == "/api/v2/auth/login"
        self.rfile.read(int(self.headers["Content-Length"]))
        self.server.calls += 1
        self.send_response(self.server.code)
        self.end_headers()
        self.wfile.write(self.server.payload)


with ThreadingHTTPServer(("127.0.0.1", 0), WebUI) as web:
    threading.Thread(target=web.serve_forever, daemon=True).start()
    for code, body, expected in [
        (200, b"Fails.", "username or password"),
        (401, b"", "username or password"),
        (403, b"", "blocked login"),
        (200, b"<html>login page</html>", "no usable session"),
    ]:
        web.code, web.payload, web.calls = code, body, 0
        with tempfile.TemporaryDirectory() as directory:
            with socket.socket() as sock:
                sock.bind(("127.0.0.1", 0))
                address = "127.0.0.1:%d" % sock.getsockname()[1]
            env = {k:v for k,v in os.environ.items() if not k.startswith("REQUEST_")}
            env.update(REQUEST_AUTH="off", REQUEST_DATA_DIR=directory, REQUEST_BIND=address,
                       REQUEST_ENABLE_LAN_QUEUE="true",
                       REQUEST_QBIT_URL=f"http://127.0.0.1:{web.server_port}",
                       REQUEST_QBIT_USERNAME="fixture", REQUEST_QBIT_PASSWORD="never-return-this")
            proc = subprocess.Popen(["target/debug/request"], env=env)
            try:
                base = f"http://{address}/api/v1/integrations"
                for _ in range(50):
                    try:
                        with urllib.request.urlopen(base, timeout=2) as response:
                            assert any(i["setting"]=="REQUEST_QBIT_URL" and i["configured"] for i in json.load(response))
                        break
                    except urllib.error.URLError:
                        time.sleep(.1)
                for _ in range(2):
                    with urllib.request.urlopen(base+"/REQUEST_QBIT_URL/test", data=b"", timeout=3) as response:
                        result = json.load(response)
                        assert not result["reachable"] and expected in result["message"], result
                        assert "never-return-this" not in str(result)
                assert web.calls == 1
            finally:
                proc.terminate()
                proc.wait(timeout=5)
    web.shutdown()
print("Login diagnostics and cooldown passed")
