"""Cinemania '95: fetched from the Internet Archive once, checked, and turned on in the browser. Run from the repository
root after both builds. Nothing of Microsoft's is used here. The stand-in Windows is one small program that colours the
screen with what it reads from the stand-in disc, and changes it when a key arrives."""
import hashlib
import io
import struct
import time
import zipfile
from urllib.parse import unquote, urlsplit
from urllib.request import Request, urlopen

from playwright.sync_api import expect, sync_playwright

import house

GREEN, BROWN = [0, 170, 0], [170, 85, 0]


def program():
    """Goes to 640x480, fills the screen with the colour on the disc, waits for a key and adds red."""
    fill, name, colour = 0x140, b"D:\\CNMNIA95.M12\0", 0x180
    call = lambda at: b"\xe8" + struct.pack("<h", fill - (at + 3))
    code = b"\xb8\x12\x00\xcd\x10\xba" + struct.pack("<H", 0x160) + b"\xb8\x00\x3d\xcd\x21\x8b\xd8\xb4\x3f\xb9\x01\x00\xba" + struct.pack("<H", colour) + b"\xcd\x21\xa0" + struct.pack("<H", colour)
    code += call(0x100 + len(code)) + b"\xb4\x00\xcd\x16\xb0\x04"
    code += call(0x100 + len(code)) + b"\xb4\x00\xcd\x16\xeb\xfa"
    code = code.ljust(fill - 0x100, b"\x90") + b"\x88\xc4\xb0\x02\xba\xc4\x03\xef\xb8\x00\xa0\x8e\xc0\x31\xff\xb9\x00\x96\xb0\xff\xf3\xaa\xc3"
    return code.ljust(0x60, b"\0") + name


def windows():
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for folder in ("WINDOWS/", "WINDOWS/SYSTEM/", "WINDOWS/TEMP/"):
            z.writestr(folder, b"")
        z.writestr("WINDOWS/WIN.COM", program())
        z.writestr("WINDOWS/SYSTEM.INI", "[display]\r\nscreen-size=1024\r\n[386Enh]\r\nPagingFile=C:\\A.SWP\r\nMaxPagingFileSize=1\r\n")
        z.writestr("WINDOWS/WIN.INI", "[windows]\r\nBeep=No\r\n[Desktop]\r\nWallPaper=a.bmp\r\n[fonts]\r\nArial (TrueType)=ARIAL.FOT\r\n")
    return out.getvalue()


def disc():
    """The smallest CD that says what it holds: a file at the top and a folder called FILES."""
    both = lambda n: struct.pack("<I", n) + struct.pack(">I", n)

    def entry(name, at, size, folder=False):
        row = b"\0" + both(at) + both(size) + bytes(7) + bytes([2 if folder else 0, 0, 0]) + b"\1\0\0\1" + bytes([len(name)]) + name + (b"" if len(name) % 2 else b"\0")
        return bytes([len(row) + 1]) + row

    names = [b"CNMNIA95.EXE", b"MSREF1.TTF", b"MSREF2.TTF", b"MVBRKR12.DLL", b"MVFS12.DLL", b"PIDHOLDR.DLL"]
    dots = lambda at: entry(b"\0", at, 2048, True) + entry(b"\1", 18, 2048, True)
    top = dots(18) + entry(b"CNMNIA95.M12;1", 20, 1) + entry(b"FILES", 19, 2048, True)
    files = dots(19) + b"".join(entry(n + b";1", 21 + k, 100) for k, n in enumerate(names))
    head = bytearray(2048)
    head[:7] = b"\1CD001\1"
    head[80:88], head[128:132], head[156:190] = both(30), b"\0\x08\x08\0", entry(b"\0", 18, 2048, True)
    blocks = [bytes(head), b"\xffCD001\1", top, files, b"\2"] + [n * 8 for n in names]
    # Longer than one piece, so the browser really has to read it in pieces.
    return (bytes(16 * 2048) + b"".join(b[:2048].ljust(2048, b"\0") for b in blocks)).ljust(3_000_000, b"\0")


HELD = {"win3_stock/win311-stock.zip": windows(), "cinemania-95/Microsoft Cinemania 95 OEM/CINEMANIA95.iso": disc()}
asked, wrong = [], {"sum": True}


class Fake(house.Fake):
    def do_GET(self):
        path = unquote(urlsplit(self.path).path)
        if path.startswith("/metadata/"):
            item = path.split("/")[2]
            return self.reply(dict(metadata=dict(identifier=item), files=[
                dict(name=k.partition("/")[2], size=str(len(v)), sha1="0" * 40 if wrong["sum"] else hashlib.sha1(v).hexdigest())
                for k, v in HELD.items() if k.startswith(item + "/")]))
        if path.startswith("/download/"):
            whole = HELD[path.removeprefix("/download/")]
            start = int(self.headers["Range"].removeprefix("bytes=").rstrip("-"))
            asked.append((path.rsplit("/", 1)[1], start))
            self.send_response(206)
            self.send_header("Content-Range", "bytes %d-%d/%d" % (start, len(whole) - 1, len(whole)))
            self.send_header("Content-Length", str(len(whole) - start))
            self.end_headers()
            # The line drops halfway through the disc, once.
            part = whole[start:start + 1_200_000] if len(whole) > 2_000_000 and not start else whole[start:]
            self.wfile.write(part)
            self.wfile.flush()
            self.close_connection = True
            return
        if path == "/advancedsearch.php":
            return self.reply(dict(response=dict(numFound=0, docs=[])))
        super().do_GET()


house.Fake = Fake
with sync_playwright() as pw, house.household(REQUEST_ARCHIVE_URL="PLACE", REQUEST_ENABLE_ARCHIVE="true") as home:
    browser = pw.chromium.launch(channel="chromium", args=["--autoplay-policy=no-user-gesture-required"])
    page = browser.new_page(viewport=dict(width=390, height=844), base_url=home.base, has_touch=True)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.route("https://**", lambda r: r.abort())

    # Nothing is fetched until someone asks.
    page.goto("/archive", wait_until="domcontentloaded")
    page.get_by_role("button", name="Cinemania ’95").click()
    page.wait_for_url("**/cinemania")
    get = page.get_by_role("button", name="Get it from the Internet Archive")
    get.wait_for()
    assert not asked and home.api("cinemania")["state"] == "none"
    assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")

    # What isn't the file the Archive lists is thrown away.
    get.click()
    page.get_by_text("A copy didn’t match the Archive’s checksum.").wait_for()
    folder = home.data / "cinemania"
    assert not any(folder.iterdir()), list(folder.iterdir())
    wrong["sum"] = False
    page.get_by_role("button", name="Try again").click()
    on = page.get_by_role("button", name="Turn it on")
    on.wait_for(timeout=30000)
    assert sorted(f.name for f in folder.iterdir()) == ["disc.iso", "windows.zip"]
    assert ("CINEMANIA95.iso", 1_200_000) in asked, asked
    assert (folder / "disc.iso").read_bytes() == HELD["cinemania-95/Microsoft Cinemania 95 OEM/CINEMANIA95.iso"]

    # One piece of the disc at a time, and no other file.
    with urlopen(Request(home.base + "/api/v1/cinemania/disc.iso", headers=dict(Range="bytes=32769-32773"))) as r:
        assert r.status == 206 and r.read() == b"CD001"
    for name in ("disc.iso.part", "..%2Frequest.db", "request.db"):
        assert page.request.get("/api/v1/cinemania/" + name).status == 404, name

    # The whole way: unpacked, set up, started, read from the disc and shown. Then a key goes in.
    middle = "()=>{const c=document.querySelector('[aria-label=\"Cinemania ’95\"][role=application] canvas');return [c.width,c.height,...c.getContext('2d').getImageData(c.width>>1,c.height>>1,1,1).data].slice(0,5)}"

    def shows(colour):
        end = time.time() + 60
        while (seen := page.evaluate(middle)) != [640, 480, *colour]:
            assert time.time() < end, seen
            page.wait_for_timeout(200)

    on.click()
    shows(GREEN)
    expect(page.get_by_text("Starting Windows…")).to_have_count(0)
    page.keyboard.press("a")
    shows(BROWN)
    assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
    page.get_by_role("button", name="Turn it off").click()
    expect(page.get_by_role("application", name="Cinemania ’95")).to_have_count(0)

    # A phone's keyboard types into it too.
    on.click()
    shows(GREEN)
    page.get_by_role("application", name="Cinemania ’95").get_by_label("Type into Cinemania").evaluate("i=>i.focus()")
    page.keyboard.insert_text("a")
    shows(BROWN)
    page.get_by_role("button", name="Turn it off").click()

    page.reload(wait_until="domcontentloaded")
    page.get_by_role("button", name="Remove it").click()
    get.wait_for()
    assert not any(folder.iterdir())
    assert not errors, errors
print("Cinemania: fetched once, checked, resumed, run from the disc piece by piece, and removed.")
