# Request Playback and Behind the Scene

## Direction

Request becomes the household's playback interface, independent of the media
server. Jellyfin remains the video library and transcoder; Audiobookshelf
remains the audiobook library and chapter/progress service. No new services,
storage of media bytes, or changes to acquisition are required.

### Foundation (opt-in preview)

Set `REQUEST_ENABLE_IN_APP_PLAYBACK=true` on a trusted household server with
the existing `REQUEST_ENABLE_CINEMA=true` and Jellyfin configuration. The
existing sign-in/LAN gate applies to every playback route. The flag defaults
off. The shared Jellyfin key permits household access to its authorized library;
do not enable this if household members have different media permissions
enforced only by separate Jellyfin accounts.

Movies and the next playable episode with a verified Jellyfin item can show a
**Watch in Request** button; the existing Jellyfin link remains. The preview
uses the existing web interface, so it can also run in the Fire TV shell when
that PR is merged. It is not yet a native Fire TV decoder or a replacement for
the full Jellyfin client. Unsupported codecs and failed streams fall back to
Jellyfin; no automatic transcoding, selection of tracks, playback history
writes, or resume synchronization in this milestone.

GET `/api/v1/playback/jellyfin/{itemId}` returns a provider-neutral descriptor:
provider, exact video item ID, kind, title, durationMs, direct mediaPath, method,
chapterStartsMs, credits, and sceneFacts (empty until there is verified scene
evidence). The authenticated media URL supports GET/HEAD with a single byte
range. It validates exact 32-hex IDs against Jellyfin's library before
streaming a Movie/Episode only, never sends credentials, upstream paths, URLs,
or raw JSON to a client, and refuses redirects and non-video responses.

### Behind the Scene

Default: on request only. The remote can focus and select **Behind the Scene**;
Info or ContextMenu keyboard events can toggle it where supported. No trivia
interrupts playback. The panel follows actual playback time. It shows neutral
numbered chapter boundaries only if Jellyfin returns one unambiguous media
version, and offers an explicitly opened list of credited cast and crew, not
actors proven to be on screen. Character names, plot summaries, chapter
titles, and future scene facts are excluded to reduce spoilers.

The shared timeline contract supports start/end milliseconds, evidence source
and a spoiler-safe flag. Any future scene analysis must bind to exact media
version/episode, not just TMDB ID; cuts, edits and commercial breaks shift
timestamps. Credits alone cannot establish scene presence. Prefer authorized
timestamped production notes, subtitle cues and verified scene annotations;
only expose evidence-backed facts with provenance and confidence. Never
invent scene trivia, use name recognition as proof of on-screen presence, or
claim soundtrack identification without evidence. AI is optional and local.

## Next milestones

1. Native Android Media3 renderer with authenticated same-origin requests,
   real capabilities and Jellyfin playback negotiation (direct, remux,
   transcoded HLS), secure session lifecycle/seek, audio/subtitles, remote
   shortcut and renderer state; keep server keys private.
2. Explicit household-to-provider user mapping and per-profile resume/history,
   watched-state synchronization, next episode and bounded recovery.
3. Audiobookshelf adapter and native audio playback, chapters, sleep timer,
   speed and progress using the same session abstraction.
4. Version-aware scene annotation storage in the rebuildable catalogue,
   optional licensed/local evidence sources, source attribution and confidence
   thresholds. Only verified scene information is shown; no unsupported
   graphics or automatic pop-ups.
5. Hardware acceptance on TCL Fire OS (version pending) and desktop/mobile.

## Acceptance

Run `cargo test --locked playback::tests`, `cargo fmt --all -- --check`,
`cargo clippy --locked -- -D warnings`, `cd web && npm ci && npm run check && npm run build`
and, from the root, `node --experimental-strip-types tests/playback_timeline.mjs`
and `python3 tests/in_app_playback_smoke.py` after `cargo build --locked`.
Check real authorized video on a TV/desktop: open, play/pause, seek, toggle
the panel, close, fallback for incompatible files; show no guesses or
spoilers. Check flag-off behaviour and existing auth gates.
