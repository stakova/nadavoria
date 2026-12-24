# Nadavoria

A small music player for YouTube Music on Windows. One native program: no browser inside, no
background service, no open port.

- One click plays; search answers while you type
- Search songs, videos, albums, artists, playlists, podcasts and episodes; Home and your library
- Queue with shuffle and repeat, tracks that follow each other without a gap, 24/7 live streams
- A lyrics button in the player (or L): the sung line stands out, the others are softly blurred until you point at them
- Downloads that play offline
- Media keys, the Windows media flyout, a tray icon, keyboard shortcuts (listed in Settings)
- The window takes on the colour of the cover that plays, and its look can be changed with a theme file
- Optional sign-in for Listen again, your playlists, library and history; audio is always asked for without your account

## What it costs

Release build on Windows 11, measured with `scripts/measure.ps1` on 2026-12-24:

| | Budget | Measured |
|---|---|---|
| Memory after a search | 40 MB | 21.8 MB |
| Memory while playing | 60 MB | 24.4 MB |
| CPU while playing, window hidden | 2 % of one core | 0.7 % |
| CPU while playing, lyrics in view | | 4 to 5 % |
| Program file | 15 MB | 12.5 MB |
| Start to window | | 77 ms |

Memory is the private working set, the figure Task Manager shows. All of it is one process.

## Build and install

Needs Rust (the version in `rust-toolchain.toml` installs itself through rustup), the Visual Studio
C++ build tools, and `cmake` on the PATH.

```powershell
cargo build --release
powershell -ExecutionPolicy Bypass -File scripts\install.ps1
```

This copies the program to `%LOCALAPPDATA%\Programs\Nadavoria` and adds a Start menu shortcut.
`install.ps1 -Uninstall` removes both and keeps your data. `target\release\nadavoria.exe` also runs
on its own from any folder.

[yt-dlp](https://github.com/yt-dlp/yt-dlp) on the PATH is optional. It is asked for tracks that
YouTube's player API refuses; keep it up to date, an old one finds less.

## Use

| Key | |
|---|---|
| Space | play or pause |
| ← → | 5 seconds back or forward |
| Ctrl+← Ctrl+→ | previous or next track |
| ↑ ↓ | volume |
| S, R | shuffle, repeat |
| F | floating lyrics |
| Ctrl+F or / | search |
| Esc | back |

Closing the window keeps the music playing in the tray; Quit is in the tray icon's menu. Settings
can change that.

**Lyrics timing.** The times come from LRCLIB, where volunteers write them, or from YouTube's captions,
so some are off. − and + above the lyrics move them a tenth of a second earlier or later, and go on while held. It is
remembered for each song; a click on the number puts it back.

**Floating lyrics.** F, the button beside Lyrics, or the tray icon's menu opens a small window over
everything else with the lyrics and the player's buttons. Drag it to move it and its edges to resize
it; wider makes the words larger, higher shows more lines. At its lowest it shows the sung line alone, and
the song and the buttons when you point at it. It remembers its place, and clicks on it
leave the keyboard with the game. A game in exclusive full screen covers it: set the game to
borderless or windowed.

**Pixel art.** Settings → Theme → Firefly Hollow turns the app into a small game: a forest at night, its
own pixel letters and icons, and a sprout that walks along the song while it plays and sleeps while it
does not. The floating lyrics get it, too. Nothing moves on its own, so it costs next to nothing.

**Your own look.** Settings → Theme → New theme writes a file with every setting below and opens it in
Notepad. Save it, and the window changes at once; what the file gets wrong is named in Settings. A
theme may also say only what it changes, such as `{"accent": "#ffb454", "corner_radius": 4}`. Themes
are the `.json` files in `%APPDATA%\Nadavoria\themes`: to use somebody else's, put it there.

| Setting | |
|---|---|
| `background`, `background_end` | the ground, from the top left to the bottom right |
| `surface`, `raised` | the player and fields, messages and missing covers |
| `text`, `dim`, `accent`, `on_accent`, `error` | words, quieter words, what is on, words on it, problems |
| `shadow` | under covers, the player and messages; `#00000000` for none |
| `cover_tint` | how much of the cover's colour the window takes on, 0 to 1; 0 keeps the colours above |
| `font`, `title_font`, `icon_font` | names of installed fonts; the last one needs the symbols of Segoe Fluent Icons |
| `text_size`, `title_size`, `title_weight` | |
| `corner_radius`, `cover_radius` | 0 for square corners |
| `row_height`, `card_size`, `sidebar_width` | from a `sidebar_width` of 150, names stand beside the icons |
| `lyrics_blur` | how soft the lyrics are that are not sung now, 0 to 2; 0 keeps them sharp |
| `pixel_art` | `true` for the forest, blocky edges and the sprout, in your colours; its letters and icons are the font `Nadavoria Pixel` |
| `motion` | 0 stops all movement, 2 takes twice as long |

Colours are written `#rgb`, `#rrggbb` or `#rrggbbaa`. With Windows' animation effects off, things fade
but do not travel.

**Signing in** is optional: Settings → Sign in opens Google's own page in a small window, which closes
once you are in. Nadavoria does not see your password; it keeps the cookies YouTube Music hands out, in
`session.json` as plain text, or in the file `NADA_SESSION` names. Whoever has that file has your
account, so do not share it. The window is Microsoft's WebView2, which is part of Windows 11; it runs
only while you sign in, and what it stored is deleted. Where it does not work, Settings also takes the
`Cookie` header of a browser that is signed in.

**Where things are.** Settings, queue and session: `%APPDATA%\Nadavoria`. Music:
`%LOCALAPPDATA%\Nadavoria\cache`. A cache folder you
choose in Settings gets a `Nadavoria cache` folder of its own inside. With `NADA_DATA=<folder>` set, everything is in that folder.

**What leaves your computer.** Requests go to YouTube. The sign-in window opens
Google's pages. Opening the lyrics of a song also sends its
title, artist, album and length to [lrclib.net](https://lrclib.net). Nothing else is contacted.

## Develop

```bash
cargo test                                      # offline
cargo clippy --all-targets -- -D warnings
NADAVORIA_LIVE=1 cargo test --test live         # against YouTube
cargo run --release -- --selftest               # when something breaks: which client answers, and how
powershell -NoProfile -File scripts/measure.ps1 # memory, CPU, size
```

`CLAUDE.md` has the rules, `IMPLEMENTATION_SPEC.md` how YouTube is spoken to, and
`docs/superpowers/plans/` the plan the app was built from. `core/` is the Python prototype it was
ported from, kept as a reference; `python core/server.py 8760` still runs it.

## Licences of what is used

- [Slint](https://slint.dev), under its Royalty-free License 2.0
- [Symphonia](https://github.com/pdeljanov/Symphonia), MPL-2.0
- libopus, BSD-3-Clause

The other libraries have permissive licences (MIT, Apache-2.0, BSD and the like). Not affiliated with YouTube or
Google.
