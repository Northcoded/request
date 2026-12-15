# Request design system — Editorial

## Audiobooks
Use warm ivory paper, dark ink, rust actions and fine rules. Serve Playfair Display for headings, DM Sans for controls and Cormorant Garamond for opening lines locally. Font licenses live alongside the WOFF files. Keep the original cover ratio and use a typeset fallback when art is missing.

## Layout
- Desktop uses a top bar, a manually selected classic, and six other classics. Opening lines are omitted at smaller sizes. Keep the details drawer in context.
- Mobile uses bottom navigation, touch-sized controls and swipeable shelves. No essential action requires hover.
- Discover, Browse, My Library and Downloads are primary. Settings stays behind the gear.
- My Library combines local classic bookmarks with confirmed Audiobookshelf imports in the latest 100 visible request records. It does not enumerate the whole server library.
- The spotlight checks for a playable library match when downloads are enabled. Show Listen for a match, progress for an existing request, Download for an enabled source, or Find recordings for discovery alone.

## Interaction
- Search results stream progressively without shifting the page excessively; display provider/freshness only where helpful.
- Request button reflects real state: Request / Needs approval / Queued / Downloading / Available / Watch / Listen / Failed.
- Spring transitions and View Transitions where supported; respect prefers-reduced-motion, do not trap keyboard focus.
- Keyboard search shortcut and accessible dialogs; no hidden admin controls in family views.
- Status includes clear stage, source provenance if allowed, retry explanations and actual transfer progress.

## Content & copy
Never show simulated ratings, fake trending data, fabricated download progress or AI-invented metadata as factual. Attribution/credits whenever provider terms require. UI copy is short, human and calm.

## Implementation checklist
Tokens for text, accent, error, muted, overlay; layouts for 360px/768px/1440px; skeletons, empty states, errors; keyboard and screen-reader audits; reduced-motion; screenshot comparisons; performance budgets.
