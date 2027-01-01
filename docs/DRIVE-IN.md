# Drive-in night

Any film can have an evening around it: a welcome, a newsreel, a cartoon, coming attractions, two trailers, the snack bar, an intermission, the curtain, the film, and a goodnight. Open it from **Drive-in night** on a movie page, or at `/drive-in`.

## What is shown

`src/archive/drivein.json` lists 933 short films on the Internet Archive, made by `tools/drivein.py` with each file's length, size and SHA-1. They are chosen by the film's year: close to it, and not from after it, except trailers, which may be a year ahead. The mix changes every day. Newsreels about wars and disasters, and films much longer or shorter than they should be, never come up by themselves, but they are all in the list when you press **Another one**. Every piece can be swapped or left out.

## Watching it

- **Start here** plays everything in the browser, straight from archive.org. The film itself joins in when the Archive has a copy the browser can play.
- **Put it in Jellyfin** copies the short films, checks each one's SHA-1, and makes a playlist named `Drive-in: TITLE` with the film in its place. The film has to be in Jellyfin already.
- **Play on a TV** starts the playlist on a screen that has Jellyfin open right now. Jellyfin says which ones those are.
- **Clear** removes the playlist, and the short films that no other evening uses. A file that was changed by somebody else stays.

In Jellyfin the short films are extras of one entry, **Drive-In Theatre**, so they don't appear among the movies one by one.

## Settings

The same as for saving films from the Archive, see [The Internet Archive](ARCHIVE.md): `REQUEST_ENABLE_ARCHIVE`, `REQUEST_STREAM_MOVIES_DIR`, `REQUEST_JELLYFIN_MOVIES_PATH`, and Jellyfin's address and key. Without them, evenings still play in the browser. Migration 0046 adds `drive_ins` and `drive_in_clips`.

## Checked

Against Jellyfin 12.4 with real files: the playlist's order, that the short films stay out of the movie list, starting it on an open web player, which went from one film to the next by itself, and clearing. Not checked: the apps on TVs. `tests/drivein_smoke.py` covers the rest with stand-ins.
