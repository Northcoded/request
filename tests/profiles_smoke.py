"""Only local fixtures. Profile changes must not leak into another viewer."""
import house

with house.household() as h:
    api = h.api
    base = "cinema/profiles"
    a, b = [base + "/" + str(api(base, {"name": name})) for name in ("A", "B")]
    api(base, {"name": " a "}, 409)
    api(base, {"name": " "}, 400)
    card = dict(id="tmdb:movie:42", kind="movie", title="Test", tmdb="42", genreIds=[18])
    def set_value(viewer, action, value, code=204, item=card, key="movie:tmdb:42"):
        api(viewer, dict(key=key, action=action, value=value, card=item), code)
    set_value(a,"rating","10")
    set_value(b,"rating","3")
    set_value(a,"rating","11",400)
    set_value(a,"rating","5",400,key="movie:tmdb:5")
    set_value(a,"rating","8",item=dict(card,kind="tv",id="tmdb:tv:42"),key="tv:tmdb:42")
    set_value(a,"rating","7",item=dict(kind="book",id="/works/OL1W",title="Test",author="N"),key="book:test:n")
    set_value(a,"taste","more")
    set_value(b,"reason","genre")
    assert api(b)["taste"]=={} and not api(a)["reasons"]
    assert {r["kind"]:r["halves"] for r in api(a)["ratings"]}==dict(movie=10,tv=8,book=7)
    set_value(a,"log","2025-02-29",400)
    for day in ["2025-02-27","2025-03-01"]:
        set_value(a,"log",day)
    diary=api(a)["diary"]
    assert len(diary)==2 and not api(b)["diary"]
    set_value(b,"remove",str(diary[0]["id"]))
    assert len(api(a)["diary"])==2
    set_value(a,"remove",str(diary[0]["id"]))
    set_value(a,"rating","")
    assert len(api(a)["diary"])==1 and api(b)["ratings"][0]["halves"]==3
    assert not api(base+"/1")["ratings"]
print("Profile separation, media ratings, diary and feedback passed")
