<div align="center">

<img src="docs/readme/hero.svg" alt="Request" width="100%">

**Movies, TV and audiobooks for the whole house.<br>Find it, ask for it, and it turns up in Jellyfin or Audiobookshelf.**

[![CI](https://github.com/Northcoded/request/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Northcoded/request/actions/workflows/ci.yml)
&nbsp;![Rust](https://img.shields.io/badge/Rust-Axum-f2542d)
&nbsp;![Svelte 5](https://img.shields.io/badge/Svelte-5-ff8a5b)
&nbsp;![SQLite](https://img.shields.io/badge/data-SQLite-0e9594)
&nbsp;![One container](https://img.shields.io/badge/runs%20in-one%20container-7b2cbf)

[**Quick start**](#quick-start) · [**What it does**](#what-it-does) · [**The Video Store**](#the-video-store) · [**How it works**](#how-it-works) · [**All the docs**](#all-the-docs)

</div>

<br>

<img src="docs/readme/video-store.jpg" alt="The Video Store, with a neon sign, popcorn and an old TV" width="100%">

## What it does

| | |
| --- | --- |
| **Find** | One search for movies, series, books and audiobooks. Cast, seasons, sagas, awards, reviews, trailers, and scores from IMDb, Rotten Tomatoes, Metacritic and Letterboxd |
| **Ask** | One tap. Request looks for a good copy, checks that it's real, and carries on by itself when one fails |
| **Watch and listen** | It lands in Jellyfin or Audiobookshelf, and a phone hears about it the moment it's ready |
| **Wait** | Not out yet? It gets it on the day. Following a series brings the new episodes, or the whole season once it's finished |
| **For you** | Picks that learn from your stars, with a dial from safe bets to uncharted and a profile for everyone at home |
| **Tidy** | Rate or hide anything straight from its cover. Keep what matters, and let finished things go |

It's a web app that installs on an iPhone, an Android phone, a computer or a TV browser. There are children's ages on the covers. The [Fire TV app foundation](docs/FIRE-TV.md) adds a LAN-installed APK and directional navigation; native playback and complete remote coverage are still being developed.

## The Video Store

Tapes stand by their spines. Slide one out and take it home. Or walk in, in 3D, and then run the place: stock the shelves, hire staff, and see which of your films people rent.

<table>
<tr>
<td width="50%"><img src="docs/readme/walk-in.jpg" alt="Inside the store, in 3D"><br><b>Walk in.</b> A store in 3D, filled with your own films. <a href="docs/VIDEO-STORE.md">More</a></td>
<td width="50%"><img src="docs/readme/drive-in.jpg" alt="A lit drive-in board for Carnival of Souls, with the evening's program"><br><b>Drive-in night.</b> Newsreel, cartoon, snack bar, then your film. Here or on the TV. <a href="docs/DRIVE-IN.md">More</a></td>
</tr>
</table>

## The Internet Archive, sorted by movie

About 27,000 finds, each matched to its movie where one could be named. Open a movie and they're there.

<table>
<tr>
<td width="50%"><img src="docs/readme/tape.jpg" alt="Dumb and Dumber as it was on TBS in 1997"><br><b>Taped off TV.</b> As it aired, commercials and all</td>
<td width="50%"><img src="docs/readme/pressbooks.jpg" alt="Shelves of Warner Bros. and Columbia pressbooks"><br><b>On paper.</b> 1,653 studio pressbooks, 2,060 screenplays and the film magazines</td>
</tr>
<tr>
<td width="50%"><img src="docs/readme/games.jpg" alt="Old movie games by machine"><br><b>Games of the movie.</b> They run in the browser</td>
<td width="50%"><img src="docs/readme/serials.jpg" alt="Saturday serials, a chapter a week"><br><b>Saturday serials.</b> A new chapter every week</td>
</tr>
</table>

Also radio plays with the original stars, Siskel & Ebert, the previews from the rental tape, other cuts, scanned VHS boxes, horror hosts, and [commentary](docs/COMMENTARY.md) that plays over the film and becomes an audio track in Jellyfin. And Microsoft's [Cinemania '95](docs/CINEMANIA.md), running in the browser on the Windows it was made for. [What goes with a film](docs/ARCHIVE-FINDS.md) has the whole list, and [The Internet Archive](docs/ARCHIVE.md) covers saving things.

## Quick start

To look around on your own computer, with sign-in off:

```sh
podman run --rm --network host \
  -e REQUEST_AUTH=off -e REQUEST_BIND=127.0.0.1:8787 \
  -e REQUEST_ENABLE_CINEMA=true -e REQUEST_TMDB_TOKEN=your-token \
  -v request-data:/data ghcr.io/northcoded/request:stable
```

Then open <http://127.0.0.1:8787>. The token is the free **API Read Access Token** from [TMDB](https://www.themoviedb.org/settings/api). `--network host` needs Linux.

For the household, start from [`compose.yaml`](compose.yaml) and add what you have:

| You have | Set up | You get |
| --- | --- | --- |
| Jellyfin | [Friday Night](docs/FRIDAY-NIGHT.md) | What's already on the shelf, and one tap to play it |
| TorBox | [Transfers](docs/DEBRID.md), [streaming](docs/JELLYFIN-STRM.md) | Movies and seasons that stream without filling a disk |
| Prowlarr | [Search](docs/PROWLARR.md) | Your indexers, with fakes weeded out and their limits respected |
| Audiobookshelf | [Audiobooks](docs/AUDIOBOOKBAY.md), [through TorBox](docs/TORBOX-AUDIOBOOKS.md) | Books with their chapters and covers, in the right folder |
| Pocket ID | [Sign-in](docs/POCKET-ID.md) | A passkey for everyone at home. Until then Request stays locked |
| Ollama | [Plot matching](docs/RECOMMENDATIONS.md) | Picks by what a story is about, worked out at home |

Everything except TMDB is optional, and downloads stay off until you turn them on.

## How it works

```mermaid
flowchart LR
  you([Phone, computer, TV]) --> app
  subgraph box [One container]
    app[Svelte app] <--> api[Rust server]
    api <--> db[(SQLite)]
  end
  api --> info[TMDB, Open Library, ratings]
  api --> ia[Internet Archive]
  api --> find[Prowlarr and other sources]
  find --> tb[TorBox or qBittorrent]
  tb --> check{Is it the real thing?}
  check -- no, next one --> find
  check -- yes --> jf[Jellyfin]
  check -- yes --> abs[Audiobookshelf]
```

- **Keys stay on the server.** The browser never sees one, and every outside address is checked before it's opened.
- **Nothing of yours is overwritten.** A file is checked first and only then moved into the library.
- **It backs itself up** before an update changes the database, and stops if that copy fails.
- **Just SQLite.** No Redis, no Postgres, nothing else to look after.

## All the docs

| Watching | Listening | Looking around | Running it |
| --- | --- | --- | --- |
| [Friday Night setup](docs/FRIDAY-NIGHT.md) | [Setup and limits](docs/PIPELINE.md) | [Explore](docs/EXPLORE.md) | [Deployment](docs/DEPLOYMENT.md) |
| [TorBox transfers](docs/DEBRID.md) | [Downloads](docs/AUDIOBOOKBAY.md) | [For you](docs/RECOMMENDATIONS.md) | [Sign-in](docs/POCKET-ID.md) |
| [Jellyfin streaming](docs/JELLYFIN-STRM.md) | [Through TorBox](docs/TORBOX-AUDIOBOOKS.md) | [Coming soon](docs/COMING-SOON.md) | [Security](docs/SECURITY.md) |
| [Prowlarr](docs/PROWLARR.md) | [LibriVox](docs/LIBRIVOX.md) | [Video Store](docs/VIDEO-STORE.md) | [Notifications](docs/NOTIFICATIONS.md) |
| [TV seasons](docs/TV-SEASONS.md) | [Author and series watches](docs/DISCOVERY.md) | [Drive-in night](docs/DRIVE-IN.md) | [Offline copies](docs/OFFLINE.md) |
| [Keeping titles](docs/KEEPING.md) | [Queue](docs/QUEUE.md) | [Internet Archive](docs/ARCHIVE.md) | [Database](docs/DATABASE.md) |
| [Patience](docs/PATIENCE.md) | [Usenet](docs/USENET.md) | [Commentary](docs/COMMENTARY.md) | [Architecture](docs/ARCHITECTURE.md) |
| | | [Cinemania '95](docs/CINEMANIA.md) | |

<details>
<summary><b>Working on it</b></summary>
<br>

Read [AGENTS.md](AGENTS.md) first. It has the rules every change follows. Then [Product](docs/PRODUCT.md), [Design](docs/DESIGN.md), [Providers](docs/PROVIDERS.md), [Vision and direction](docs/VISION.md) and [Roadmap](docs/ROADMAP.md).

```sh
(cd web && npm ci && npm run check && npm run build)
cargo fmt --check && cargo clippy --locked --all-targets -- -D warnings
cargo test --locked && cargo build --locked
REQUEST_AUTH=off REQUEST_BIND=127.0.0.1:8787 target/debug/request
```

Every feature has a test in `tests/*_smoke.py` that uses the app in a browser, with stand-ins for everything outside.

</details>

<br>

<sub>This product uses the TMDB API but is not endorsed or certified by TMDB. What the Internet Archive lists belongs to whoever made it, and Request shows the rights each item states. Lettering is [Archivo](https://github.com/Omnibus-Type/Archivo), under the SIL Open Font License. [Cover credits](docs/COVERS.md).</sub>
