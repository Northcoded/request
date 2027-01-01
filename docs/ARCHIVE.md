# The Internet Archive

Open **Video Store → Internet Archive** (`/archive`), or press **Look in the Internet Archive** under a search. Movie pages show **Taped off TV** when someone recorded that very film, and **At the Internet Archive** when the Archive's film collections hold all of it.

It is on whenever [cinema](FRIDAY-NIGHT.md) is. `REQUEST_ENABLE_ARCHIVE=false` turns it off.

## What is on a tape

Under each tape is a line about what is on it. It comes from the uploader's own notes: thanks, links, file sizes and copyright talk are left out, and the whole text is on the tape's page. A tape without notes gets what its name says, such as "As Fox showed it on October 13, 1992, commercials and all."

With an Ollama at home, the line gets shorter and better, and a shouted name gets a readable one. Request uses `REQUEST_OLLAMA_URL`, and `REQUEST_OLLAMA_MODEL` or else the first model there that can write. It was tuned with `qwen3:8b`.

- Only tapes someone has looked at in the last 20 minutes are written about, one at a time, the latest first. Each is written once and kept.
- A line is thrown away when a name or a number in it isn't in the notes, when much of the rest isn't either, or when it only repeats the title. The uploader's own words stay then. A misread sentence can still slip through.
- Ollama gets the public title, tags and notes of a tape, and nothing about the household.
- Without Ollama, or while it is off, everything works with the notes. `REQUEST_ENABLE_TAPE_NOTES=false` leaves Ollama out of it for good.

## What it does

* **Featured.** Five titles a day from a list picked by hand in `web/src/routes/featured.ts`, each shown by its own stills. One the Archive has taken down is skipped.
* **Shelves.** Dinner and a Movie, MonsterVision, USA Up All Night, network movie nights, horror hosts and pay TV stand in the Video Store as tapes. The Archive page sorts more into Movie nights, TV, Kids, Films, and Radio and music. Many of the TV searches come from [Rabbit Ears](https://github.com/Northcoded/Rabbitears). Trailers, bumpers and ad reels are left out by their title and size.
* **Films.** About 5,600 films with a page of their own here, by kind, decade and fame. People at [Wikidata](https://www.wikidata.org/wiki/Property:P724) linked them to their TMDB number by hand, and `tools/films.py` checks each one at archive.org. Their pages have **Watch at the Archive**, and For you has four lists of them.
* **To judge.** Nothing is left out of that list. Films from 1978 on without an open licence, adult films and Nazi propaganda wait under **To judge** until someone presses **Allow**. Any decision can be changed.
* **Extras.** Movie pages show trailers, commentary, deleted scenes, how the film was made, hosts who showed it (Svengoolie, Elvira, Mystery Science Theater 3000 and others) and the Siskel & Ebert episode about it. Titles must name this very film. `tools/reviews.py` lists which films each Siskel & Ebert recording covers.
* **By year.** A dial from 1950 to 2009 shows what was taped that year. The front page has tapes made on today's date.
* **Taped off TV.** Movies and shows both have it. For a film, the recording must carry the film's exact name, words that say it was on TV, and no sequel number or older year. A tape with an unusual title can be missed.
* **Search.** All of the Archive's video and audio, by relevance.
* **Following.** **Follow this search**, or **Follow** on a shelf. Twice a day Request asks for uploads since then, shows them under **New since you followed** and notifies the device that followed. A search finds only what carries the words in its title. Nothing is saved by itself.
* **All of a shelf.** **All 125** on a shelf shows everything its search finds, and nothing is taken out there. **Follow** is there too.
* **Scenes.** The Archive's stills jump to their moment. Request keeps where someone stopped in that browser, for the last 30 items.
* **Playing.** The browser plays the file straight from archive.org, so the Archive sees the address of whoever is watching.
* **Full films.** Every copy with the film's exact name and a year within one of the release, whoever uploaded it. The ones from the Archive's own film collections come first.
* **Saving.** **Save to Jellyfin** puts a video in the movies library, or one or more in the TV library as episodes. Season and episode numbers come from the file names, or else from their order.

## Download or stream

* **Download** copies the video. One file at a time, and it goes on where it stopped after a restart or a lost connection. It must match the Archive's size and SHA-1 before it appears in the library. Until then it waits in `.request-archive` inside that library, which Jellyfin skips. Request leaves 2 GB free on the disk.
* **Stream** writes one small `.strm` file with the archive.org address. It takes no space, but it can stall on sharper tapes, and it stops working if the Archive takes the video down. Request checks once a week and says so.
* Some uploads are sharper than the copy the Archive made for browsers. Then you can pick either one.
* **Remove** deletes only what Request put there. A file that changed since is left alone.

Each item shows the rights its uploader listed, or "No rights listed". Request doesn't judge them, leaves nothing out because of them, and saves nothing by itself. Films that could be a question wait under **To judge**, where the household decides.

## Horror hosts

**Horror hosts** has films as Svengoolie, Elvira, MST3K, Joe Bob Briggs and others showed them, with everything in between. `tools/hosts.py` finds everything that names a host, and looks up which film it is. A recording whose film nobody can name keeps its own title. The film's page shows its nights among the extras.

Nothing is left out. Recordings that look like a clip, an interview or an opening, and those the Archive only lends, wait under **To judge**. Allow them or leave them out there, and change your mind later.

## Serials

**Serials** has cliffhangers that are at the Archive chapter by chapter, from `tools/serials.py`. Start one, and its first chapter opens. The next one opens every Saturday at 13:00 UTC, with a notification on the phone that started it. When the server was off for weeks, still only one opens. **Open every chapter** ends the waiting.

**Put it in Jellyfin** makes the serial a show in the TV library. Each chapter joins it when it opens, as a link to archive.org. **Stop** forgets the serial and leaves those files, which are under **Saved** like everything else from the Archive. Serials with chapters missing say which ones.

## What it asks

Two requests at a time to `archive.org`. After a 429 or 503 it asks nothing for a minute. Shelves and items are kept for a day, and the tapes of a film for a week.

Films need the settings of [cached movies](FRIDAY-NIGHT.md): `REQUEST_ENABLE_STREAM_POC`, `REQUEST_STREAM_MOVIES_DIR`, `REQUEST_JELLYFIN_MOVIES_PATH` and Jellyfin's address and key. Episodes need the two for [TV](TV-SEASONS.md). To stream, Jellyfin must be able to reach archive.org. Migration 0039 adds `archive_saves`, 0042 what copies and episodes need, 0044 `archive_follows` and `archive_finds`, 0045 `archive_judged`, and 0047 `serials` and `archive_items_judged`.

## Checked with

`python3 tests/archive_smoke.py`, after both builds. It uses stand-ins for archive.org and Jellyfin. `REQUEST_ARCHIVE_URL` points there, and is ignored unless sign-in is off on a loopback address. The searches and titles were also tried against the real Archive. Saved films, a downloaded episode, a streamed set and a download that was killed halfway were tried with the real Archive and Jellyfin 12.4. Playing them on a TV app hasn't been tested.
