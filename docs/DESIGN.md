# Request design system — premium hybrid

## Product feel
Apple TV-level cinematic discovery; Linear-like precise management; Roon-like music exploration. The interface is a household media service, not a Radarr dashboard. Accessible, fast and beautiful even without animation.

## Visual system
- Default near-black / charcoal OLED-friendly surfaces. Support light and system themes later.
- Artwork-derived ambient OKLCH accents, with contrast constraints; never apply arbitrary bright accents to primary text.
- Geist variable sans and Geist Mono (only distribute fonts where license permits).
- Tailwind v4 design tokens and owned accessible components; semantic HTML first.
- Rounded cards, refined spacing, thin low-contrast borders, restrained translucent surfaces.
- Fallback art gradients, BlurHash/ThumbHash placeholders and strong offline states.
- Image pipeline serves responsive sizes and modern codecs, respects provider caching and credits.

## Layout
- Desktop: collapsible left rail, prominent unified search, personalized feed, contextual detail/action pane, activity drawer.
- Mobile: bottom navigation, touch-sized targets, stacked cards, focus-safe drawers and no essential hover-only controls.
- Media detail: cinematic backdrop, transparent logo when licensed/available, metadata, local availability, Request or Play/Listen CTA.
- Audiobook detail: book cover, narrator and edition prominently visible; show audiobook vs printed edition clearly.
- Admin: quiet dense information architecture for connections, queue, logs and approval.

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

## Initial screens
Onboarding and sign-in, Home/Discover, Search, Media detail, Audiobook editions, My requests, Activity, Library, Admin integrations, Admin approvals, Preferences.
