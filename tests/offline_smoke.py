"""Offline backup integration test with generated audio and isolated temporary data."""
import json
import os
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

with tempfile.TemporaryDirectory() as temp:
    root = Path(temp).resolve()
    inbox, index, data = (root / name for name in ("input", "index", "data"))
    inbox.mkdir()
    index.mkdir()
    storage = data / "offline"
    original = inbox / "recording.mp3"
    subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i",
                    "sine=frequency=500:duration=1", str(original)], check=True)
    raw = original.read_bytes()

    def approve(title, *args):
        return subprocess.run([sys.executable, "tools/approve_audio.py", str(inbox),
            "librivox:15", title, original.name, "--rights", "self-generated fixture",
            "--offline-index", str(index), *args], capture_output=True)

    assert approve("Invalid", "--expires", "2035-10-30T11:15").returncode
    assert approve("Missing").returncode
    approve("Owned", "--owned").check_returncode()
    approve("Owned", "--owned").check_returncode()
    for name, delay in [("Loan", 8), ("Restart", 3600), ("Unsafe", 3600)]:
        due = datetime.fromtimestamp(time.time()+delay, timezone.utc).isoformat()
        approve(name, "--expires", due).check_returncode()

    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]

    def start(enabled):
        env = {k:v for k,v in os.environ.items() if not k.startswith("REQUEST_")}
        env.update(REQUEST_AUTH="off", REQUEST_BIND=address, REQUEST_DATA_DIR=str(data), REQUEST_ENABLE_LAN_QUEUE="true",
                   REQUEST_ENABLE_OFFLINE=str(enabled).lower(), REQUEST_OFFLINE_INBOX=str(inbox),
                   REQUEST_OFFLINE_INDEX=str(index))
        return subprocess.Popen(["target/debug/request"], env=env)

    def wait_for(predicate):
        rows = {}
        for _ in range(90):
            assert server.poll() is None
            try:
                with urllib.request.urlopen("http://"+address+"/api/v1/offline", timeout=3) as r:
                    entries = json.load(r)["records"]
                rows = {r["title"]:r for r in entries}
                assert len(rows)==len(entries)
                if len(rows)==4 and predicate(rows):
                    return rows
            except urllib.error.URLError:
                pass
            time.sleep(.2)
        raise AssertionError(rows)

    server = start(True)
    try:
        rows = wait_for(lambda records: all(r["state"]=="verified" for r in records.values()))
        files = {name:storage/(r["token"]+"-0001.mp3") for name,r in rows.items()}
        assert all(path.read_bytes()==raw for path in files.values())
        unrelated = storage/"unrelated.mp3"
        unrelated.write_bytes(b"unrelated")
        wait_for(lambda records: records["Loan"]["state"]=="expired")
        assert not files["Loan"].exists() and original.read_bytes()==raw
        server.terminate()
        server.wait()
        files["Owned"].write_bytes(b"x"*len(raw))
        files["Unsafe"].unlink()
        files["Unsafe"].symlink_to(original)
        files["Restart"].with_suffix(".partial").write_bytes(b"partial")
        with sqlite3.connect(data/"request.db") as db:
            db.execute("UPDATE offline_backups SET expires=unixepoch()-1 WHERE title IN ('Restart','Unsafe')")
            db.execute("UPDATE offline_backups SET next_check=0 WHERE title='Owned'")
        server = start(False)
        rows = wait_for(lambda records: records["Owned"]["state"]=="failed")
        assert rows["Owned"]["error"]=="Checksum mismatch"
        assert rows["Unsafe"]["state"]=="cleanup pending"
        assert files["Unsafe"].is_symlink()
        assert rows["Restart"]["state"]=="expired"
        assert not files["Restart"].exists() and not files["Restart"].with_suffix(".partial").exists()
        assert unrelated.read_bytes()==b"unrelated" and original.read_bytes()==raw
        print("Offline backup smoke test passed")
    finally:
        server.terminate()
        server.wait()
