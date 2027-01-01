"""All three media can share a theme without disclosing the viewer to Ollama."""
import json
import sqlite3
import house

calls = []


class LocalModel(house.Fake):
    def do_POST(self):
        if self.path not in ("/api/generate", "/api/embed"):
            return super().do_POST()
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        calls.append(body)
        if self.path == "/api/embed":
            return self.reply({"embeddings": [[1, -1] * 64 for _ in body["input"]]})
        return self.reply({"response": json.dumps(dict(atmosphere="eerie", pacing="made up",
                                                      visuals="noir", other="ignore this"))})


house.Fake = LocalModel
with house.household(REQUEST_OLLAMA_URL="PLACE", REQUEST_OLLAMA_STYLE_MODEL="style",
                     REQUEST_OLLAMA_EMBED_MODEL="vector") as h:
    with sqlite3.connect(h.data / "known.db") as db:
        for kind in ("book", "movie", "tv"):
            key = "/works/OL5W" if kind == "book" else f"tmdb:{kind}:5"
            card = dict(id=key, kind=kind, title="Private title", poster="cover",
                        overview="An abandoned island with only a lighthouse and one sailor.")
            if kind != "book":
                card["tmdb"] = "5"
            db.execute("INSERT INTO media VALUES(?,?,?, ?,unixepoch()+3600,1)",
                       (key, card["title"], "", json.dumps(card)))

    def items():
        return h.api("cinema/connections")["items"]

    h.until(lambda: sum(bool(i.get("plotCode") and i.get("style")) for i in items()) == 3, seconds=55)
    assert "Private title" not in json.dumps(calls)
    assert {i["kind"] for i in items()} == {"movie", "book", "tv"}
    for i in items():
        assert "overview" not in i
        assert i["style"] == ({"atmosphere": "eerie"} if i["kind"] == "book"
                              else {"atmosphere": "eerie", "visuals": "noir"})
print("Mixed catalogue and constrained style labels passed")
