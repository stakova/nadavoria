# Nadavoria

A small music player for YouTube Music on Windows. One native program: no browser inside, no
background service, no open port.

- Search songs, videos, albums, artists, playlists, podcasts and episodes; Home and your library
- Queue with shuffle and repeat, tracks that follow each other without a gap, 24/7 live streams
- Synced lyrics, downloads that play offline
- Media keys, the Windows media flyout, a tray icon, keyboard shortcuts
- Optional sign-in for your library and history; audio is always asked for without your account

## What it costs

Release build on Windows 11, measured with `scripts/measure.ps1` on 2026-12-24:

| | Budget | Measured |
|---|---|---|
| Memory after a search | 40 MB | 17.7 MB |
| Memory while playing | 60 MB | 18.6 MB |
| Memory after 5 minutes of a 10-hour mix | 60 MB | 19.8 MB |
| CPU while playing, window hidden | 2 % of one core | 1.0 % |
| Program file | 15 MB | 11.6 MB |
| Start to window | | 156 ms |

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
| Ctrl+F or / | search |
| Esc | back |

Closing the window keeps the music playing in the tray; Quit is in the tray icon's menu. Settings
can change that.

**Signing in** is optional: Settings takes the `Cookie` header copied from a signed-in music.youtube.com
tab in your browser. Whoever has that text has your account, so do not share it. It is kept in
`session.json` as plain text, or in the file `NADA_SESSION` names.

**Where things are.** Settings, queue and session: `%APPDATA%\Nadavoria`. Music:
`%LOCALAPPDATA%\Nadavoria\cache`. A cache folder you
choose in Settings gets a `Nadavoria cache` folder of its own inside. With `NADA_DATA=<folder>` set, everything is in that folder.

**What leaves your computer.** Requests go to YouTube. Opening the lyrics of a song also sends its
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
