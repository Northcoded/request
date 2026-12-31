# The Video Store

## Your own store

**Video Store → Open your own store** starts a video store that belongs to the household. Everyone at home runs the same one. It is played from the inside (`/video-store/inside`). The computer on the counter, or the **Office** button, opens the office over it (`/video-store/manage`). It is a game: it never requests, downloads or deletes anything.

It keeps running when nobody is looking. An hour in the store takes almost five minutes while it is open and a quarter of a minute at night, so a store day is an hour and a week is seven. Nothing runs in the background: each time someone opens it, the server lives through the hours it missed, up to 14 real days. After a longer absence it was closed for the rest.

**What it sells** comes from the lists on For you that are turned on. One list fills the first shelves. After that every list is a catalogue to buy from. The more lists agree on a film, the more people want it. TMDB's score and its age count too.

| Part | What is there |
| --- | --- |
| Office | What happens on the floor, mail with choices, this week's match and what regulars ask for |
| Stock | Every tape: how often it went out, what it earned, how worn it is |
| Buy | Half-price films of the day, every list, and a search |
| Store | The list in the window, prices, and things to buy |
| Team | Your skills, staff and regulars |
| League | Eight stores, 14 weeks a season, five leagues. The top two go up and the last two go down |

There are three copies of every film. On the shelf they stand side by side, and a gap means it is out.

What the household does counts. A film someone has watched rents a little better, and one rated four stars or more is a pick and rents a lot better. New watches and ratings give experience, which gives levels and skill points.

A store can't be lost. If it owes more than $60 at the end of a week, the bank takes the tapes nobody rented.

Mail that isn't answered within three store days answers itself with the last choice.

The state is one row in `request.db` (`video_store`). Every other store in it is invented.

## Bring a film

Once a store week someone puts a film of their own on the stand by the door: one that was rated, watched or is at home. After seven store days it is a smash, a hit, fine or a flop, by its share of everything that was rented. A high rating helps, and so do regulars who love that aisle. The fewer lists a film is on, the wider the odds: a famous one is safe, and one nobody lists can sink or take off. A smash teaches most, brings people in, and has everybody after that aisle for ten store days. The film stays in the store either way.

## Tell somebody what to watch

While the store is open there is usually someone who doesn't know. They name an aisle and a mood, and there are three films to choose from. One is exactly right. Experience for this stops after a dozen in a store day.

## Decorate

Walls, floors, signs and things for the room cost the store's money once. The six frames on the walls take any film in stock.

## Inside

With a store of your own the shelves hold your tapes and the sign has its name. Without one, **Walk in** on the Video Store page shows what the page outside shows. Up to 24 films stand in an aisle, and up to 21 aisles in the room. The spines around them are only for show.

The people are the ones in the books: whoever rented something in the last store hour walks in, takes that tape and pays, one after another. A few more only look around. Staff straighten the shelves.

Drag to look. Tap the floor to walk, a tape to take it, or an aisle sign to go there. On a phone there is also a stick under the left thumb, and on a computer W A S D and the arrow keys. **E** or Enter takes what is straight ahead. **Take it home** opens the title.

Light is worked out for every pixel by one shader (`light3d.ts`): tubes, a few coloured lamps, soft shadows from the racks, and dark corners where things stand. The floor shows the room upside down. The lens (`lens3d.ts`) makes bright things glow. A device that can't keep up gets fewer pixels first, and then a floor without reflections. After midnight the lights go down until noon.

The people come from `web/static/people.bin`, 1.8 MB that only someone who walks in downloads. `node tools/people.mjs` sculpts it: six bodies and ten heads. The shader in `person3d.ts` paints skin, eyes, hair and clothes on them, so no two look alike, and `figure3d.ts` moves them.

It is drawn with [three.js](https://threejs.org) (MIT), which is loaded only by someone who walks in. Nothing is drawn from another site: TMDB posters and Archive pictures come through Request's own cache, and a tape without a picture gets a printed cover. Where a browser can't draw it, the page says so. The room has no list of tapes for a screen reader. **Stock** and the page outside do.

## Work a shift

Once every store day. It lasts two and a half minutes, and gets harder with your level and league.

1. People come to the counter and ask for one tape, or anything from an aisle. Tap a request to light up its aisle.
2. Take the tape and tap the request, now green, to hand it over. Quick service earns a tip. Someone who waits too long leaves, and takes a star along.
3. Rented tapes come back to the bin by the door. Rewind them, put them back, and earn a dollar each.
4. At closing, what you earned goes in the till, and the rentals count in the league. Leaving early counts for nothing.

What the store has bought helps here too, such as a bigger bag or comfy chairs. The sound switch is kept in that browser.

## Checked with

* `cargo test store::` lives through six seasons with and without a manager.
* `node --experimental-strip-types tests/shift_bench.mjs` plays the shift's rules without a store.
* `python3 tests/shop_smoke.py` opens a store, buys, hires, brings a film, helps a customer, paints, lets two weeks go by and works a shift.
* `python3 tests/store_smoke.py` walks in without a store of one's own. Both are drawn without a graphics card. Speed on a real phone hasn't been measured.
