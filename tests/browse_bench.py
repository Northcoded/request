"""Run with python3 tests/browse_bench.py web/build [runs]. No external requests."""
import json
import os
import re
import sys
from collections import Counter
from pathlib import Path
from statistics import median
from urllib.parse import urlsplit
from playwright.sync_api import sync_playwright


def films(start):
    return [dict(id=f"tmdb:movie:{i}", tmdb=str(i), kind="movie", title=f"Film {i}",
                 poster=f"https://image.tmdb.org/t/p/w500/{i}.jpg",
                 backdrop=f"https://image.tmdb.org/t/p/w1280/{i}.jpg",
                 year=2005, minutes=84, genreIds=[35]) for i in range(start,start+100)]


def trial(browser, root, width):
    page=browser.new_page(viewport=dict(width=width,height=820), is_mobile=width<600,
                          has_touch=width<600, service_workers="block")
    page.set_default_timeout(8000)
    hits=Counter()
    errors=[]
    page.on("pageerror",lambda e:errors.append(str(e)))
    data={"cinema/discover/movies":films(1), "cinema/discover/comedy":films(101),
          "cinema/discover/classics":films(201), "cinema/library":{"items":films(301),"total":100},
          "cinema/curated":{"configured":True,"lists":[]},
          "debrid/capabilities":{"movie_requests":True,"show_requests":True,"stream_poc":True}}

    def answer(route):
        url=urlsplit(route.request.url)
        if url.hostname=="image.tmdb.org" or url.path.startswith("/api/v1/art/"):
            hits[url.path.split('/')[-2]]+=1
            return route.fulfill(content_type="image/svg+xml",headers={"Access-Control-Allow-Origin":"*"},
                                 body='<svg xmlns="http://www.w3.org/2000/svg" width="160" height="90"/>')
        if url.hostname!="localhost":
            return route.abort()
        if url.path.startswith("/api/v1/"):
            path=url.path[8:]
            hits[path]+=1
            if path.startswith("cinema/title/") or path.startswith("cinema/shelf/"):
                return route.fulfill(status=404)
            if path in data or path in ("hidden","watching","asks","books/browse","my-list","cinema/local","cinema/discover/series"):
                return route.fulfill(json=data.get(path,[]))
            return route.fulfill(status=404)
        file=root/("index.html" if url.path in ("/movies","/") else url.path.lstrip("/"))
        if file.is_file() and file.resolve().is_relative_to(root):
            return route.fulfill(path=file)
        route.fulfill(status=404)

    page.route("**/*",answer)
    page.goto("http://localhost/movies",wait_until="domcontentloaded")
    rail=page.locator('[data-row="In Jellyfin"]')
    rail.wait_for()
    page.wait_for_timeout(800)
    first=sum(hits[k] for k in hits if re.fullmatch('w[0-9]+|original',k))
    nodes=page.locator('.fnrail img').count()
    frames=page.evaluate("""async()=>{
      const ticks=[];
      for(let i=0;i<60;i++){
        ticks.push(await new Promise(requestAnimationFrame));
        window.scrollTo(0,i*21);
      }
      return ticks.slice(1).map((v,i)=>v-ticks[i]).sort((a,b)=>a-b);
    }""")
    rail.evaluate("el=>{el.scrollIntoView({block:'center'});el.scrollTo({left:920,behavior:'instant'})}")
    page.wait_for_timeout(150)
    pos="el=>[scrollY,el.scrollLeft]"
    original=rail.evaluate(pos)
    assert min(original)>0,original
    restored=[]
    times=[]
    for _ in range(2):
        # Use the fixed bottom bar first. Playwright would scroll a phone back
        # to the top before tapping the Explore icon in the header.
        page.locator('.fntabs button[aria-label="Home"]').click()
        page.locator('.fntabs button[aria-label="Home"][aria-current]').wait_for()
        page.wait_for_timeout(650)
        page.get_by_role("button",name="Explore",exact=True).click()
        page.locator(".explore-link[aria-current]").wait_for()
        page.wait_for_timeout(650)
        times.append(page.evaluate("""async()=>{
          const button=document.querySelector('.fntabs button[aria-label=Movies]');
          const start=performance.now();
          button.click();
          while(!document.querySelector('[data-row="In Jellyfin"]')){
            if(performance.now()-start>5000)throw new Error("Movies did not render");
            await new Promise(requestAnimationFrame);
          }
          await new Promise(requestAnimationFrame);
          return Math.round(performance.now()-start);
        }"""))
        page.wait_for_timeout(650)
        restored.append(rail.evaluate(pos))
    # Exercise the far end too. A small initial DOM must not mean a truncated list.
    rail.evaluate("el=>el.scrollTo({left:el.scrollWidth,behavior:'instant'})")
    last=rail.locator('.fntile').last
    last.locator("img").wait_for()
    assert last.get_attribute("data-id")=="tmdb:movie:400"
    assert last.locator("img").evaluate("e=>e.currentSrc.endsWith('/400.jpg')")
    watching=hits["watching"]
    if os.getenv("CHECK_BROWSE"):
        assert nodes < 60 and hits["cinema/curated"] == 1, (nodes,hits)
        assert all(abs(x-y)<=3 for p in restored for x,y in zip(p,original)),(original,restored)
        assert last.locator("img").evaluate(r"e=>/\/w(300|780)\//.test(e.currentSrc)")
        assert rail.locator("img").count()<25
        # Passing over a title should be cheap. A keyboard stop should warm it.
        path="cinema/title/movie/400"
        before=hits[path]
        last.evaluate("""el=>{
          el.dispatchEvent(new PointerEvent("pointerenter"));
          el.dispatchEvent(new PointerEvent("pointerleave"));
        }""")
        page.wait_for_timeout(200)
        assert hits[path]==before
        with page.expect_request("**/api/v1/"+path):
            last.focus()

        # Cold Home with a ready movie used to read the same SQLite-backed
        # endpoint independently for the banner, downloads and ready count.
        data["watching"]=[dict(id=7,kind="movie",title="Film 7",tmdb="7",year=2005,
                               state="available",link="http://jellyfin.test/7")]
        page.goto("http://localhost/",wait_until="domcontentloaded")
        page.locator('[data-row="Ready to watch"]').wait_for()
        page.wait_for_timeout(450)
        assert hits["watching"]-watching==1, hits["watching"]-watching
    assert not errors,errors
    page.close()
    return dict(width=width,images=nodes,requests=first,frame_p95=round(frames[56],1),
                over25=sum(n>25 for n in frames),return_ms=median(times),directory=hits["cinema/curated"],watching=watching,
                restored=all(abs(x-y)<=3 for p in restored for x,y in zip(p,original)))


if __name__=="__main__":
    with sync_playwright() as p:
        browser=p.chromium.launch(executable_path=os.getenv("CHROMIUM"))
        for _ in range(int(sys.argv[2]) if len(sys.argv)>2 else 1):
            for width in (390,1440):
                print(json.dumps(trial(browser,Path(sys.argv[1]).resolve(),width)),flush=True)
        browser.close()
