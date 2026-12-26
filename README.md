<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/svg/nadavoria-horizontal-pink.svg">
  <img src="assets/logo/svg/nadavoria-horizontal-plum.svg" alt="Nadavoria" height="96">
</picture>

**A small, native YouTube Music player for Windows.**

One 14.1 MB program with no browser inside, no background service and no open port.

<a href="https://github.com/stakova/nadavoria/releases/latest/download/nadavoria-setup.exe"><img src="docs/buttons/installer.svg" alt="Download the installer for Windows" width="280"></a>
&nbsp;
<a href="https://github.com/stakova/nadavoria/releases/latest/download/nadavoria.exe"><img src="docs/buttons/portable.svg" alt="Download the portable version for Windows" width="280"></a>

<sub>Always the newest version, for 64-bit Windows 11. Not sure which? Take the installer. ·
[What's new](https://github.com/stakova/nadavoria/releases/latest)</sub>

![Windows 11 x64](https://img.shields.io/badge/Windows%2011-x64-34203C)
![Rust 1.100.1](https://img.shields.io/badge/Rust-1.100.1-34203C?logo=rust)
[![Licence: GPL-3.0](https://img.shields.io/badge/Licence-GPL--3.0-34203C)](LICENSE)
[![UI: Slint](https://img.shields.io/badge/UI-Slint-34203C)](https://slint.dev)

[Features](#features) ·
[Install](#install) ·
[Themes](#themes) ·
[Shortcuts](#keyboard-shortcuts) ·
[Privacy](#privacy) ·
[Code signing policy](#code-signing-policy) ·
[Build](#build-from-source) ·
[Contributing](CONTRIBUTING.md)

<img src="docs/screenshots/home.png" alt="The Home page, with the window in the colour of the cover that plays" width="820">

</div>

## Features

- **Search and browse** songs, videos, albums, artists, playlists, podcasts and episodes. Results come as you type.
- **Playback** without gaps between tracks, with a queue, shuffle, repeat and 24/7 live streams.
- **Timed lyrics** that follow the song, in the player or in a small window that floats over other programs.
- **Downloads** that play offline.
- **Windows integration**: media keys, the media flyout, a tray icon, and control by keyboard throughout.
- **Discord Rich Presence**, if you switch it on: your profile shows the song, artist, album, cover and progress,
  with the Nadavoria logo and a "Get Nadavoria" button that leads here.
- **Updates itself** when you say so: it tells you when a new version is out, and one click puts it in place.
- **A window in the colour of the cover** that plays, and theme files to change everything about the look.
- **Endless play and radio:** when your queue ends, similar songs follow. **Start radio** in a song's menu plays songs
  like it. You can switch endless play off in Settings.
- **Likes and playlists:** press the heart of a song, or the plus in the player to put it in a playlist. Each song's menu does
  the same. This needs a sign-in.
- **Optional sign-in** for Listen again, your playlists, library and history. Everything else works without an account.

<table>
  <tr>
    <td><img src="docs/screenshots/queue.png" alt="Now playing, with the queue beside the cover"></td>
    <td><img src="docs/screenshots/batik.png" alt="The queue in the Batik Tulis theme, beside a cloth that is dyed as the song plays"></td>
  </tr>
  <tr>
    <td align="center">Now playing and the queue</td>
    <td align="center">Batik Tulis, one of the <a href="#themes">themes</a></td>
  </tr>
</table>

## Install

| | [Installer](https://github.com/stakova/nadavoria/releases/latest/download/nadavoria-setup.exe) | [Portable](https://github.com/stakova/nadavoria/releases/latest/download/nadavoria.exe) |
|---|---|---|
| File | `nadavoria-setup.exe` | `nadavoria.exe` |
| To start | Run it and follow the steps | Put it in any folder and run it |
| In Windows search and the Start menu | Yes | No |
| Administrator rights | Not needed | Not needed |
| Updates itself | Yes | Yes |

Both keep your settings in `%APPDATA%\Nadavoria`, so you can change from one to the other.

> [!NOTE]
> The files are [not signed yet](#code-signing-policy), so Windows SmartScreen may warn you the first time.
> To go on, choose **More info**, then **Run anyway**. Each release lists the SHA-256 of both files; compare it with
> `Get-FileHash nadavoria-setup.exe` in PowerShell.

<details>
<summary>Requirements, updating and removing</summary>

**Requirements:** 64-bit Windows 11. Windows 10 is untested.

**Folders:** The setup asks where to install; any folder of your own will do. Music has its own folder under
**Settings → Advanced**.

[yt-dlp](https://github.com/yt-dlp/yt-dlp) helps with tracks that YouTube's player API refuses. The setup, or
else the app itself, downloads it (about 24 MB) from its GitHub releases and puts it beside `nadavoria.exe`. The app looks
for a newer one every week. If you have yt-dlp on the `PATH`, that one is used and nothing is downloaded; keep it up to date.

**Updating:** From version 0.1.5 on, Nadavoria offers updates itself. You can also look for one under
**Settings → About**. To update by hand, quit Nadavoria from its tray icon and run the new setup, or replace the file.

**Removing:** Quit Nadavoria from the tray and uninstall it in Windows' Settings, or delete `nadavoria.exe` and
`nadavoria-yt-dlp.exe`. Your music, settings and sign-in stay until you delete the folders under [Files](#files).

</details>

## Themes

Choose one in **Settings → Theme**. Two looks come with the app: **Nadavoria**, in the colour of the cover, and
**Firefly Hollow**, a pixel-art forest at night with a sprout that goes along with the song.

Twelve more are under **More themes** on the same page, each with a picture, its size, and whether it is light or heavy.
**Get** downloads one and puts it on; **Remove** deletes it. They come from
[nadavoria-themes](https://github.com/stakova/nadavoria-themes), where you can see them all.

**Light** themes:

- **Batik Tulis Light, Papercut Light, Blueprint Light, Night Atlas Light, Terrarium Light:** the player, the page and the
  floating lyrics in the style of the heavy theme. Nothing moves but the progress line.
- **Last Train:** a pixel-art night journey along a bay. The city goes by while the train runs to the next station.
- **Wayang:** a Javanese shadow play on lamp-lit cloth, with a puppet on its way to the gunungan.

In the **heavy** ones, a picture beside your music grows with the song, and is finished when the song is:

- **Batik Tulis:** a cloth is waxed, then dyed indigo and brown.
- **Papercut:** a bay of layered paper goes from morning to a night of hanging stars.
- **Blueprint:** a gramophone is drafted line by line, down to its title block.
- **Night Atlas:** stars join into constellations, and these into engraved figures.
- **Terrarium:** ferns unroll in a jar.

If you update from 0.1.5 or older with one of these on, Nadavoria fetches it by itself. Without a network you see the
default look, and it tries again at the next start.

The heavy ones need a window at least 930 pixels wide at 100 % scaling; a smaller one leaves the picture out.

<table>
  <tr>
    <td><img src="docs/screenshots/batik.png" alt="Batik Tulis: a cloth half dyed in indigo and brown"></td>
    <td><img src="docs/screenshots/papercut.png" alt="Papercut: a bay of layered paper at dusk"></td>
  </tr>
  <tr>
    <td align="center">Batik Tulis</td>
    <td align="center">Papercut</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/blueprint.png" alt="Blueprint: a gramophone, nearly drafted"></td>
    <td><img src="docs/screenshots/night-atlas.png" alt="Night Atlas: a star chart with engraved figures"></td>
  </tr>
  <tr>
    <td align="center">Blueprint</td>
    <td align="center">Night Atlas</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/terrarium.png" alt="Terrarium: ferns in a jar"></td>
    <td><img src="docs/screenshots/pixel.png" alt="Firefly Hollow: a pixel-art forest at night"></td>
  </tr>
  <tr>
    <td align="center">Terrarium</td>
    <td align="center">Firefly Hollow</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/last-train.png" alt="Last Train: a train on its way through a pixel-art city"></td>
    <td><img src="docs/screenshots/wayang.png" alt="Wayang: shadow puppets on lamp-lit cloth"></td>
  </tr>
  <tr>
    <td align="center">Last Train</td>
    <td align="center">Wayang</td>
  </tr>
</table>

<details>
<summary>Make your own theme</summary>

**New theme** writes a file with every setting and opens it in Notepad; the window
changes as soon as you save. A theme can also hold only what it changes:

```json
{ "accent": "#ffb454", "corner_radius": 4 }
```

Themes are `.json` files in `%APPDATA%\Nadavoria\themes`. To use somebody else's, put it there. Themes from
**More themes** are `.theme` files in the folder `installed` beside them.

**All settings:**

| Setting | What it changes |
|---|---|
| `background`, `background_end` | The ground, from the top left to the bottom right |
| `surface`, `raised` | The player and fields; messages and missing covers |
| `text`, `dim`, `accent`, `on_accent`, `error` | Words, quieter words, what is on, words on it, problems |
| `shadow` | Under covers, the player and messages; `#00000000` for none |
| `cover_tint` | How much of the cover's colour the window takes on, 0 to 1 |
| `font`, `title_font`, `icon_font` | Names of installed fonts; the last needs the symbols of Segoe Fluent Icons |
| `text_size`, `title_size`, `title_weight` | Size and weight of the type |
| `corner_radius`, `cover_radius` | 0 for square corners |
| `row_height`, `card_size`, `sidebar_width` | From a `sidebar_width` of 150, names stand beside the icons |
| `lyrics_blur` | How soft the lyrics are that are not sung now, 0 to 2 |
| `pixel_art` | `true` for a scene, blocky edges and somebody who goes along with the song, in your colours; `Nadavoria Pixel` is a font for it |
| `scene` | Whose pictures: `forest`, or the id of a theme you got under **More themes**, which is its file's name without `.theme`, such as `wayang` or `batik-light`. `pixel_art` must be `true` for `forest`, `train` and `wayang`, and `false` for the others, whose colours are their own; choose yours to match |
| `motion` | 0 stops all movement, 2 takes twice as long |

Colours are written `#rgb`, `#rrggbb` or `#rrggbbaa`. With Windows' animation effects off, things fade but do not
travel.

</details>

## Keyboard shortcuts

| Key | Action |
|---|---|
| <kbd>Space</kbd> | Play or pause |
| <kbd>←</kbd> <kbd>→</kbd> | Back or forward 5 seconds |
| <kbd>Ctrl</kbd>+<kbd>←</kbd> <kbd>→</kbd> | Previous or next track |
| <kbd>↑</kbd> <kbd>↓</kbd> | Volume |
| <kbd>M</kbd> | Mute |
| <kbd>H</kbd> | Like the song that plays, or take that back |
| <kbd>P</kbd> | Add the song that plays to a playlist |
| <kbd>S</kbd> / <kbd>R</kbd> | Shuffle / repeat |
| <kbd>L</kbd> | Lyrics |
| <kbd>F</kbd> | Floating lyrics |
| <kbd>/</kbd> or <kbd>Ctrl</kbd>+<kbd>F</kbd> | Search |
| <kbd>Esc</kbd> | Back |

Closing the window keeps the music playing in the tray. You can change that in Settings.

## Lyrics

Lyrics come from [Unison](https://unison.betterlyrics.org), Better Lyrics, [LRCLIB](https://lrclib.net) and
YouTube, whichever has the best timing for the track.

- **Timing:** if the words are early or late, − and + above them move them by a tenth of a second. The change is
  remembered for each song, and a click on the number undoes it.
- **Romaji:** when the lyrics are Japanese, this button above them shows each line in Latin letters, too; the floating
  window shows only those. The first time, Nadavoria gets a dictionary for it (10 MB, 47 MB on the disk). It guesses each
  word's reading, so some are wrong, mostly names and old or poetic words.
- **Floating window:** drag it to move it and drag its edges to resize it. At its lowest it shows only the line being
  sung. Games in exclusive full screen cover it, so set them to borderless or windowed.

## Performance

Version 0.2.0 on Windows 11 with a Ryzen 5 8645HS, measured on 2026-12-26 with [`scripts/measure.ps1`](scripts/measure.ps1):

| | |
|---|---|
| Start to window | 47 to 114 ms |
| Memory, just started | 16 MB |
| Memory, playing | 19 MB |
| CPU, playing in the tray | 0.9 % of one core |
| CPU, playing with the window open | 1.4 % of one core |

<details>
<summary>What each kind of theme needs</summary>

What a [theme](#themes) needs while a song plays with the window open, at 1344 × 892 pixels and 125 % scaling:

| | CPU, of one core | Memory |
|---|---|---|
| Nadavoria, the default | 1.2 % | 19 to 21 MB |
| Firefly Hollow | 1.5 % | 19 to 20 MB |
| Light themes | 1.3 to 1.7 % | 20 to 28 MB |
| Heavy themes | 4.2 to 7.5 %, for moments up to 8.8 % | 27 to 41 MB |

These are averages of songs at five places, counted in processor cycles, which is finer than the figures above.

</details>

Memory is the private working set of the app's single process. It grows as you browse.

## Privacy

Nadavoria has no telemetry. It contacts:

- **YouTube and Google** for search, audio and pictures. Audio and similar songs are always requested without your
  account, even when you are signed in. While signed in, what you play is reported to your YouTube history, and your liked songs and
  playlists change when you change them here. New playlists are private.
- **betterlyrics.org and lrclib.net** when you open the lyrics. They receive the track's video ID, or its title,
  artist, album and length. They never receive your cookies.
- **Discord**, only if you switch on **Settings → Playback → Discord Rich Presence**. The Discord app on your PC
  receives the title, artist, album, times, and the public addresses of the cover and the song's page, and shows them on
  your profile until you pause or quit.
- **GitHub**, when Nadavoria starts and once a day, to ask for the newest version. It receives nothing about you or your
  music. You can switch this off in Settings. It is also asked for the list of themes and their pictures when you open
  Settings, and for a theme when you get one or the one you chose is missing. Unless you have your own yt-dlp, the setup
  and the app get it there too, and look for a newer one every week. The dictionary for Romaji comes from there when
  you first use it; the lyrics are read on your PC.

yt-dlp itself contacts YouTube, without your account, and only for tracks that YouTube's player refuses. The services have
privacy policies of their own: [Google and YouTube](https://policies.google.com/privacy),
[Discord](https://discord.com/privacy) and
[GitHub](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

**Signing in** opens Google's own page in a separate WebView2 window, so Nadavoria does not see your password. It keeps
the resulting cookies as plain text in `session.json`.

> [!WARNING]
> Anyone who has your `session.json` has access to your account. Do not share it.

### Files

| What | Where |
|---|---|
| Settings, themes, queue and session | `%APPDATA%\Nadavoria` |
| Music | `%LOCALAPPDATA%\Nadavoria\cache`, or a folder you choose in Settings |

`NADA_DATA=<folder>` keeps everything in one folder, and `NADA_SESSION=<file>` moves only the session.

## Code signing policy

**Releases are not signed yet.** We plan to apply to SignPath Foundation, which signs open-source programs. If it accepts
Nadavoria, this will apply: free code signing provided by [SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org).

- **What is signed:** `nadavoria.exe` and `nadavoria-setup.exe`, built by [GitHub Actions](.github/workflows/release.yml)
  from the source in this repository. yt-dlp is another project's program and is not signed by us.
- **Committer and reviewer:** [stakova](https://github.com/stakova), who reviews every pull request before it is merged.
- **Approver:** [stakova](https://github.com/stakova), who approves the signing of each release by hand.
- **Privacy policy:** see [Privacy](#privacy).

## Build from source

You need [rustup](https://rustup.rs), which installs the right Rust version by itself, the Visual Studio C++ build
tools, and `cmake` on the `PATH`.

```powershell
git clone https://github.com/stakova/nadavoria.git
cd nadavoria
cargo build --release
```

The program is `target\release\nadavoria.exe`. To copy it to `%LOCALAPPDATA%\Programs\Nadavoria` with a Start menu
shortcut, run this; `-Uninstall` removes both and keeps your data.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\install.ps1
```

### Development

```bash
cargo test                                # offline tests
cargo clippy --all-targets -- -D warnings
NADAVORIA_LIVE=1 cargo test --test live   # tests against YouTube
cargo run --release -- --selftest         # run first when playback breaks
```

| Path | |
|---|---|
| [`src/`](src), [`ui/`](ui) | The app in Rust and its interface in Slint |
| [`IMPLEMENTATION_SPEC.md`](IMPLEMENTATION_SPEC.md) | How YouTube and the lyrics services are spoken to |
| [`DESIGN.md`](DESIGN.md) | The design system |
| [`core/`](core) | The Python prototype, kept as a reference |

## Contributing

Bug reports, ideas and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) has the setup and the rules, and
[SECURITY.md](SECURITY.md) says how to report a security problem privately.

## Licence and credits

Copyright (C) 2026 stakova. Nadavoria is free software under the [GNU General Public License v3.0](LICENSE), without
any warranty. You may use, change and share it; if you distribute it or a changed version, its source must be
available under the same licence.

It is built with [Slint](https://slint.dev) (used under GPL-3.0),
[Symphonia](https://github.com/pdeljanov/Symphonia) (MPL-2.0) and [libopus](https://opus-codec.org) (BSD-3-Clause).
The other libraries have permissive licences such as MIT, Apache-2.0 and BSD. All of their texts are in
[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

Nadavoria is an unofficial project and is not affiliated with YouTube or Google.
