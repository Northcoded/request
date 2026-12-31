# The Internet Archive

Open **Video Store → Internet Archive** (`/archive`), or press **Look in the Internet Archive** under a search. Movie pages show **Taped off TV** when someone recorded that very film.

It is on whenever [cinema](FRIDAY-NIGHT.md) is. `REQUEST_ENABLE_ARCHIVE=false` turns it off.

## What it does

* **Shelves.** Dinner and a Movie, MonsterVision, USA Up All Night and network movie nights stand in the Video Store as tapes. The Archive page adds classic films, cartoons and old-time radio. Trailers, bumpers and ad reels are left out by their title and size.
* **Taped off TV.** The recording must carry the film's exact name, words that say it was on TV, and no sequel number or older year. A tape with an unusual title can be missed.
* **Search.** All of the Archive's video and audio, by relevance.
* **Playing.** The browser plays the file straight from archive.org, so the Archive sees the address of whoever is watching.
* **Saving.** A person picks a video and presses **Save to Jellyfin**. Request writes one `.strm` file with its archive.org address, in a new folder in the movies library. The video itself isn't copied, so it stops playing if the Archive takes it down. **Remove** deletes that file only while it still holds the same address.

Each item shows the rights its uploader listed, or "No rights listed". Request doesn't judge them and saves nothing by itself.

## What it asks

Two requests at a time to `archive.org`. After a 429 or 503 it asks nothing for a minute. Shelves and items are kept for a day, and the tapes of a film for a week.

Saving needs the same settings as [cached movies](MOVIES.md): `REQUEST_ENABLE_STREAM_POC`, `REQUEST_STREAM_MOVIES_DIR`, `REQUEST_JELLYFIN_MOVIES_PATH` and Jellyfin's address and key. Jellyfin must be able to reach archive.org. Migration 0039 adds `archive_saves`.

## Checked with

`python3 tests/archive_smoke.py`, after both builds. It uses stand-ins for archive.org and Jellyfin. `REQUEST_ARCHIVE_URL` points there, and is ignored unless sign-in is off on a loopback address. The searches and titles were also tried against the real Archive. Playing a saved file in a real Jellyfin hasn't been tested.
