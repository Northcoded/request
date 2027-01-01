"""Deep Cuts uses the same household as For you. No live providers."""
from urllib.parse import parse_qs, urlsplit
import house

pages = []

def film(n):
    return dict(id=n, title=f"Film {n}", release_date="1988-02-12", adult=False,
                poster_path=f"/p{n}.jpg", vote_count=55, vote_average=7.7, genre_ids=[27],
                original_language="fr", runtime=88, origin_country=["CA"])

class Deep(house.Fake):
    def do_GET(self):
        url = urlsplit(self.path)
        q = parse_qs(url.query)
        if url.path == "/Users":
            return self.reply([dict(Id="a"),dict(Id="b")])
        if url.path == "/Items" and "IsPlayed" in q:
            first = 10 if q["userId"] == ["a"] else 11
            return self.reply(dict(Items=[dict(Type="Movie", ProviderIds=dict(Tmdb=str(n)), UserData=dict(Played=n!=99)) for n in (first,99)]))
        if url.path == "/3/person/22/movie_credits":
            records=[dict(film(n),job="Director") for n in range(100,145)]
            return self.reply(dict(id=22,crew=records+[records[0],dict(film(21),job="Writer"),dict(film(20),job="Director",adult=True)]))
        if url.path == "/3/discover/movie":
            if "primary_release_date.gte" in q:
                pages.append(q["primary_release_date.gte"][0])
            return self.reply(dict(results=[film(12),film(13),dict(film(14),adult=True)]))
        if url.path in ("/3/movie/12","/3/movie/13"):
            return self.reply(dict(film(int(url.path.split("/")[-1])),credits=dict(cast=[dict(id=22,name="Sam")]),
                                   keywords=dict(keywords=[dict(id=7,name="ghost")])))
        if url.path=="/" and "query" in q:
            assert "P4947" in q["query"][0]
            return self.reply(dict(results=dict(bindings=[dict(id=dict(value="12"))])))
        if url.path.startswith("/3/"):
            return self.reply({},404)
        return super().do_GET()

house.Fake=Deep
with house.household(REQUEST_WIKIDATA_API_URL="PLACE") as h:
    api=h.api
    path="cinema/deep"
    assert api(path, {})==2
    assert len(set(pages))==6 and api(path,{})==0
    assert {c["tmdb"] for c in api(path)["films"]}=={"12","13"}
    assert set(api(path+"/history"))=={"10","11"}
    api(path+"/history",[0],400)
    api(path+"/history",[55,55],204)
    assert set(api("cinema/insights")["watched"]) >= {"movie:tmdb:10","movie:tmdb:55"}
    api("cinema/insights",["movie:tmdb:12"],204)
    assert api(path)["visits"][0][:2]==["12",1]
    assert api(path+"/like/12")["seed"]["keywords"][0]["id"]==7
    assert api(path+"/festival")[0]["tmdb"]=="12"
    directed=api(path+"/director/22")
    assert len(directed)==45 and {int(i["tmdb"]) for i in directed}==set(range(100,145))
    assert api("cinema/search?q=film+144")[0]["tmdb"]=="144"
    rating=dict(tmdb=12,halves=9,title="Film 12",year=1988,genreIds=[27],poster="https://image.tmdb.org/t/p/w500/p12.jpg")
    def ratings(): return api("cinema/for-you")["ratings"]
    def rate(value,status=204): api("cinema/movie-rating",dict(rating,halves=value),status)
    rate(9)
    rate(11,400)
    saved=ratings()
    assert saved[0].pop("updated")>0
    assert saved==[dict(rating,tmdb="12",kind="movie",id="tmdb:movie:12")]
    rate(1)
    assert ratings()[0]["halves"]==1
    rate(0)
    assert not ratings() and "10" in api(path)["played"]
print("Discovery pool, merged household history, festival and film links passed")
