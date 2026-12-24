# Redesign "Inside the Sleeve": where it stands

Paused on 2026-12-24. Branch `redesign`, cut from `master` at 69c3445. Not merged.

To continue, ask Claude: "Continue docs/superpowers/plans/2026-12-24-redesign-inside-the-sleeve.md".

## What was asked for

- Clean, minimal, and amazing; smooth transitions in every part of the app.
- Dark appearance stays the default.
- Every style can be changed, so that any user can bring their own style and apply it.
- Memory while playing stays at or under 60 MB (18.6 MB before the redesign). CPU may rise only
  while something moves.
- Used equally as background music while working and for sitting down to listen.
- Accent colour, app icon and sidebar were offered as things to keep and were not chosen.

## What was chosen

"Inside the Sleeve", kept through one re-roll and then picked on the decision page. The whole
window takes the colour of the cover that plays, and glides to the next one.

- Direction contract: `.impeccable/surfaces/ui-app-slint.md`
- The sketch that was picked, which the build should match:
  `.impeccable/mocks/decision/model-pick.html` (git-ignored, on this computer only)
- Product facts: `PRODUCT.md`

## Done

- `src/theme.rs`, with 5 tests, committed in 7970ec4: reads, checks, lists and creates theme files.
  A mistake is named and the rest of the file still counts. The module is not connected to anything
  yet.
- At that commit clippy was clean and the 5 theme tests passed. The whole suite last ran on
  `master` (170 offline tests and 4 more, all passing), not since `theme.rs` was added.

**The app itself still looks exactly as before. No `.slint` file has been changed.**

## Design worked out, not built or tried

### Colours

`theme.rs` still holds green defaults from a direction that was not chosen. Replace them with:

| Key | Value | | Key | Value |
|---|---|---|---|---|
| background | #34203c | | text | #f8f0f5 |
| background_end (new key) | #170d1c | | dim | #c9b2cc |
| surface | #432b4c | | accent | #f0b3c4 |
| raised | #553a5f | | on_accent | #2b0f1c |
| line | #664a70 | | error | #ffb3a1 |

- `cover_tint` becomes 1.0 by default. 0 keeps a theme's own colours.
- The cover's tone: average OKLab colour of its strongest hue, found when the cover is decoded in
  `src/ui/images.rs`. A grey cover gives a nearly neutral window.
- Tinting keeps the lightness of each theme colour and changes only hue and chroma; text and
  on_accent stay as they are. So contrast stays about what the theme's author made it. Test over all
  hues: dim and text on background, surface and raised at 4.5:1 or better.
- Plum shows while nothing plays.
- The title bar follows too: `DwmSetWindowAttribute` with `DWMWA_CAPTION_COLOR` (35).

### Layout

- Left: a rail 76 px wide, each icon with its name in small text under it. From 150 px
  (`sidebar_width`) names stand beside the icons. The mark of the current page glides between them.
- Album, playlist, artist and Queue pages from about 820 px of content width: large cover with title
  and buttons on the left, the list on the right. Narrower: as today, one column.
  `Backend.resized` then also has to tell Rust whether the page is split, because `Layout::new` in
  `src/ui/views.rs` decides whether there is a header row.
- Now playing: the same large place for the cover, lyrics on the right.
- Player: one opaque pill with margins along the bottom, play button in its centre.
- Row and card heights are constants in `views.rs` and repeated in `ui/tracklist.slint`; both must
  come from the theme (`row_height`, `card_size`).

### Motion

120 ms for feedback, 260 ms for places, 900 ms for the window's colour; all times `motion` from the
theme.

- **The signature:** one cover travels between the pill and the large place on Now playing and Queue.
  One element at the root, never two copies; the bar's title closes the gap.
- Pages slide in a little from the side they lie on: up or down between rail pages, sideways going
  deeper or back. Entrance only, so that nothing waits.
- Covers fade in when they arrive; a changed cover and title cross-fade; play and pause cross-fade.
- Lyrics glide to the active line, but not while the user scrolls.
- Placeholder rows that pulse instead of "Loading…"; messages slide in and out; hover and focus fade.
- The seek bar glides only on jumps. Animating every position update would keep the CPU busy.
- When Windows' "Animation effects" is off: no movement, short fades only.

### Themes in the app

- Files in `themes` in the app's data folder (`%APPDATA%\Nadavoria\themes`), the chosen name in
  `Settings`.
- Settings gets an Appearance part: pick a theme, make a new one, edit it (Notepad), open the folder,
  and see what in the file is wrong. Saving the file shows the change at once (look at the file's
  time once a second, only for a user's theme and while the window shows).
- README explains the format.

## Found out about Slint 1.19.1

- Its `ScrollView` already glides on the mouse wheel, and has `scroll-to()`.
- The software renderer source has linear, radial and conic gradients, rounded clips, paths and
  shadows.
- Not tried yet: whether a property of a `global` can be animated, whether an animation can be
  restarted from code by setting its duration to 0 for a moment, and whether the font family
  "Segoe UI Variable Display" is found by name.

## Left to do

1. Connect themes: new defaults, cover tone and tint with tests, the Slint `Theme` global, settings.
2. Rebuild controls, rail, pill and pages.
3. Transitions.
4. Look at every page at 720 x 480, 1000 x 680 and a large window: hover, focus, loading, empty, error,
   long titles, keyboard. The scripts used to drive and photograph the window were deleted with the
   first plan's scratch folder and have to be written again.
5. `cargo test`, clippy, the live suite, `scripts/measure.ps1` (memory, CPU, size), README figures.
6. Impeccable's finish review by a fresh reviewer, then its documenter for `DESIGN.md`. The contract
   counts the build as unfinished without both.
