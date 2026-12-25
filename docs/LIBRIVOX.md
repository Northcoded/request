# LibriVox

LibriVox's volunteers read books that are out of copyright, and give the recordings away. Request can put one into Audiobookshelf without a key, an account or a download client.

## Use it

It is on whenever [audiobook downloads](PIPELINE.md) are. `REQUEST_ENABLE_LIBRIVOX=false` turns it off.

- **By itself:** when AudiobookBay, Prowlarr and Soulseek have nothing, **Download** looks for a LibriVox reading of the same title and author. It takes only complete English ones, one voice before many, a plain reading before a dramatised one, and the newest of those.
- **Your own pick:** under **More options**, choose **LibriVox**, open a recording and tap **Download recording**. Titles there leave out "The" and "A".

Requests for LibriVox recordings that were waiting for a source start downloading after this update. A source you [approved](PIPELINE.md) for the same recording still goes first.

LibriVox recordings are in the public domain in the USA. Elsewhere, check that the book itself is out of copyright.

## What happens

1. LibriVox names the files of the recording and their order, and archive.org their size and checksum. If one is missing, nothing is downloaded.
2. Request copies the files as they were uploaded, or archive.org's smaller copies when the uploads aren't all there. One file at a time, and it goes on where it stopped after a pause, a restart or a lost connection.
3. Every file must match its size and SHA-1 and play as audio. Then the book moves to `Author/Title` and Audiobookshelf is asked to scan.

If LibriVox or archive.org can't be reached, Request keeps trying for a day. Downloads has Pause, Restart and Remove.

## Safety

Only librivox.org and archive.org are contacted, over HTTPS. A file may be handed over to another server under `archive.org`, never anywhere else, and never to a private address. Names in their answers never become paths here.

## Verify

After both builds, run `python3 tests/librivox_smoke.py`. It uses stand-ins for LibriVox, archive.org and Audiobookshelf. `REQUEST_LIBRIVOX_URL` and `REQUEST_ARCHIVE_URL` point there, and are ignored unless sign-in is off on a loopback address.
