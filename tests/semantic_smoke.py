"""Ollama receives public plot text only. Errors leave previous signatures usable."""
import json
import sqlite3
import house

calls = []


class Embed(house.Fake):
    def do_POST(self):
        if self.path != "/api/embed":
            return super().do_POST()
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        calls.append(body)
        if len(calls) > 1:
            return self.reply({}, 503)
        return self.reply({"embeddings": [[1, -1] * 384 for _ in body["input"]]})


house.Fake = Embed
with house.household(REQUEST_OLLAMA_URL="PLACE", REQUEST_OLLAMA_EMBED_MODEL="fixture") as home:
    def deep():
        return home.api("cinema/deep")

    def save(n):
        card = dict(kind="movie", tmdb=str(n), title="Private test", poster="cover",
                    overview="A lonely pilot meets a ghost.", keywords=[dict(name="flight")])
        with sqlite3.connect(home.data / "known.db") as db:
            db.execute("INSERT INTO media VALUES(?,?,?, ?,unixepoch()+3600,1)",
                       (f"tmdb:movie:{n}", card["title"], "", json.dumps(card)))

    save(123)
    save(124)
    home.until(lambda: any(i.get("plotCode") for i in deep()["films"]))
    assert calls == [dict(model="fixture", input=["flight\nA lonely pilot meets a ghost."] * 2)], calls
    assert all(i["plotCode"] == "a" * 192 for i in deep()["films"])
    with sqlite3.connect(home.data / "known.db") as db:
        db.execute("""UPDATE media SET card=json_set(card,'$.overview','The pilot returns home.') WHERE id='tmdb:movie:124'""")
    home.until(lambda: deep()["semantic"] == "offline")
    assert calls[1]["input"] == ["flight\nThe pilot returns home."]
    assert [i["tmdb"] for i in deep()["films"] if i.get("plotCode")] == ["123"]
print("Ollama batching, invalidation and offline fallback passed")
