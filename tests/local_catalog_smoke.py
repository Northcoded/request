"""Local-only restart, search, and season concurrency checks."""
import json
import os
import sqlite3
import subprocess
import threading
import time
from unittest.mock import patch
from urllib.parse import urlsplit

import fake_cdn
import house
import ready

house.movie(44, "Paper Trail", ("1080p.A", 6, 100))
house.MOVIES[44]["credits"] = dict(cast=[dict(id=112, name="Céline Winter", character="Claire")])
house.show(77, "Calendar Show", 1)

with house.household() as home:
    assert home.ask(44)["state"] == "available"
    home.api("cinema/title/movie/44")
    home.until(lambda: home.api("cinema/search?q=celine+win"))
    assert home.api("cinema/search?q=paper+tr")[0]["title"] == "Paper Trail"
    assert not home.api("cinema/search?q=%22%2A")
    # Count simultaneous ranged reads on distinct episodes.
    guard = threading.Lock()
    active = peak = 0
    serve = fake_cdn.serve

    def measured(handler):
        global active, peak
        if not handler.path.startswith("/dld/"):
            return serve(handler)
        with guard:
            active += 1
            peak = max(active, peak)
        try:
            time.sleep(.15)
            return serve(handler)
        finally:
            with guard:
                active -= 1

    with patch.object(fake_cdn, "serve", measured):
        home.api("shows/request", dict(tmdb=77, season=1))
    assert 2 <= peak <= 3, peak
    home.app.terminate()
    home.app.wait(timeout=12)
    db = sqlite3.connect(home.data / "request.db")
    with db:
        key, = db.execute("SELECT subject FROM titles WHERE tmdb=44").fetchone()
        body = json.dumps(dict(title="Paper Trail", year=2024, tmdb=44, switch=True))
        db.execute("INSERT INTO asks(subject,kind,body,title,state) VALUES(?,'movie',?,'Paper Trail','working')", (key,body))
        db.execute("INSERT INTO asks(subject,kind,body,title,state) VALUES('movie:stopped:2024','movie',?,'Stopped','failed')", (body,))
    before = len(house.submits)
    env = {k:v for k,v in os.environ.items() if not k.startswith("REQUEST_")}
    host = house.place["host"]
    addr = urlsplit(home.base).netloc
    env.update(REQUEST_AUTH="off", REQUEST_BIND=addr, REQUEST_DATA_DIR=str(home.data),
               REQUEST_TMDB_API_URL=host+"/", REQUEST_TMDB_TOKEN="tmdb-token",
               REQUEST_TORBOX_API_URL=host+"/", REQUEST_TORBOX_API_KEY="torbox-key",
               REQUEST_STREAM_MOVIES_DIR=str(house.place["movies"]), REQUEST_JELLYFIN_MOVIES_PATH=str(house.place["movies"]),
               REQUEST_JELLYFIN_URL=host, REQUEST_JELLYFIN_API_KEY="jelly", REQUEST_STREAM_BASE_URL=home.base,
               REQUEST_MOVIE_INDEXERS="1", REQUEST_PROWLARR_URL=host, REQUEST_PROWLARR_API_KEY="prowl")
    for name in ("CINEMA","MOVIE_REQUESTS","TORBOX","STREAM_POC"):
        env["REQUEST_ENABLE_"+name]="true"
    app = subprocess.Popen(["target/debug/request"], env=env)
    try:
        ready.wait(addr)
        assert home.api("cinema/search?q=wint")[0]["tmdb"] == "44"
        subject, saved = db.execute("SELECT subject,body FROM follows").fetchone()
        assert subject == key and json.loads(saved)["poll"] and not json.loads(saved)["switch"]
        home.until(lambda: db.execute("SELECT count(*) FROM follows").fetchone()[0] == 0)
        assert len(house.submits) == before
        assert db.execute("SELECT state FROM asks WHERE subject=?", (key,)).fetchone() is None
    finally:
        app.terminate()
        app.wait(timeout=12)
        db.close()
print("Local catalogue, concurrent verification and restart recovery passed")
