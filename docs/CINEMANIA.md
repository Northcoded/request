# Cinemania '95 in the browser

Microsoft's movie guide on CD-ROM: reviews by Leonard Maltin, Roger Ebert and Pauline Kael, stills, film clips, dialogue and music, for 19,667 movies up to 1994. It runs at `/cinemania`, reached from **Video Store → Internet Archive**.

## What happens

1. Nothing of Microsoft's is in this repository or in the image. **Get it from the Internet Archive** fetches two files into `cinemania/` in the data folder: the disc (`cinemania-95`, 621 MB) and a plain copy of Windows 3.11 (`win3_stock`, 15 MB). The server picks the files. A browser can't name another one.
2. The size and the SHA-1 checksum have to be the ones the Archive lists. A broken connection goes on where it stopped. Less than 500 MB of free space afterwards, and it doesn't start.
3. **Turn it on** runs Windows in [js-dos' build of DOSBox](https://github.com/js-dos/emulators), in a worker in the browser. The server only hands out the files, so it does no work for it.
4. **Remove it** deletes those files and nothing else.

It needs `REQUEST_ENABLE_CINEMA=true` and the Archive, which is on unless `REQUEST_ENABLE_ARCHIVE=false`. There is nothing else to set.

## How it is put together

The disc's own installer is never run. `web/src/routes/cinemania.ts` does what it would have done, each time, in memory:

- It reads the program, two libraries and two fonts off the disc and puts them on the C drive.
- Windows 3.11 opens a TrueType font through a small `.FOT` file that installers ask Windows to make. `fontFile` writes the same one.
- Windows gets a 640 by 480 screen, no swap file and no pointer acceleration. DOS copies those settings over the ones in the zip, which is unpacked last.

The disc stays on the server. `web/emulator.mjs` copies the emulator out of its npm package at build time and changes one line, so that the CD is read over HTTP one megabyte at a time instead of being held in memory. The build stops if that line ever looks different.

The old mouse only knows how far it moved. So the pointer goes to the top left corner first when it may have been lost, and counts from there. One report from that mouse holds 255 steps at most, so each one waits until the last has arrived.

## Limits

- Everything on the C drive is forgotten when it is turned off, so lists made in ListMaker are too.
- A phone has to be quick enough for the film clips. The **Keyboard** button opens the phone's own keyboard.
- Cinemania 96 and later need Windows 95, and don't run here.

## License

The emulator is GPL-2.0. Its license is served next to it at `/dosbox/LICENSE.txt`, and the source is at <https://github.com/js-dos/emulators>, version 8.5.3.

`tests/cinemania_smoke.py` runs the whole way with a stand-in disc and a stand-in Windows of its own.
