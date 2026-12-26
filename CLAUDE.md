# CLAUDE.md — Nadavoria

Desktop music player for YouTube Music: one native Rust process (Slint UI, no webview but for the sign-in window, no local
server). `core/` is the Python prototype it was ported from, kept as a frozen reference.

**Read `IMPLEMENTATION_SPEC.md` before touching code.** It holds the exact client descriptors,
endpoints, parsing paths, format rules, edge cases and the milestone list. Do not re-derive
constants from memory.

## Environment

- Windows 11, Git Bash (MinGW64) — not WSL, not Linux. Use `/d/...` in shell, `D:/...` for
  anything a Windows binary consumes.
- `python` is 3.14 (use `python`, not `python3`). Node 26 / npm 11, Go 1.27, Rust 1.100.1
  (pinned in `rust-toolchain.toml`; libopus needs `cmake`), ffmpeg
  and ffprobe available on PATH.
- Work in the repository. Deliverables stay in the project; never write to Desktop.

## Layout

```
src/                      the app; one module per concern, listed in the plan's File Structure
ui/*.slint                the interface; its look is in DESIGN.md
src/lyrics.rs             who is asked for lyrics, and in which order; lyrics/ttml.rs reads them
src/ui/mine.rs            likes and playlist changes as the window shows them; src/account.rs sends them
src/romaji.rs             Japanese lyrics in Latin letters; its dictionary is fetched at the first use
src/discord.rs            what plays, on the user's Discord profile, through Discord's named pipe; off by default
src/signin.rs             the sign-in window (WebView2), run as `nadavoria --sign-in`
src/update.rs             asks GitHub for a newer release and swaps the running exe; releases need `nadavoria.exe` as asset
src/theme.rs, src/tone.rs a user's theme files, and the cover's colour for the window
src/pack.rs               a `.theme` file: reads, checks, lists, installs and removes it
src/shop.rs               asks GitHub for the optional themes and fetches one
TESTDATA/                 synthetic test fixtures and test tones (no real media URLs); themes/ holds built `.theme` files
tests/live.rs             network suite, only with NADAVORIA_LIVE=1
docs/superpowers/plans/   the implementation plan
scripts/                  measure.ps1 (memory, CPU, size), install.ps1, notices.py (THIRD-PARTY-NOTICES.txt),
                          release.ps1 (the exe and installer/nadavoria.iss, into target/dist)
.github/workflows/        ci.yml; release.yml: a pushed tag v<version> becomes a draft release with files built there, signed
                          by SignPath once the variable SIGNPATH_ORGANIZATION_ID and secret SIGNPATH_API_TOKEN are set
assets/pixel/             the art of Firefly Hollow and the pixel font, drawn by draw.py
src/ui/pixel.rs           the stage of a pixel-art theme
src/ui/scene.rs           paints a drawn theme: a scene (slow changes fade between two pictures, only what moves fast is
                          painted each time), or a light theme's still ground and floating window; refuses what takes too long
assets/logo/              the logo; icons/ holds the app icon, icon-64.rgba is it as raw pixels
core/server.py            working resolver + Range proxy + HTTP API (frozen reference)
core/account.py           signed-in layer: cookie import, SAPISIDHASH, account index, history ping
core/smoke.py             the prototype's resolver matrix
core/selftest_auth.py     offline checks for the account layer
core/web/index.html       the prototype's player UI
research/probe_*.py       raw probes that derived the constants
IMPLEMENTATION_SPEC.md    the contract — single source of truth
```

## Run and verify

```bash
cargo test                                      # offline
cargo clippy --all-targets -- -D warnings
NADAVORIA_LIVE=1 cargo test --test live         # against YouTube
cargo run --release -- --selftest               # resolver matrix: run first when something breaks
cargo run --release -- --lyrics Tulus Diri      # the lyrics it finds, and where
cargo run --release                             # the app
cargo run --release -- --check-theme <file>...  # what is wrong with a .theme file, or "fine"
```

The Python reference:

```bash
cd core                          # from the repository's root
python server.py 8760            # serves the UI + API on http://127.0.0.1:8760/
python smoke.py                  # resolver matrix: client / itag / bitrate / lastbyte / adKeys
python selftest_auth.py          # offline signing + parsing checks
```

Starting/stopping on Windows: the port must be free before starting (a stale `python.exe` keeps
serving old code silently). Find the owner with
`netstat -ano | tr -d '\r' | grep LISTENING | grep ':8760 '` then
`MSYS2_ARG_CONV_EXCL='*' taskkill /PID <pid> /F`. Start the server with `background=true`.

The repo as handed over contains **no credentials**. Signed-in mode is opt-in: the user pastes a
fresh `Cookie` header from music.youtube.com into the UI (Sign in button) or `POST
/api/auth/cookie`. The session file is `$NADA_SESSION` if set, else `core/data/session.json`;
both are gitignored. Run with it set if the user keeps one outside the project, e.g.
`NADA_SESSION="<folder outside the project>/session.json" python server.py 8760`.

## Themes

Two looks come with the app: Nadavoria and Firefly Hollow. All others are in the repository `nadavoria-themes`, with their
sources, `tools/record.py` and `tools/build.py`. A theme is data, never code. To publish one: build all there with
`python tools/build.py` (it runs `--check-theme` of the app in `NADAVORIA_EXE`), then make a release of that repository with
all of `out/*.theme`, `out/*.jpg` and `out/index.json`. The app reads only its newest release, so each holds every theme.
What a `.theme` file may hold is in `src/pack.rs` and `src/ui/scene.rs`; the rules of the drawings are in DESIGN.md. After a
change to the painter, check all of `out/*.theme` again.

## Rules

1. Audio resolution uses the `VISIONOS` client id/101 (fallback `IOS` id/5) against
   `https://www.youtube.com/youtubei/v1/player`, anonymous, with its own `visitorData` from
   `/youtubei/v1/visitor_id`. Catalog uses `WEB_REMIX` id/67 against `music.youtube.com`.
   Never swap them.
2. Always send a `Range` header upstream (a no-Range googlevideo reply is throttled to ~30 KB/s),
   and validate the stream's last byte before handing a URL to the player. See spec §3.7.
   Never log or commit a media URL; redact `url` fields in `TESTDATA/` fixtures.
3. Implement resolver rules in spec §3.7 (last-byte check, expiry, 403 re-resolve, host failover,
   backoff) before building UI.
4. `src/ui/` never talks to YouTube itself (thumbnails aside): it goes through `player`,
   `catalog`, `account`, `cache` and `lyrics`. No local port is opened.
5. Work task by task from the plan. Commit after each. Run `cargo test` and clippy before each
   commit; the live suite is gated on `NADAVORIA_LIVE=1`.
6. When something breaks after a YouTube-side change, run `nadavoria --selftest` first: it prints which
   client answered, the chosen itag/bitrate, and whether the last-byte check passed.
7. Account layer: `core/account.py`. Audio stays anonymous (VISIONOS/IOS) even when signed in;
   the session only powers signed catalog calls, likes and playlist changes (only when somebody asks for one)
   and history reports (`playbackTracking.videostatsPlaybackUrl` ping, `ver=2&c=WEB_REMIX&cpn=`). Cookie values stay
   in the session file only. See spec §3.11.
8. Multi-account sessions: the account is chosen by `X-Goog-AuthUser` (0..N), not by the cookies.
   Ask `/api/auth/accounts` for the list and `/api/auth/account` to switch; the browser's own page
   says which index it uses in `ytcfg.SESSION_INDEX`. History pings go to the selected index only.
   A stored cookie YouTube no longer accepts shows `sessionValid: false` in `/api/auth/status` —
   re-paste rather than debugging history.
9. Lyrics go through the ladder in `src/lyrics.rs` (spec §3.12). A source that is not keyed to the video
   must prove it is of the same recording. Unison's credit line stays.
