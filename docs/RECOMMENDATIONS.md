# For you

`/for-you` recommends movies, shows and audiobooks. Home shows the first of them. Both use the same order.

## Where titles come from

`src/recommended.json` names the lists: Criterion, every Best Picture winner, Roger Ebert's film of the year, the best of each decade since the 1930s, Tarantino (his films, what inspired them, and films like them) and 20 directors.

- **Needs TMDB** (`REQUEST_TMDB_TOKEN`). Criterion and the decades from the 1980s also need `REQUEST_MDBLIST_API_KEY`, and are left out without it.
- The server reads one list at a time and pauses between questions. Each list is read once a day. The first time takes a few minutes. After trouble it tries again in an hour, and what the list said before stays up. MDBList's titles are dropped after a week without an answer.
- A list with only names is matched on TMDB by title and year. A year that is more than one off is no match. Without the same name, only a well-known first result from that exact year counts.
- Best Picture winners and Ebert's picks are written down in the file, so a new winner has to be added by hand.
- Trending titles and the audiobook shelves count as lists too.

## What decides the order

`web/src/routes/foryou.ts` adds up: genres, directors and authors the household watched or liked, how many lists have a title, its place on them, its TMDB rating, and a little chance that changes every day. Titles someone has browsed before move down. Watched, saved and hidden titles are left out.

**More like this** counts most. **Seen it** takes a title away without holding it against others like it. **Not for me** hides it everywhere, and Settings → Hidden titles brings it back. All three are shared by the household.

## Data

Migration 0034 adds five tables to the household database. Only titles, years and order are kept from a list. `GET /api/v1/cinema/for-you` returns the lists, their cards and what was said. `POST` takes `{key, title, verdict}` with `more`, `seen` or null.

## Acceptance

1. `python3 tests/foryou_smoke.py` reads made-up lists: matching by year, a list that is gone, and saved opinions.
2. `python3 tests/home_smoke.py` opens the page at phone width, says something about a title, narrows it to directors, and reloads the address.
