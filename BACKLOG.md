# Request backlog

## Library integration

Keep [Library (Keeper)](https://github.com/nickmackenzie1/keeper) and Request independently deployable. Library owns physical copies, offline scanning and the hunt list. Request owns discovery, requests and transfers. Playback stays in the media apps. This work extends the [delivery roadmap](docs/ROADMAP.md).

### First — read-only collection lookup

- [ ] **Keeper** — Document the existing `/api/share/records` response and add a scoped, read-only movie lookup by TMDB ID. Return owned formats and edition information when available. Exclude purchase notes, device data and deleted copies. Verify that the existing Stereo integration still works.
- [ ] **Request** — Add an optional Library connection in Advanced Settings with a server-side credential, connection test and last successful sync time. Verify that disabling it leaves normal search unchanged and that credentials never reach the browser or logs.
- [ ] **Request** — Show physical ownership alongside digital availability as movie and music search land. Match by provider ID and preserve edition differences. Test a Blu-ray with no digital copy, a same-title remake, a different pressing and an unreachable Library. An outage must never imply that a title is missing.

### Next — shared hunt list and books

- [ ] **Both** — Let family members add a specific format to Library’s hunt list from Request. Require explicit write permission. Verify that retries create one entry, an offline phone can mark it found after syncing, and a hunt never triggers a download.
- [ ] **Keeper** — Support physical books, ISBN scanning, manual entry and offline sync. Keep editions and individual copies distinct. Test two editions of the same book and a book without a barcode.
- [ ] **Request** — Show a physical book and its Audiobookshelf recording independently. Owning the hardcover must still allow requesting the audiobook. A confirmed recording should link to Audiobookshelf.

### Later — family access and consistency

- [ ] **Request** — Evaluate House membership alongside the planned Pocket ID sign-in. Verify that a family member can request a title without seeing provider credentials or changing settings. Keep download clients private.
- [ ] **Both** — Align ownership labels, artwork and mobile actions. Test the same title in both apps and confirm Library’s barcode check still works in airplane mode.
