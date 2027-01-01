# Commentary

A movie page has **Commentary** when somebody at the Internet Archive talks all the way through that film: directors and crews on old LaserDiscs first, then podcasts. A recording counts when its title carries the film's exact name, no sequel number and no other year.

## In the browser

**Watch with commentary** plays a copy of the film from the Archive with the voices over it. **Voices** and **Film** set how loud each is. Nobody starts at the same moment, so **−5**, **−½**, **+½** and **+5** seconds line them up. Request keeps that for the household. Some phones play only one sound at a time. There, turn **Film** all the way down.

## In Jellyfin

**Add to Jellyfin** puts one audio file beside the film, `FILM.Commentary - WHO.m4a`. Jellyfin lists it under **Audio**, and the film's own sound stays the first choice. The film's file is never touched.

- Beside a film file, its own sound runs under the voices, and gets quieter while somebody talks.
- Beside a streamed film (`.strm`) the voices are alone, because mixing would mean downloading the whole film.
- **Update it in Jellyfin** makes it again after you moved it. **Remove** takes it away and keeps the timing. A file that somebody changed stays.
- When the film is deleted, its commentary goes too, within ten minutes.

The recording is checked against the Archive's SHA-1. It waits in `.request-archive` in the movies library, so moving it again doesn't download it again.

It needs the settings for saving films from the Archive: `REQUEST_ENABLE_ARCHIVE`, `REQUEST_STREAM_MOVIES_DIR`, `REQUEST_JELLYFIN_MOVIES_PATH`, and Jellyfin's address and key. The film has to be inside that folder. Migration 0048 adds `commentaries`.

## Checked

With real recordings and Jellyfin 12.4: a film file and a streamed film both offer the track by name, and it starts at the chosen second. Not checked: the apps on TVs, and iPhones. `tests/commentary_smoke.py` covers the rest with stand-ins.
