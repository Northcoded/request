"""Readiness and recovery against the loopback household, with no live provider."""
from http.client import IncompleteRead
import sqlite3
from unittest.mock import patch
from urllib.request import Request, urlopen

import fake_cdn
import house

_, second = house.movie(1, "Backup Film", ("1080p.A", 6, 900), ("1080p.B", 6, 90))
house.movie(2, "Short Film", ("1080p.WEB", 6, 90))
_, replacement = house.movie(3, "Resume Film", ("1080p.A", 6, 900), ("1080p.B", 6, 90))
house.show(77, "Our Show", 2)

with house.household(REQUEST_WATCHED_SECONDS=1, REQUEST_LOST_SECONDS=3600) as home:
    db = sqlite3.connect(home.data / "request.db", timeout=10)

    def one(sql):
        return db.execute(sql).fetchone()[0]

    # A truncated first range cannot be advertised as available.
    fake_cdn.cut_next.append(1)
    home.ask(2, 502)
    assert one("SELECT state FROM stream_movies WHERE tmdb=2") == "repairing"
    assert home.ask(2, poll=True)["state"] == "available"
    before = len(fake_cdn.seen)
    assert home.api("shows/request", dict(tmdb=77, season=1))["total"] == 4
    assert fake_cdn.seen[before:].count("bytes=0-1023") == 4

    # Refusing a fresh link too should queue a new release even if still listed.
    assert home.ask(1)["state"] == "available"
    old = home.file_of(1)[0]
    original = old.read_text()
    fake_cdn.broken.append(1)
    try:
        assert house.play(old) == 502
    finally:
        fake_cdn.broken.clear()
    home.until(lambda: second in house.submits)
    home.until(lambda: one("SELECT count(*) FROM stream_movies WHERE tmdb=1 AND state='available'"))
    assert house.submits.count(second) == 1
    assert home.file_of(1)[0].read_text() != original
    assert house.play(home.file_of(1)[0]) == 206

    # A dropped range must never be spliced into a different encode.
    home.ask(3)
    url = home.file_of(3)[0].read_text().strip()
    serve = fake_cdn.serve

    def disrupt(handler):
        if handler.headers.get("Range") == "bytes=50-99":
            fake_cdn.broken.append(1)
            try:
                return serve(handler)
            finally:
                fake_cdn.broken.clear()
        return serve(handler)

    with patch.object(fake_cdn, "serve", disrupt):
        fake_cdn.cut_next.append(50)
        try:
            with urlopen(Request(url, headers={"Range": "bytes=0-99"}), timeout=15) as response:
                response.read()
        except IncompleteRead as error:
            assert error.partial == fake_cdn.DATA[:50]
        else:
            raise AssertionError("The interrupted response should not have completed")
    home.until(lambda: replacement in house.submits)
    home.until(lambda: one("SELECT count(*) FROM stream_movies WHERE tmdb=3 AND state='available'")
               and any(f.read_text().strip() != url for f in home.file_of(3)))
    assert house.play(home.file_of(3)[0]) == 206

    # The scanner relinks a changed ID and detects a missing local file.
    correct = one("SELECT jellyfin_item_id FROM stream_movies WHERE tmdb=2")
    with db:
        db.execute("UPDATE stream_movies SET jellyfin_item_id='wrong',updated_at=0 WHERE tmdb=2")
    home.until(lambda: one("SELECT jellyfin_item_id FROM stream_movies WHERE tmdb=2") == correct)
    home.file_of(2)[0].unlink()
    with db:
        db.execute("UPDATE stream_movies SET updated_at=0 WHERE tmdb=2")
    home.until(lambda: one("SELECT state FROM stream_movies WHERE tmdb=2") == "repairing")

    # An old season gains a fifth episode. Preserve the already handled sixth.
    house.SHOWS[77]["season/1"]["episodes"].extend(
        dict(episode_number=n, runtime=45, air_date="2020-01-01") for n in (5, 6))
    with db:
        db.execute("INSERT INTO show_subscriptions(id,tmdb,first_season,season,name,ended) VALUES(1,77,1,2,'Our Show',1)")
        db.execute("INSERT INTO subscription_episodes VALUES(1,1,6,NULL,0)")
    home.until(lambda: one("SELECT count(*) FROM subscription_episodes WHERE season=1 AND episode=5"), 45)
    assert db.execute("SELECT episode FROM subscription_episodes ORDER BY episode").fetchall() == [(5,), (6,)]
    assert one("SELECT next_at FROM subscription_episodes WHERE episode=6") is None
    db.close()

    # A cached poster must be served directly from disk.
    jpeg = b"\xff\xd8\xfffixture"
    (home.data / "covers" / "tmdb-w342-test-jpg").write_bytes(jpeg)
    with urlopen(home.base + "/api/v1/art/w342/test.jpg", timeout=3) as response:
        assert response.read() == jpeg and response.headers["Content-Type"] == "image/jpeg"
print("Playback, failover, Jellyfin sync, subscription audit and artwork smoke passed")
