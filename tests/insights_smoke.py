"""Household discovery signals and playback health with only local services."""
import sqlite3
import house

house.movie(44, "Paper Trail", ("1080p.A", 6, 100), release_dates=dict(results=[
    dict(release_dates=[dict(type=4,release_date="2024-05-10"),dict(type=5,release_date="2024-04-10")])]))
with house.household() as home:
    api = home.api
    api("cinema/insights", ["movie:tmdb:44"]*2, 204)
    api("cinema/insights", ["bad"], 400)
    assert api("cinema/insights")["seen"] == ["movie:tmdb:44"]
    assert home.ask(44)["state"] == "available"
    api("cinema/title/movie/44")
    home.until(lambda: api("cinema/insights")["cards"])
    item = next(i for i in api("cinema/insights")["cards"] if i["tmdb"]=="44")
    assert item["home"]=="2024-04-10" and item["minutes"]==100, item
    health = "cinema/playback-health"
    assert api(health)==dict(linked=1,issues=[]),api(health)
    db = sqlite3.connect(home.data / "request.db")
    home.until(lambda: db.execute("SELECT count(*) FROM playback_samples WHERE worked=1 AND source<>''").fetchone()[0])
    with db:
        db.execute("UPDATE playback_samples SET worked=0")
        db.execute("INSERT INTO show_subscriptions(tmdb,first_season,season,name,next_at,audit_at) VALUES(10,1,1,'Test Show',unixepoch()+900,unixepoch()+900)")
        db.execute("INSERT INTO subscription_episodes(subscription,season,episode,next_at) SELECT id,1,3,unixepoch()+900 FROM show_subscriptions WHERE tmdb=10")
    problems = api(health)["issues"]
    assert ["Test Show","Missing episode",1,3] in problems,problems
    assert ["Paper Trail","Stream check failed",None,None] in problems,problems
    db.close()
print("Discovery history, release dates and playback health passed")
