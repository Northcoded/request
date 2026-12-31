# Inside the Video Store

**Video Store → Walk in** (`/video-store/inside`) opens the store as a room. Its shelves hold the same tapes as the page outside, up to 24 to an aisle and 21 aisles.

Drag to look. Tap the floor to walk, a tape to take it, or an aisle sign to go there. On a phone there is also a stick under the left thumb, and on a computer W A S D and the arrow keys. **E** or Enter takes what is straight ahead. **Take it home** opens the title.

It is drawn with [three.js](https://threejs.org) (MIT), which is loaded only by someone who walks in. Nothing is drawn from another site: TMDB posters and Archive pictures come through Request's own cache, and a tape without a picture gets a printed cover. Where a browser can't draw it, the page says so. The room has no list of tapes for a screen reader. The page outside does.

## Work a shift

A day lasts two and a half minutes.

1. People come to the counter and ask for one tape, or anything from an aisle. Tap a request to light up its aisle.
2. Take the tape and tap the request, now green, to hand it over. Quick service earns a tip. Someone who waits too long leaves, and takes a star along.
3. Rented tapes come back to the bin by the door. Rewind them, put them back, and earn a dollar each.
4. The rent is due at closing and grows every day. What is left buys extras, such as a bigger bag or a popcorn machine. No stars or no rent closes the store.

The run, the best run and the sound switch are kept in that browser. The game asks nothing of the server and never touches downloads or Jellyfin.

## Checked with

* `node --experimental-strip-types tests/shift_bench.mjs` plays the rules without a store. An idler lasts one day, a slow clerk about ten.
* `python3 tests/store_smoke.py` walks in, takes a tape, opens it, comes back and starts a shift, drawn without a graphics card. Speed on a real phone hasn't been measured.
