# For you

`/for-you` recommends movies, shows and audiobooks. Home shows the first of them. Both use the same order.

## Where titles come from

`src/recommended.json` names the lists: Criterion, every Best Picture winner, Roger Ebert's film of the year, the best of each decade since the 1930s, Tarantino (his films, what inspired them, and films like them) and 20 directors.

- **Needs TMDB** (`REQUEST_TMDB_TOKEN`). Criterion and the decades from the 1980s also need `REQUEST_MDBLIST_API_KEY`, and are left out without it.
- The server reads one list at a time and pauses between questions. Each list is read once a day. The first time takes a few minutes. After trouble it tries again in an hour, and what the list said before stays up. MDBList's titles are dropped after a week without an answer.
- A list with only names is matched on TMDB by title and year. A year that is more than one off is no match. Without the same name, only a well-known first result from that exact year counts.
- Best Picture winners and Ebert's picks are written down in the file, so a new winner has to be added by hand.
- Trending titles and the audiobook shelves count as lists too.

## Blogs

`src/blogs.json` names 101 film blogs from Feedspot's list. 80 can be read. The others are listed with the reason: they turn programs away, ask not to be read, or have no feed or secure address.

- Once a day Request opens a blog's feed and picks out headlines that promise films or shows to watch. Reviews, news, games, books and casino ads are passed over. It reads at most three new posts per visit.
- Titles come from the feed when it carries the whole post, otherwise from the page. A title needs the year beside it, or a headline about one year. It then has to match a TMDB title by exact name and year, with at least 20 votes. A post with fewer than three matches is not a list.
- Only the title, order and headline are kept, for 400 days. Never the writing.
- `robots.txt` is read first and followed, including the pause it asks for. Request says who it is and waits at least two seconds between questions. Addresses go through the same checks as every public address: HTTPS only, no private networks, every redirect checked.
- **Best of the year** gathers titles that at least two blogs put on a list about the same year. It fills up as blogs publish, so older years are thin.
- A numbered list without any years, or spread over several pages, is read partly or not at all.

Settings → What For you reads has a switch for every list and blog, and one per group. A source that is off is not read and doesn't count. `REQUEST_BLOGS_URL` points all blogs at a loopback stand-in for tests, and only works without sign-in on loopback.

## Digging through archives

Some sites keep years of lists. When nothing else is due, Request turns one page every few seconds until it has them all: a few lists, then another page of links. Sites take turns. This runs in the background for hours or days, stops with the server and carries on where it was.

- **Year-End Lists**: movies, shows and books for every year since 2011. Each list there counts as its own voice.
- **DigitalDreamDoor**: its movie and TV lists, up to 500 titles each.
- **Taste of Cinema**: its film lists, including lists spread over several pages.

Pages for this year and last are read again each week. Books are matched on Open Library by exact title and author, one a second, and need a cover.

What it learns shows up in three places. **Best of the year** ranks films, shows and books by how many lists agree. **The movies everyone lists** gathers what keeps turning up. A title on many lists also moves up everywhere on the page, and says how many. Settings shows how far the digging has come.

One-page lists sit in `src/recommended.json` with a `page`: Empire, Rotten Tomatoes, Rolling Stone, Time, America Magazine and the Canadian group. Rolling Stone and Time only put half of their hundred on the page itself. CBC's 50 greatest films by Canadians is written down in the file, because its page has no years. IMDb asks programs to stay away and Letterboxd turns them away.

## What decides the order

`web/src/routes/foryou.ts` adds up: genres, directors and authors the household watched or liked, how many lists have a title, its place on them, its TMDB rating, and a little chance that changes every day. Titles someone has browsed before move down. Watched, saved and hidden titles are left out.

**More like this** counts most. **Seen it** takes a title away without holding it against others like it. **Not for me** hides it everywhere, and Settings → Hidden titles brings it back. All three are shared by the household.

## Data

Migrations 0034 to 0036 add nine tables to the household database. Only titles, years and order are kept from a list. `GET /api/v1/cinema/for-you` returns the lists, their cards and what was said. `POST` takes `{key, title, verdict}` with `more`, `seen` or null.

## Acceptance

1. `python3 tests/foryou_smoke.py` reads made-up lists: matching by year, a list that is gone, and saved opinions.
2. `python3 tests/home_smoke.py` opens the page at phone width, says something about a title, narrows it to directors, and reloads the address.

## Deep Cuts

Open **For you → Deep Cuts** (`/for-you?type=deep`) or choose **Go deeper** on a movie. The dial moves from familiar favourites to smaller audiences and finally a daily wildcard. Shuffle changes the mix. The same household feedback, hidden titles, lists and catalogue power both views. Connections use cast, filmmakers, keywords and genres when available. Themed shelves use metadata clues. For example, “Under the radar in theatres” uses theatrical release information and fewer than 200 TMDB votes. It does not measure ticket sales.

**Never watched** starts on. **Never recommended** checks the previous browsing history retained by Request (up to 90 days and 10,000 entries). The current visit keeps a stable snapshot so posters stay put while scrolling. **Ready now** requires a playback link and excludes known missing or repairing streams.

When Jellyfin is configured, opening Deep Cuts reads played movies across the household (up to 20 accounts and 20,000 movies per account, cached for 15 minutes). Migration 0037 stores cumulative watched movie IDs, impression counts and catalogue progress. Unwatching in Jellyfin does not erase that history. Under **Filters, connections & history**, import a Letterboxd watched CSV or Trakt movie history JSON up to 5 MB. The browser matches CSV names and years only when unique, or uses explicit TMDB IDs. Confirm to save up to 10,000 IDs at a time. The file stays on your device.

Catalogue growth uses the existing TMDB token. Each pass checks up to six pages across decades, languages and vote counts, at least two minutes apart. Background growth stops after a week without visits. The guest collection selector uses configured MDBList lists or a fixed public Wikidata query for festival winners. No personal history is sent to Wikidata. Leave `REQUEST_WIKIDATA_API_URL` unset for the public endpoint. The override is for local test fixtures.

## Rating movies in Request

Choose the left or right half of a star on a TMDB movie page to give it half a star through five stars. **For you → Ratings** shows the household’s ratings, most recently changed first. Open a film to edit it or choose **Clear rating**. Hidden films stay hidden. These ratings belong to the selected profile, which defaults to Household.

A rated movie counts as familiar in recommendations and in the Deep Cuts **Never watched** filter. Three stars is neutral. Higher ratings favour similar films and lower scores reduce their rank. A rating takes precedence over inferred likes. Clearing a score restores the usual signals, including any existing watch history or feedback. Public scores and Jellyfin playback records never change.

Migration 0038 saves the score in half-star units and a small movie card in SQLite. The For You response includes these cards. No external account is required and no ratings are sent to other services.

## Following connections

In **For you → Deep Cuts**, search the local catalogue by title, original title, crew, actor or studio. Search includes familiar titles so you can use one as a starting point. Pick **Go deeper** on its movie page, or choose a director from indexed credits. **More by** shortcuts use the current starting film and household favourites. Director filmographies use up to 1,000 unique TMDB directing credits, cached for a week, with a local fallback. The discovery filters still apply, including **Never watched**. Clear that filter to include watched movies. Hidden films stay out.

A movie’s **Why this film?** line shows the strongest available connection or supporting evidence such as its audience score and vote count. The browser precomputes a score table per catalogue, starting film and feedback state. The discovery dial, filters and shuffle reuse it. Matching production roles use person ID and role together. Studio matches use the first credited studio name. The same name in a different job does not earn the same role bonus. Scores include genre preference, people, keywords and studio, with a cap on the total contribution of connections.

**Double feature** pairs films from the top 40 matches by shared credits, studio, subject or genre. A different language or era earns extra weight. Total runtime appears when both runtimes are known. **Movie roulette** draws three films from those matches and prefers different lead genres. **Spin again** changes the first pick. Both modes honour filters, including **Ready now**, and show a message if there are too few matches.

### Regression benchmark

Run `node --experimental-strip-types tests/recommendations_bench.mjs` from the repository root with Node 22.18 or later. The frontend CI job runs the same benchmark. Fifty synthetic cases hold popularity, genre and public score constant while varying writers, cinematographers, composers, directors and studios. Relevance is membership in the held-out favourite group. The gate requires at least 90% precision at five and a 50 percentage point gain over the unpersonalized control. This checks the ranking logic without collecting household data. A 5,000-film fixture also checks duplicate removal, filter compliance, dial behaviour, repeatability and programme choices. Wall time is informational.

## Personal profiles and movie night

**For You → + Add profile** creates a preference set for one person. The selector remembers the active profile on this device. Household keeps the original movie ratings and feedback. Personal profiles start empty. Profiles are for a trusted home and anyone who can open Request can switch profiles. Library access, requests, availability, globally hidden titles and previously browsed shelves remain shared.

**For You → My profile** offers the following views.

- **Rate your library** prioritizes seen movies, then available films and familiar catalogue titles. Tap half stars or swipe past a film. A swipe is temporary and carries no penalty. Use Ratings to change a saved score. TV series and audiobook detail pages also accept half stars.
- **Taste** groups positively rated films by credited director, actor, production country, genre and decade. The list favours repeat favourites and displays actual mean ratings and counts. More credits become available as the local catalogue fills.
- **Predictions** starts after three movie ratings. It estimates a score out of five using your average, weighted towards 3.25 for small samples, then adjusts for shared characteristics. Directors weigh more than genres, decades and countries. Movies without matching evidence have no estimate.
- **Movie night** compares two profiles. The lower estimate carries 75% of the weight. Already rated, logged, rejected and explicitly seen films are excluded. Public scores fill missing estimates for sorting only. Ready now restricts results to available films.
- **Diary** counts logged screenings and revisits by local calendar month. Choose **Film diary & feedback → Log viewing** on a movie page each time you watch. Removing an entry recalculates rewatches. Existing Jellyfin completion flags cannot identify who watched or the date of a rewatch, so Request doesn't assign those dates to individuals.
- **Feedback** lets you undo exclusions. “Too long” also lowers the rank of films over two hours. Genre feedback lowers similar titles. “Maybe later” sets aside just that title until undone.

## Tuning movie discovery

In **For You → My profile → Predictions**, choose a discovery level from Safe bets to Uncharted. Request saves it per profile on this device and uses it for Home and For You. Uncharted also admits highly rated films without personal evidence and labels them separately. The Deep Cuts dial still controls its own audience size and shuffle. **Viewing time** changes prediction ordering for this visit. Auto uses the device clock and gives a small boost to Friday evening action and comedy, Sunday afternoon classics and family films, or shorter late-night mysteries and thrillers.

**Taste** includes recurring combinations such as crime films from a particular decade, plus themes and cinematographers where credits exist. A pairing needs two examples. A rating retains 35% of its weight long term and the remainder halves every 180 days. “Not for me” lowers related combinations, themes and directors. Choose “Less of this genre” to downrank the whole genre.

Confidence describes the amount and consistency of matching evidence. It is a heuristic. Historical replay processes ratings by last update time, predicting each eligible title before adding its score. It uses the current catalogue and the latest saved rating per film. The displayed error is the mean absolute difference in stars over eligible predictions in the last 60 ratings. A smoothed correction of up to 0.45 stars compensates for systematic overestimates or underestimates. Replay cannot recreate an exact past screen or earlier versions of edited ratings.

## Optional Ollama plot matching

Install an embedding model on the Ollama host, for example with `ollama pull embeddinggemma`. In Arcane, set both variables for Request and redeploy. Use a trusted URL reachable from the Request container. This example assumes a shared network with service name `ollama`.

```yaml
REQUEST_OLLAMA_URL: "http://ollama:11434"
REQUEST_OLLAMA_EMBED_MODEL: "embeddinggemma"
```

Only the URL is shared with audiobook suggestions. The chat model and its opt-in switch are separate. Leave the embedding model blank to disable movie indexing.

A supervised worker sends up to 16 public movie plots and keyword lists per batch to `/api/embed`. It sends no profile or rating data. Request saves the signs of up to 1,024 vector components per movie in the rebuildable catalogue. A model name change or edited plot or keywords triggers reindexing. A new model under an unchanged tag requires a new tag to force a refresh.

Check **Predictions** for indexed films in the loaded catalogue. Reopen the view to refresh the count. Deep Cuts matches up to 12 starting films by signature similarity. Plot similarity can connect different genres and is an approximation of tone. The browser never waits on Ollama. On service errors, the worker retries after two minutes and previously indexed movies remain usable.

Run `python3 tests/semantic_smoke.py` with the debug binary for an isolated mock service test. Run `node --experimental-strip-types tests/recommendations_bench.mjs` for synthetic matching, feedback, confidence, time, diversity and drift checks.

## Connections across movies, TV and audiobooks

Open **For You → Connections** (`/for-you?type=connections`). Choose a four- or five-star favourite, including half stars, or search for a starting title. Use the format controls to focus on movies, shows, audiobooks or Archive material. Highly rated movie and TV detail pages also offer **Explore connections**.

The active profile ranks related titles using shared people and roles, authors, keywords, subjects, genres, optional plot signatures and optional story characteristics. Ratings across all three formats affect the order. The companion pick favours less widely rated titles when there is supporting evidence. A double feature pairs the starting movie with one other movie. Request excludes hidden titles, existing ratings, logged films, explicit seen marks and profile rejections from the suggested catalogue titles.

The book detail service can identify an adaptation even if its title changed. A small editorial list also connects particular editions and screen works by author, title and screen ID. The first film influence example connects Vertigo to Brian De Palma’s Obsession when the credits match. These lists are limited. Shared titles alone appear separately as possible adaptations. Plot and style matches never establish authorship, source material or influence.

The existing Archive viewer supplies indexed extras and recordings for films and taped television for shows. Audiobooks get an audio search by title. Interview searches use the author or a credited filmmaker or performer. Search hits can refer to another work or person with the same name. Results vary with catalogue coverage, available credits, Archive access and household moderation.

### Local Ollama settings

Set only the models you want. The example assumes the Request container can resolve the Ollama service and both models are installed there.

```yaml
REQUEST_OLLAMA_URL: "http://ollama:11434"
REQUEST_OLLAMA_EMBED_MODEL: "embeddinggemma"
REQUEST_OLLAMA_STYLE_MODEL: "qwen3:8b"
```

The embedding worker now covers movies, shows and Open Library works. The new optional style worker uses the generate endpoint and is off when the style model is blank. It processes one catalogue item at a time, waits ten seconds after each success, and waits three minutes after a service failure. The separate Archive tape summaries still use REQUEST_OLLAMA_MODEL.

The workers receive public descriptions and keywords or subjects. The style worker also receives the medium. Neither receives ratings or viewing history. Style labels are estimates from text, limited to a fixed vocabulary for atmosphere, pace, humour, visual style and narrative structure. Books never receive visual labels. Missing information stays blank. Reopen Connections to pick up new labels. Without Ollama the page still uses metadata and Archive links.

Run `python3 tests/connections_smoke.py` against a debug build for isolated API checks, `node --experimental-strip-types tests/recommendations_bench.mjs` for ranking tests, and `python3 tests/home_smoke.py` after building the web app for the mobile flow.
