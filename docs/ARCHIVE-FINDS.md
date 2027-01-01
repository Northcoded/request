# What goes with a film

The Internet Archive holds a lot that belongs to a film without being the film: a recording from TBS with the commercials, the play on the radio, the review on TV, the game, the script. Most of it is hard to find by searching, because an upload is often named after the tape and not after what is on it.

`tools/finds.py` reads through those uploads, works out which film each one is about and writes a list for each kind in `src/archive/finds`. The lists come with the app. At the first start after an update they go into an SQLite database of their own, `finds.db` in the data folder, where a film's page looks them up by its TMDB number. Searches use its full-text index. The file can be deleted while Request is stopped, and fills again in a few seconds.

| Kind | What it is |
| --- | --- |
| `tape` | Films taped off TV, with the channel and the date. Collections of many films have a row for each film |
| `review` | Siskel & Ebert, Ebert & Roeper, Sneak Previews |
| `opening` | What came before the film on a rental tape or a disc |
| `cut` | TV versions, workprints, director's cuts, fan edits, laserdiscs, deleted scenes |
| `radio` | Lux Radio Theatre, Screen Guild Theater and five more shows, one row for each broadcast |
| `game` | Games that run in the Archive's emulator |
| `script`, `press`, `magazine` | Drafts and screenplays, studio pressbooks, issues of film magazines |
| `cover` | Scans of VHS boxes. The Video Store puts them on the tapes |
| `record` | Read-along records and Disneyland Records |
| `site` | The film's website when it was new, from the Wayback Machine |

## Where it shows

- On a film's page, under the Archive's own copies. One row of buttons switches between the kinds.
- **Internet Archive → Movie extras**, with a shelf for each channel, show, machine or decade.
- In a search of the Archive, which finds films inside tapes too.
- At the [drive-in](DRIVE-IN.md). When the Archive has the opening of this film's rental tape, it runs before the film instead of other trailers.

Scripts and magazines open in the Archive's reader, games in its emulator. Both are frames from `archive.org`, so the browser needs to reach it. Most old games want a keyboard or a controller.

## What is left to somebody here

Names are matched with the years around them against Wikidata's list of films. Whatever stays doubtful isn't dropped. It waits under **To judge**: a tape whose description only mentions a film, a game that may only share its name, a website that may be the studio's.

Two things are left out of the lists on purpose. Of a game that was uploaded many times for the same machine, only the copy most people played is listed. And an upload called an extended or alternate version is only listed when it is a version of a film somebody can name.

## Making the lists again

```
python3 tools/sites.py
python3 tools/finds.py            # all of them, or name the kinds
```

The answers are kept in the temporary folder, so stopping and starting again costs nothing. `tools/sites.py` asks the Wayback Machine once a second and takes about an hour.
