---
name: Nadavoria
description: A desktop music player whose whole window takes the colour of the record that plays.
colors:
  background: "#34203c"
  background_end: "#170d1c"
  surface: "#432b4c"
  raised: "#553a5f"
  text: "#f8f0f5"
  dim: "#c9b2cc"
  accent: "#f0b3c4"
  on_accent: "#2b0f1c"
  error: "#ffb3a1"
  shadow: "#0000006b"
typography:
  display:
    fontFamily: "Segoe UI Variable Display"
    fontSize: "54.4px"
    fontWeight: 700
    letterSpacing: "-0.022em"
  headline:
    fontFamily: "Segoe UI Variable Display"
    fontSize: "34px"
    fontWeight: 700
    letterSpacing: "-0.75px"
  title:
    fontFamily: "Segoe UI Variable Display"
    fontSize: "21px"
    fontWeight: 700
    letterSpacing: "-0.75px"
  lyric:
    fontFamily: "Segoe UI Variable Display"
    fontSize: "23.1px"
    fontWeight: 650
    letterSpacing: "-0.2px"
  body:
    fontFamily: "Segoe UI Variable Text"
    fontSize: "14px"
    fontWeight: 400
  body-strong:
    fontFamily: "Segoe UI Variable Text"
    fontSize: "14px"
    fontWeight: 600
  small:
    fontFamily: "Segoe UI Variable Text"
    fontSize: "12px"
    fontWeight: 400
  label:
    fontFamily: "Segoe UI Variable Text"
    fontSize: "11.1px"
    fontWeight: 600
rounded:
  mark: "12px"
  field-multi-line: "14px"
  cover: "16px"
  control: "18px"
  message: "24px"
  player: "24px"
spacing:
  button-gap: "8px"
  player-inset: "12px"
  row-gap: "14px"
  card-gap: "20px"
  margin: "24px"
  page-top: "28px"
  section-gap: "34px"
  split-gap: "48px"
components:
  button-primary:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.on_accent}"
    typography: "{typography.body-strong}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0 18px"
  button-primary-hover:
    backgroundColor: "#f3cbd8"
  button-quiet:
    backgroundColor: "rgba(248, 240, 245, 0.1)"
    textColor: "{colors.text}"
    typography: "{typography.body-strong}"
    rounded: "{rounded.control}"
    height: "36px"
    padding: "0 18px"
  button-quiet-hover:
    backgroundColor: "rgba(248, 240, 245, 0.16)"
  button-quiet-pressed:
    backgroundColor: "rgba(248, 240, 245, 0.2)"
  play-button:
    backgroundColor: "{colors.text}"
    textColor: "{colors.background_end}"
    rounded: "22px"
    size: "44px"
  play-button-hover:
    backgroundColor: "#f5d8e1"
  icon-button:
    textColor: "{colors.text}"
    rounded: "{rounded.control}"
    size: "36px"
  icon-button-hover:
    backgroundColor: "rgba(248, 240, 245, 0.08)"
  icon-button-pressed:
    backgroundColor: "rgba(248, 240, 245, 0.14)"
  chip:
    backgroundColor: "rgba(248, 240, 245, 0.08)"
    textColor: "{colors.text}"
    rounded: "15px"
    height: "30px"
    padding: "0 13px"
  chip-hover:
    backgroundColor: "rgba(248, 240, 245, 0.16)"
  chip-on:
    backgroundColor: "{colors.text}"
    textColor: "{colors.background_end}"
  field:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    typography: "{typography.body}"
    rounded: "21px"
    height: "42px"
    padding: "0 16px"
  rail-item:
    textColor: "{colors.dim}"
    typography: "{typography.label}"
    rounded: "{rounded.mark}"
    height: "52px"
    width: "60px"
  rail-item-on:
    backgroundColor: "rgba(248, 240, 245, 0.1)"
    textColor: "{colors.accent}"
  track-row:
    textColor: "{colors.text}"
    typography: "{typography.body-strong}"
    rounded: "{rounded.mark}"
    height: "58px"
  track-row-hover:
    backgroundColor: "rgba(248, 240, 245, 0.08)"
  card:
    textColor: "{colors.text}"
    typography: "{typography.body-strong}"
    rounded: "{rounded.cover}"
    width: "168px"
  player:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.player}"
    height: "88px"
  message:
    backgroundColor: "{colors.raised}"
    textColor: "{colors.text}"
    rounded: "{rounded.message}"
---

# Design System: Nadavoria

## Overview

**Creative North Star: "Inside the Sleeve"**

You are inside the gatefold sleeve of the record that plays. The whole window, title bar included, is one diagonal ground in the hue of the playing cover, and it glides to the next hue when the track changes. While nothing plays, or a track has no picture, that ground is plum.

The interface lies directly on the ground: pale ink, large rounded covers, big tight titles, and lists without boxes. One solid object floats above it, the player bar along the bottom. Colour comes from the music; the interface itself only adds light and dark steps of the same hue.

This is a native Windows 11 application drawn by Slint's software renderer, so everything here is built from flat fills, a linear gradient in the ground and one in the player, rounded rectangles, opacity, movement and drop shadows. Elements do not scale, rotate or blur. All sizes are logical pixels.

Every value in the frontmatter is the built-in default, not a constant. A user's theme file can replace the ten colours, the three fonts, text and title size, title weight, both radii, row height, card size, sidebar width, the strength of the cover's colour, and the speed of motion. New work reads the `Theme` tokens (`ui/theme.slint`, defaults in `src/theme.rs`) and never repeats a default as a literal.

**Key Characteristics:**
- One ground from the title bar to the bottom edge, coloured by the cover that plays
- Hue and chroma from the music, lightness from the theme
- Covers and titles are the largest things on every page about music
- Lists sit bare on the ground; the player is the one permanent floating surface
- One picture of what plays, which travels between the player and the page
- Slow colour, brief places, quick feedback
- Colours, type, radii and speed are tokens a user may replace

## Colors

A deep plum ground, pale rose ink and a light pink accent, all of which take on the hue of the cover while one plays.

### Primary
- **Sleeve Pink** (`accent`): What is on, and the one main action of a group: the selected rail item, the title of the current track, shuffle and repeat when on, slider fill, primary buttons, a focused field's border, selected text, download state and LIVE.
- **Deep Wine** (`on_accent`): Words on the accent, in primary buttons and selected text.

### Neutral
- **Plum Ground** (`background`): The upper left of the window's gradient, and the Windows title bar.
- **Plum Depth** (`background_end`): The lower right of the gradient. Also the ink on text-coloured fills: the play symbol and the chosen chip.
- **Plum Surface** (`surface`): The player and fields.
- **Raised Plum** (`raised`): Messages, and the place of a cover that has not arrived.
- **Pale Rose Ink** (`text`): Titles, icons, focus rings, the play disc and the chosen chip's fill. In low opacity it also makes every quiet fill: hover 8 %, rail mark and quiet buttons 10 %, pressed icon buttons 14 %, hovered buttons and chips 16 %, slider track 18 %.
- **Dusty Mauve** (`dim`): Artists, albums, times, hints, placeholders, resting rail items, and lyric lines that are not sung now (72 % opacity).
- **Apricot Warning** (`error`): Words that name a problem. It keeps its own hue inside every cover.
- **Sleeve Shadow** (`shadow`): Black at 42 %, under the large cover, the player and messages.

### How the cover colours the window
`src/tone.rs` finds the strongest hue of the cover and a strength from 0 (grey cover) to 1 (colourful). In OKLab, each colour below keeps its lightness and takes that hue, with this chroma times the strength, reduced where the screen cannot show it:

| Token | Chroma |
|---|---|
| `background`, `surface` | 0.095 |
| `raised`, `accent` | 0.1 |
| `background_end` | 0.055 |
| `dim` | 0.045 |
| `on_accent` | 0.04 |

`text`, `error` and `shadow` are not coloured. The `cover_tint` setting (default 1) says how far the colours move; at 0 the theme's own stay. The change glides for 900 ms with a smooth start and end, title bar included.

### Named Rules
**The Held Lightness Rule.** A cover may change hue and chroma, never lightness. With the default theme, `text`, `dim`, `accent` and `error` keep at least 4.5:1 on all four grounds at every hue; `src/tone.rs` tests it.

**The One Hue Rule.** Apart from covers and `error`, everything in the window belongs to one hue at a time. A new surface or state is a token or a transparent step of `text`, not another colour.

**The Sample Is Not the Palette Rule.** Plum is what the window wears while nothing plays. Never judge or draw a screen in plum alone; look at it inside a vivid cover and a grey one, too.

## Typography

**Display Font:** Segoe UI Variable Display (setting `title_font`)
**Body Font:** Segoe UI Variable Text (setting `font`)
**Icon Font:** Segoe Fluent Icons (setting `icon_font`). Where it is missing, as on Windows 10, Segoe MDL2 Assets stands in, then Nadavoria Pixel, which comes with the app.

**Character:** Heavy, tightly set titles against plain, small working text. The defaults are the faces Windows 11 brings along; they are replaceable settings and not a brand commitment.

Sizes derive from `text_size` (14px) and `title_size` (34px), so they follow a theme that changes either. No line height is set: the font's own applies.

### Hierarchy
- **Display** (`title_weight` 700, 0.85 to 1.6 × title size, about 29 to 54px, -0.022em): The name under a large cover, at most two lines. It grows with the cover and shrinks for names longer than 15 and 36 characters.
- **Headline** (700, title size, 34px): The name of a page without a large cover: Home, Library, Queue, Settings.
- **Title** (700, 0.62 × title size, 21px): Shelves on Home and Library. Headings in Settings use 0.56 × (19px).
- **Lyric** (650, 0.68 × title size, 23px): Words to read along from a distance.
- **Body** (400, text size, 14px): Fields, notices, messages and descriptions. The artist under a large cover is 2px larger.
- **Body strong** (600, text size, 14px): Track and card titles, button words.
- **Small** (400, text size less 2px, at least 11px): Artists, albums, times, hints. Chips use it at 600.
- **Label** (600, 0.79 × text size, at least 10px): Names under the rail's icons only.

### Named Rules
**The Two Sizes Rule.** Every size is a multiple of, or a small step from, `text_size` or `title_size`. A literal font size breaks somebody's theme; only icons have fixed ones.

**The Whole Words Rule.** Text that does not fit ends in an ellipsis on one line, or two for display names. Lyrics, hints and messages wrap instead.

## Layout

A rail at the left (76px), the page beside it, and the player bar across the bottom, 12px from the window's edges. The window opens at 1080 × 720 and goes down to 720 × 480.

- **Page:** 24px margin at the sides, 28px at the top. Pages run on behind the upper half of the bar, and end 56px early inside so that their last row can be scrolled clear of it.
- **Split page:** From 820px of page width, Now playing, albums and playlists, and the queue while something plays put a large cover at the left, its name 20px below, and the list or lyrics 48px to the right. The cover's side moves in steps of 40px between 160 and 480px.
- **Narrow page:** Below that the cover is small at the top with its name beside it: 160px for albums and playlists, at most 140px on Now playing. The queue shows a plain list.
- **Track rows:** 58px high, no lines or gaps between them, cover 44px (row height less 14px, at most 64px). The album column shows only in rows wider than 640px.
- **Cards:** 168px wide with 20px between, as many whole ones as fit.
- **Player:** `raised` where the cover lies, fading to `surface` at the edge of the middle part. Three parts: at the left what plays; in the middle the five buttons with the position under them, 40 % of the bar and 300 to 560px wide; at the right lyrics and volume. Below a bar of 1000px the Lyrics button loses its word and the volume slider gets shorter.
- **Rail:** From a `sidebar_width` of 150px names stand beside the icons instead of under them.
- **Settings:** One column of at most 660px, 40px between sections, a hairline above each, and 16px within. A note is one short sentence, and technical names stay out of it. What a setting is stands at the left, what changes it at the right. The account comes first, what few people need (folder, proxy) under Advanced near the end.

### Named Rules
**The Centre Rule.** The play button stays in the middle of the window at every width; what lies beside it gives way.

## Elevation & Depth

Depth is mostly tonal: ground, `surface`, `raised`, each a lighter step of the same hue. Shadows belong only to things that really lie above the page. Rows, cards, buttons, chips and fields cast none. A soft band of `background`, fading out over 96px at the top of the window, joins the ground to the title bar.

### Shadow Vocabulary
- **Large cover** (offset 18px, blur 40px, `shadow`): The travelling picture, and only once it lies on the page; it fades in at the end of the flight.
- **Player** (offset 8px, blur 24px, `shadow` at three quarters of its opacity): Under the bar, always.
- **Message** (offset 8px, blur 24px, `shadow`): Under the message above the player.

### Named Rules
**The One Floating Thing Rule.** The player is the only surface that always floats. Messages float for as long as they last; nothing else gets a container and a shadow.

## Shapes

Rounded throughout, from one radius for controls and one for covers. No separators and no resting outlines: a border appears only as a focus mark.

- **Controls** follow `corner_radius` (18px), limited to half their height, so default buttons and chips are pills. The player takes four thirds of it (24px), so that the cover, 12px inside, runs parallel to its corner; icon buttons are discs.
- **Covers** follow `cover_radius` (16px), limited to 14 % of their width, so a 44px cover has about 6px. The one in the player has 19 % (12px) and loses the difference on the way to the page. Artists' pictures are round.
- **Marks** behind rail items and rows take 12px, or `corner_radius` if that is less.
- **Focus** is a 2px ring in `text`, 3px outside the element with a radius 3px larger. Rows carry the same line on their own edge, and only for the keyboard.

A theme with `corner_radius` 0 gives square buttons, chips and fields, and a square player and play button. New shapes derive from the two radii in the same way.

## Components

Quiet by default and quick to answer: every control reacts within 120 ms, by colour and opacity.

Motion has three speeds, each multiplied by the theme's `motion` (0 stops them): feedback 120 ms, places 260 ms, the window's colour 900 ms. The travelling cover takes 420 ms. When Windows' animation effects are off, things still fade but do not travel. Fades and colour changes are linear; pages and the rail mark move with a fast start and a long soft end.

### Buttons
- **Shape:** Pill (18px radius, 36px high, 18px of room at each side of the words).
- **Primary:** `accent` with `on_accent` words; on hover the fill moves two fifths towards `text`. One per group: Play all, Sign in, Restart now, Retry on a failed page.
- **Quiet:** `text` at 10 %, 16 % hovered, 20 % pressed.
- **Disabled:** 40 % opacity.
- **Icon button:** 36px, no fill at rest; hovered 8 %, pressed 14 %. When on, the symbol turns `accent`. A changed symbol fades over. Disabled 35 %. Every one has a hint.
- **Play button:** The only filled icon button: a 48px disc in `text` with the symbol in `background_end`. On hover it moves two fifths towards `accent`. Its symbol breathes while a track loads.

### Chips
- **Style:** Smaller pills (30px high, small text at 600) in `text` at 8 %, 16 % hovered.
- **State:** The chosen one is filled with `text` and written in `background_end`. A row of chips is always one choice out of several: search filters, cache size, channels.

- **Sides:** Two chips, Up next and Lyrics, above the list or the lyrics of what plays. Both belong to Queue in the rail. Library has Library and History in the same place.
- **Whose music:** All, YouTube and Spotify, under the title of Home and at the right of Library's sides. One setting for both pages.

### Switch
For what is on or off: the name and what it means at the left, a 44 × 24px track at the right with a 16px knob. On, the track is `accent` and the knob `on_accent`; off, `text` at 18 % and `text`. The whole line can be clicked.

### Theme tile
A small window in the theme's own colours: ground, a cover in its `accent`, two lines of its `text`, the player in its `surface`; the name below. The chosen one has a 2px line in `accent` around it. The last tile, a plus, makes a new theme.

### Strip
Home's covers lie in one line that slides sideways, a line's worth at a time, 260 ms. The next cover is cut off by the window's edge, which says that there is more. At the right of the title: More, back, on; the arrows only where not everything fits. Listen again has the account's round picture (40px) and name with its title. A song's cover carries a 36px dark disc with the play symbol, because it plays at once; everything else opens. Lists on Home show five rows and More.

### Heart
In the player, at the right end of the title's room: an outline while the song is not liked, filled and in `accent` once it is. It changes on the press, before YouTube answers, and goes back with a message if YouTube refuses. A plus beside it puts the song in a playlist. In a row the heart shows while the row is pointed at, and always once the song is liked. Where the player has no room for the two, the keys and each song's menu do the same.

### Panel
A choice over the whole window, such as the playlist for a song: `raised`, at most 420 × 540px, in the middle, over black at 56 %. It fades in and rises 24px. The keyboard stays inside; Esc, the cross and a click beside it close it. What went wrong is told inside it, in `error`.

### Hint
Names a symbol, and the key that does the same, once the pointer has rested on it for 450 ms. Small words at 600 in `background_end` on a pill of `text`, 8px above the symbol, or below it at the top of the window. It fades and never travels, and goes when the pointer, the page or the list moves on.

### Cards / Containers
- **Cover card:** Cover, then title and subtitle, straight on the ground without a frame. The words of artists are centred under a round picture. Hovered, the cover rises 4px.
- **Message:** `raised`, 24px radius, above the player with a dismiss button. It fades in and rises 24px. A confirmation (added to the queue) leaves after 3 seconds; a problem stays until it is dismissed.
- **Update card:** `raised`, above the player: the version, what is new, then Later and Update. The news is the text of the newest release up to its part on installing, as plain lines at small size, at most 160px high (200px on a phone), and scrolls beyond that. Without a text, or after an update failed, Windows has a What's new button that opens the release.

### Inputs / Fields
- **Style:** `surface`, 42px high, fully rounded, 16px of room, placeholder in `dim`. The search field has a symbol at the left and, once it holds words, a cross that empties it; it searches 400 ms after the last key, or on Enter. The multi-line field is 92px high with a 14px radius.
- **Focus:** A 2px border in `accent`, without the outer ring.
- **Errors:** A hint below the field, in `error`, takes the place of the normal hint.

### Navigation
The back button, then five icons (18px) with small names below. Resting items are `dim`, hovered `text`, the current one `accent` on a mark of `text` at 10 %. The mark is one piece that slides from item to item. Pages arrive 36px from the side they lie on: up or down by their order in the rail, from the right when one opens a page within another, from the left on the way back.

### Source mark
Says where a song, card or page is from: YouTube's or Spotify's sign, drawn by `src/ui/marks.rs` for the exact size and coloured like the words beside it. Never in the brand's own colour (One Hue Rule). It stands before the artist, as large as the small text, and has a name for screen readers.

### Track Row
Cover, title over artist, album, time. No separators, no numbers. One click anywhere on it plays; a second quick click changes nothing. Pointing at a row or focusing it lays `text` at 8 % behind it, 10px wider than the row at both sides, and swaps the time for the menu button; pointing also shows play on the cover, or pause when the pointer is on the cover of what plays. The current track's title is `accent`, and its cover keeps the speaker symbol (or play, when paused) on it, because accent and `dim` are too close to tell apart by colour alone.

### Slider
A 4px line, `text` at 18 %, filled with `accent`. Pointed at, it grows to 6px and shows a 12px knob in `text`. It glides on jumps only, not with the running song.

### Equalizer
Six upright sliders on a pane of `text` at 6 %, and one soft `accent` line through their points, over `accent` at 16 % down to 0 dB. A band has its value above it, a plain word below (Deep, Bass, Body, Voice, Detail, Air) and its frequency in `dim`. 7px is 1 dB. Only the point can be dragged, so that a swipe beside it scrolls the page. Under it the presets: each a tile with the line of its sound over its name, the chosen one in a frame of `accent`. On a preset the points glide there (`travel`). On the phone there is no pane, for the group is one.

### The Travelling Cover (signature)
The picture of what plays exists once and belongs to the window. It lies in the player at 64px, or large on Now playing and the split queue, and flies between the two; the player's words close the gap it leaves. The title and artist beside it appear only as it lands. It opens Now playing, and closes it again; in the player it shows an arrow up when pointed at.

### The Lights of a Month
The monthly recap (Afterglow) fills the window with moving pictures under an evening sky, one card at a time. Every play is a light, and the same lights go from picture to picture: a sun over the sea, the hours of the day as towers, a ribbon for each genre, a corona around the artist, the tiles of the album, a flight into one light that opens as the song, and the whole month as a disc. It is a place of its own, so it stays dark and keeps its colours whatever the theme is; only a pixel-art theme changes it, into large pixels and its own font.

- **Words:** one name as large as it fits, in Sofia Sans Extra Condensed at weight 900, its lines set to 0.74, white going over into a tint of the sky; it is uncovered by a light that runs along it. The rest is Sofia Sans at 17 to 27px in full white, never dimmed. A sentence above, one or two below, and at most five lines with their values to the right. They say only what was counted. Both fonts are for this alone, and their `OFL.txt` lies beside them in `assets/sofia`.
- **Colour:** each card has a sky of four colours, from deep above to warm at the horizon. A card with a cover takes them from it, where it has a colour. Lights keep away from words and buttons.
- **Moving:** a card stays for 8 to 14 seconds. The pause button, Space and a finger that rests on it stop it, and its music with it; arrows, a tap on either third and a swipe turn it. With `motion` 0 the pictures stand still and nothing goes on by itself. The last one comes to rest within a minute.
- **The window:** on Windows the picture reaches up to the window's edge. The title bar goes while the recap is open (`shell::bare`), and its three buttons lie on the sky in white. Moving, snapping and resizing stay Windows' own.
- **Weight:** the crate `lights` paints on the processor, on a thread that sleeps whenever nothing moves. What is soft is painted at an eighth of the size, each light is a mark that was drawn once, and no more than 75 pictures a second are made, always a whole number of the screen's own to each. What lies beneath the recap is not drawn (`Recap.covers`). Measure with a release build before adding anything to it.
- **Music:** each card is heard with a song that it is about, from its strongest part on, and the songs go over into each other as the cards turn, never in the middle of one (`src/player/score.rs`, `blend::Part`). The user's own music fades out for it and comes back after it; none of it is in the queue or the history. What is heard stands small in the lower corner. The speaker button and M turn it off, for the next time too.
- **The picture:** every card can be saved, with the arrow above or S, as 1080 × 1920 (`src/ui/poster.rs`): the logo and "Nadavoria" stand at its foot, across from the month. The last one has the sun of the first card.
- **The way there:** Afterglow has its own place in the sidebar and in the phone's tabs, with a setting sun as its sign. On Home the month lies on top as a card in the colours of that evening; one click opens it. In the first week it is still the month before.
- **Before it is opened** a month is a small record, on which each turn is a day and each light a play (`src/ui/glow.rs`).

### Pixel art
Themes with `pixel_art` keep every place and every word, and change the material. `scene` names the stage they are played on: `forest` (Firefly Hollow), which comes with the app, or the id of an installed theme, such as `train` (Last Train) or `wayang` (Wayang). A stage is a `Stage` in `src/ui/pixel.rs`. `assets/pixel/draw.py` draws the forest, the font Nadavoria Pixel and the app's icons at the places of Segoe Fluent Icons; the scripts of the other two are in `nadavoria-themes`, and their pictures come in the `.theme` file. A new one needs no change to the app.

- **Scene:** a picture in 16 quiet colours on a grid of 320 × 180, scaled by whole numbers and standing on the lower edge. Wayang's is twice as fine, like the weave of cloth. Words lie over it: with light words nothing large in it is lighter than `dim` allows, with dark words nothing darker, 4.5:1.
- **Passing:** what goes by in front of the scene, one pixel to the left each second; the city of Last Train.
- **Walker:** stands where the song is, with its front: two poses a second while it plays, a third while it does not. A sprout, a train, a puppet. A **goal** may wait at the end of the line: a station, a gunungan.
- **Verge:** what lies on the player's upper edge: grass, a track, a carved border. The player is 104 px high.
- **Knob:** the point of an equalizer's band, 12 × 12 beside the goal in the sprites: fireflies in a jar, a signal, the lamp of the puppeteer. The line of a preset becomes six blocks.
- **Lights:** single pixels in `accent` that go on and off.

Walker, passing and lights follow the position that is told anyway; no timer runs for them. Panels, the main button, chips and the cover get an `Edge`: 2 px of dark line without its corners, light from above, shade below. Buttons are solid. No blur, no shadows, no colour from covers.

### Drawn scenes
Themes without `pixel_art` whose `scene` is the id of an installed theme are drawn: by that theme's `draw.js` in `nadavoria-themes`, recorded there by `tools/record.py`, and painted by `src/ui/scene.rs` at the window's own size. A heavy one (Batik Tulis, Papercut, Blueprint, Night Atlas, Terrarium) has a picture that changes with the song and is complete at its end; what is recorded are the few points between which each shape goes evenly.

- **Place:** a column at the right, at most 45 % of what the sidebar leaves; the words keep to the left of it. Under 380 px the column goes, and only the ground stays.
- **Ground:** under words it stays within a breath of `background`, at every step. A test holds it there.
- **Size:** the picture lies in a box of 670 x 604 and goes on above and below it, so that no window shows an end.
- **Line and player:** the progress line is a small picture in the scene's material, and the player has an ornament from its two ends. Both are quiet; the times and buttons are the app's own. A band of the equalizer is drawn in the same material.
- **Pace:** it changes with the position only, evenly and never in steps, and nothing moves while the song is paused, the window is minimised or motion is reduced (then it goes on in few steps). While it plays, a clock brings it on 15 times a second, 20 while something travels fast. Between two visible changes nothing is done. Large areas must change slowly: what does is painted once in four seconds and faded over, and only few and small shapes may travel, since they are painted each time. All of it stays under 10 % of one core.
- **Colour:** the scene's colours are its own. The mist and the cover's colours stay away; the floating lyrics keep their usual look, in the theme's colours.

### Light themes
A light theme is drawn in the same way, but has no picture beside the page, and nothing in it moves but the progress line. Its style lies in five drawings. One unit is a logical pixel, and nothing is stretched, but for the middle of a wide floating window.

- **Ground** (3840 × 2160): behind the page, its lower right corner in the window's. Above the player each colour channel stays less than 40 of 255 away from `background`; the strip behind and beside the player may be rich.
- **Panel** (2600 × 112): the player's material, with an ornament that rises up to 24 over its upper edge. The left half is shown from the left end, the right half from the right end. It keeps clear of the cover, the words, the times and the buttons, at 720 wide too, and nothing in it may look cut where the halves meet.
- **Float** (1200 × 600): the floating lyrics, on the window's lower edge, in halves like the panel. All but the outer 12 px keeps 4.5:1 to `text` and `dim`, and what lies behind words is soft and has no lines. What stands at the sides goes on upwards to about y = -3400, for the window can be pulled to any height.
- **Float in a wide window:** from 1292 units on, the piece from 456 to 532 units from either end is repeated to and fro up to the middle, every other time mirrored, and up to a sixth wider or narrower. So no letters or digits there, and nothing that has a direction.
- **Bar:** the progress line, a small picture in the theme's material. It alone follows the song.
- **Fader** (44 × 192, optional): a band of the equalizer in the same material, filled from its middle to its point. Without it the band is the app's own.
- **Limits:** the painter guesses how long bar, fader, panel and float take, and refuses a theme over 20, 20, 160 and 350 ms at their own size, for the window waits for them; ground and scene may take 20 s. A shape has at most 100,000 points, a drawing at most 20,000 dashes, a gradient at most 16 colours. `nadavoria --check-theme <file>` tells what breaks the rules of contrast and loudness, and refuses a file over the limits.
- **Cost:** at most 1 percentage point of one core more than the built-in look.

### Lyrics
Opened by the Lyrics button in the player: a labelled pill, or its microphone alone where the player is narrow; filled with `text` while the lyrics are open. The sung line is `text`, 1.1 times as large, and a little above the middle. The others are `text` at 50 % down to 28 % by their distance, and softly blurred. The renderer has no blur: five faint copies of the words, 1 to 2px from the middle, give the same picture. Pointing at a line clears it, scrolling clears all for 4 seconds, a click goes there. Lines move up like a wave, the lower ones later, and fade out at the top. One clock moves them all, 40 times a second and only while something is on its way; `animate` would repaint at the rate of the screen. In breaks of 3 seconds or more three dots fill up. Every line breaks where its larger self does, so nothing jumps when it grows. Lyrics without times are a plain text. Those with times have −, Timing and + at the right of the chips: a tenth of a second earlier or later, for this song, and on while held. Set, the word becomes the amount in `accent`, and a click puts it back. Japanese lyrics have a Romaji chip left of that. On, each line has its reading under it in the interface font, half as large but never below `small`, as strong and as soft as the line; in lyrics without times it is `dim`.

### Floating Lyrics
A window of its own over everything else, from 320 × 56px, on `surface` running into `background`. The sung line is `text`, those around it `dim` at 55 %; the words follow the window's width, the number of lines its height. A line too long for the width shrinks to 75 %, and beyond that breaks into two of about the same length; never a word alone where it can be helped. In the low window, words that still do not fit become smaller until they do; nothing is cut. Below 104px the window belongs to the sung line, centred; while the pointer is on it the title, the artist and the buttons take its place, 120 ms. A new line rises by its own height and fades in, 260 ms. With Romaji on, it shows the reading in place of the Japanese line. It never takes the keyboard. All of it moves the window, 8px at the edges resize it.

### Mist
Behind the lyrics lie the cover's colours, mixed until no shape is left, each as light as the window's ground there. It is painted once for a cover and a window size, and stands still.

### Waiting and Empty
Loading track rows are ghosts in `text` at 12 % and 8 %, fading down the page and breathing slowly. Covers fade in over `raised` with a faint note symbol; a changed cover cross-fades. Empty and failed pages have one `dim` sentence, and Retry where trying again can help, or Find music where there is nothing yet.

## The Phone

Everything above is the Windows window. The phone's interface (`ui/phone/`) has the same colours, radii, durations and
words, and these rules of its own.

### Sizes

- Body text 15px, page titles 28px, rows 64px, cards from 148px (`src/ui/phone.rs`). Fonts that only Windows has and
  pixel art stay out; symbols are the phone's own (`Glyph` in `icons.slint`), not a system font.
- What a finger presses is at least 48px each way, also where it looks smaller: a filter is 36px to see and 48px to hit.
- Pages keep 16px at the sides. The status bar and the gesture area stay free.
- Four tabs, 64px high: Home, Search, Library, Settings. Above them the mini player, 64px, once something is in the
  player. The on-screen keyboard hides the tabs. On a wide screen tabs and cards of messages stop at 560px.
- Home begins with a card that leads to "Listen with friends", also before anything plays. In a room it is tinted with
  `accent` and says who is there.
- On its side, the player puts the cover left of the controls, and the head of an album or playlist stands beside its
  buttons.

### Gestures

Everything a gesture does, a button does too, but for moving a sheet.

- **Mini player:** sideways is next or previous; up or a tap opens the player.
- **Player:** down closes it (not from the progress line); sideways on the cover is next or previous. The progress line
  seeks when the finger lifts.
- **A song in a list:** tap plays, a swipe to the right queues it, holding it (or ⋮) opens its menu.
- **A strip of cards:** sideways slides it and comes to rest on a card. A held song card opens the song's menu.
- **Sheets** come from below; a drag down on their top, a tap beside them or back closes them.
- **Lyrics:** a finger scrolls them and after 4s they follow the song again; a tap on a timed line goes there; a drag
  down on the top row closes them.
- A sideways swipe that starts within 24px of the screen's side is Android's back, not ours. A finger that goes up or
  down never turns into a sideways swipe.
- Hover does not exist: what is pressed shows it.

### What may move

Nothing moves, blinks or repaints while nothing happens, for every frame is drawn by the processor and costs battery.

- The player, lyrics and sheets travel up and down and follow the finger; a new page comes in softly.
- Only what loads pulses: the rows to come, and play while a song buffers.
- The progress lines move with the song, and timed lyrics glide when the line changes.
- With Android's animations off (`Theme.still`) things do not travel.
- No gradients or shadows on what scrolls. Lyrics are not blurred.

## Do's and Don'ts

### Do:
- **Do** take every colour, font, radius and duration from the `Theme` tokens, and check new work with a user theme: a light one, square corners, and a wide sidebar.
- **Do** make quiet fills from `text` with 8 to 20 % opacity, so that they work on every ground and in light themes.
- **Do** keep feedback at the `quick` duration, places at `place`, and let distance use `travel`, which is 0 when Windows' animation effects are off.
- **Do** give everything that can be clicked a keyboard focus with the 2px ring, Enter, and a name for screen readers.
- **Do** ask for a picture at the size it is drawn, and in fixed steps where that size changes.

### Don't:
- **Don't** put boxes, cards or separators around lists, or shadows under anything that lies on the page.
- **Don't** show a second copy of the playing picture in the player while the large one is open.
- **Don't** add a colour that ignores the cover; `error` is the one exception.
- **Don't** change the lightness of a colour to suit a cover.
- **Don't** design an effect that needs scaling, rotation or blur; the renderer has none (the lyrics' softness is made of copies, and only pays there). Use position, size, opacity and colour.
- **Don't** let anything move that does not answer the user, the music or a wait.
