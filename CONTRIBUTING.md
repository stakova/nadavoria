# Contributing to Nadavoria

Bug reports, ideas and pull requests are welcome. For anything larger than a small fix, open an issue first, so that
no work is wasted. Report security problems as [SECURITY.md](SECURITY.md) says, not in an issue.

## Set up

You need Windows 11, [rustup](https://rustup.rs), the Visual Studio C++ build tools, and `cmake` on the `PATH`.
rustup installs the right Rust version by itself.

```powershell
git clone https://github.com/stakova/nadavoria.git
cd nadavoria
cargo run
```

To keep your own settings and music out of it, give the copy you work on a folder of its own:

```powershell
$env:NADA_DATA = "$env:TEMP\nadavoria-dev"; cargo run
```

## Before you open a pull request

```powershell
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

CI runs the same three. If you touched playback, search or lyrics, also run the tests against YouTube, which CI does
not:

```powershell
$env:NADAVORIA_LIVE = "1"; cargo test --test live
```

If you changed a dependency, run `python scripts/notices.py`, which updates `THIRD-PARTY-NOTICES.txt`.

`scripts\release.ps1` builds the program and the installer of a release. It needs Inno Setup 6.

## Where things are

| Path | |
|---|---|
| `src/` | The app, one module for each concern |
| `src/ui/`, `ui/*.slint` | The window: Rust side and Slint side |
| `src/pack.rs`, `src/shop.rs` | The file of an optional theme, and fetching one from GitHub |
| `assets/pixel/` | The pictures and the font of Firefly Hollow, and the script that draws them |
| `tests/live.rs`, `TESTDATA/` | Tests against YouTube, and made-up fixtures and some themes for the offline tests |
| `installer/` | The Inno Setup script of `nadavoria-setup.exe` |
| `core/`, `research/` | The Python prototype and probes, kept as a reference and not changed |

Read [IMPLEMENTATION_SPEC.md](IMPLEMENTATION_SPEC.md) before you touch how the app speaks to YouTube or the lyrics
services, and [DESIGN.md](DESIGN.md) before you change the look.

## Themes

All themes but Firefly Hollow are in a repository of their own,
[nadavoria-themes](https://github.com/stakova/nadavoria-themes). Its README says how to make one. The app checks a theme's
file and says what is wrong with it:

```powershell
cargo run -- --check-theme <file>.theme
```

To offer a theme, open a pull request there. It is in the app's list once that repository has a new release.

## Rules that are easy to miss

- **Audio is always requested without the user's account.** Cookies go to YouTube only, never to a lyrics service.
- **Nothing private in the repository or the log:** no cookies, no session files, no real media URLs. Fixtures are
  made up.
- **The interface does not speak to YouTube itself.** It goes through `player`, `catalog`, `account`, `cache` and
  `lyrics`.
- **Colours, sizes and speeds come from the theme,** so that a user's theme can change them.
- **Everything works from the keyboard** and has a name for screen readers.
- **New logic brings a test.** Offline tests need no network.

## Licence

Nadavoria is under the [GPL-3.0](LICENSE). By contributing, you agree that your contribution is, too.
