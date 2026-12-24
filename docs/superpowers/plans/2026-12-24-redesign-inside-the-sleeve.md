# Redesign "Inside the Sleeve"

Built on branch `redesign` on 2026-12-24, cut from `master` at 69c3445. Not merged. The look is
described in `DESIGN.md`, theme files in `README.md`.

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

## Found out about Slint 1.19.1

- Its `ScrollView` already glides on the mouse wheel, and has `scroll-to()`.
- The software renderer source has linear, radial and conic gradients, rounded clips, paths and
  shadows.
- Not tried yet: whether a property of a `global` can be animated, whether an animation can be
  restarted from code by setting its duration to 0 for a moment, and whether the font family
  "Segoe UI Variable Display" is found by name.

## Known and left

- Very small lettering on a cover breaks up for a moment while the cover travels: the renderer draws
  a large picture small without smoothing.
- Lyric lines are clicked, not reached with the keyboard; arrow keys seek.
- Spacing, the player's height and the shadow's shape are not theme settings.

Not checked: pointing with a real mouse, Windows' animation effects off, signing in with a real
account, sound by ear, the "Open folder" and "Edit" buttons.
