# CLAUDE.md — Nadavoria

Music player for YouTube Music, for Windows and Android from one source and version: one native Rust process (Slint UI,
no local server; a webview only for signing in). `core/` is the Python prototype it was ported from, kept as a frozen reference.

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
src/equalizer.rs          six bands and presets, filtered in the output callback; ui/equalizer.slint shows them on both
src/lyrics.rs             who is asked for lyrics, and in which order; lyrics/ttml.rs reads them
src/ui/mine.rs            likes and playlist changes as the window shows them; src/account.rs sends them
src/skips.rs              the song for a music video, or else SponsorBlock's marks of what is not music; ui/videos.rs shows it
src/romaji.rs             Japanese lyrics in Latin letters; its dictionary is fetched at the first use
src/blend.rs              where one song goes over into the next, on the beat where both have a clear one; the player
                          asks for it, the engine does it
src/blend/beat_this.rs    the optional Beat This! worker (Windows x64), which finds beats and voices for AutoMix; scripts/beat-this.py
                          builds it from beat-this.cpp into a folder beside the exe. Without it, signal analysis does the work
src/rate.rs, stretch.rs   a song at another sample rate, so that the sound output stays open; at another speed with its own pitch
src/plays.rs              the plays on this device, for the monthly recap: one small file of lines for each month, written on
                          a thread of its own; src/recap.rs sums a month up (its name, Afterglow, is `recap::NAME`)
src/genres.rs             an artist's genre, from Apple's music search; none rather than a wrong one
src/ui/recaps.rs          the recap in the window: its words, colours, notice and saving; ui/recap.slint shows it, for both;
                          ui/stage.rs lays each card out and has it painted on a thread, ui/letters.rs its words,
                          ui/glow.rs the small record of a month, ui/poster.rs the picture to share
lights/                   the painter of the recap's moving pictures, a crate of its own so that it is compiled for speed;
                          assets/sofia/ holds the recap's fonts (OFL)
src/discord.rs            what plays, on the user's Discord profile, through Discord's named pipe; off by default
src/browser.rs            the WebView2 window that the sign-ins share
src/spotify.rs            Spotify: signing in keeps the sp_dc cookie sealed (DPAPI) in spotify/session.dpapi;
                          home, library and pages are asked of the web player directly (spotify/api.rs: TOTP +
                          persisted GraphQL, no browser); spotify/parse.rs reads the answers; no webview runs after sign-in
src/matching.rs           which song on YouTube Music is the one Spotify means; what it found is kept in matches.json
src/ui/theirs.rs          Spotify in the window: the two homes in one, its library, its sign-in; marks.rs draws the marks
src/room.rs, src/room/    "Listen with friends": the clock and the correction (room.rs), what the apps say to each other
                          (say.rs), the connection to the pipe and its encryption (link.rs), the room itself (live.rs);
                          its thread and connection exist only while a room is open. `NADAVORIA_ROOMS` names another pipe
src/player/score.rs       the music behind the recap: an engine of its own, outside of queue, history and Discord
src/player/room.rs        what the player does for a room, and what a friend may do in it
ui/room.slint             its panel, for both; src/ui/room.rs fills it and takes invites (`nadavoria://join/<code>`)
pipe/                     the server that joins the apps of a room and passes bytes on; a crate of its own (`cd pipe`)
src/signin.rs             the sign-in window (WebView2), run as `nadavoria --sign-in`
src/update.rs             asks GitHub for a newer release and swaps the running exe, or on a phone hands the APK to
                          Android; releases need `nadavoria.exe` and `nadavoria.apk` as assets
ui/news.slint             what is new in the version that the update card offers, for both
src/app.rs, src/os/       puts the app together; what only a system can do (sealing, sign-in, opening a page)
src/ui/desk.rs, phone.rs  what only a desktop, or only a phone, has around the window
src/ui/offline.rs         the phone's network: data saver, downloading a whole list, starting without one
ui/phone/*.slint          the phone's interface; it shares ui/state.slint and ui/theme.slint with Windows'
ui/sleep.slint            the sleep timer's choices, for both
android/                  manifest, Java (media session and service, sign-in, installing), resources, `app/` (the library
                          that Android loads) and Slint's Android backend, which paints with the GPU, or with the software
                          renderer where that fails
src/theme.rs, src/tone.rs a user's theme files, and the cover's colour for the window
src/pack.rs               a `.theme` file: reads, checks, lists, installs and removes it
src/shop.rs               asks GitHub for the optional themes and fetches one
TESTDATA/                 synthetic test fixtures and test tones (no real media URLs); themes/ holds built `.theme` files
tests/live.rs             network suite, only with NADAVORIA_LIVE=1
docs/superpowers/plans/   the implementation plan
scripts/                  android.py (the APK, without Gradle), measure.ps1 (memory, CPU, size), install.ps1, notices.py (THIRD-PARTY-NOTICES.txt),
                          release.ps1 (the exe and installer/nadavoria.iss, into target/dist)
.githooks/commit-msg      refuses a message that is not a Conventional Commit; ci.yml runs it too
.github/workflows/        ci.yml; release.yml: a pushed tag v<version> becomes a draft release with files built there, signed
                          by SignPath once the variable SIGNPATH_ORGANIZATION_ID and secret SIGNPATH_API_TOKEN are set;
                          with the secrets ANDROID_KEYSTORE and ANDROID_KEYSTORE_PASSWORD also nadavoria.apk
                          (docs/android-key.md). .github/actions/android/ pins the NDK, build tools and platform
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
cargo clippy --all-targets --features phone -- -D warnings   # and `cargo test --features phone`
cargo run --release --features phone            # the phone's interface in a window
python scripts/android.py                       # debug APK for the emulator (x86_64): target/android/nadavoria.apk
python scripts/android.py --install             # the same, onto the device that adb sees
python scripts/android.py --room                # a second app for a phone, to measure rooms: search for `room open`, `room <code>`
python scripts/android.py --release             # arm64-v8a, signed with NADAVORIA_KEYSTORE and NADAVORIA_KEYSTORE_PASS
```

The APK needs the SDK with platform 35, build tools 36, NDK 27, a JDK 17 or later, and
`rustup target add x86_64-linux-android aarch64-linux-android`. Never commit a keystore.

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
5. Every commit is a [Conventional Commit](https://www.conventionalcommits.org/en/v1.0.0/#summary), whoever makes it
   (user, session or agent), here and in `nadavoria-themes`: `type(scope): description`, with a type out of feat, fix,
   docs, style, refactor, perf, test, build, ci, chore, revert, and `!` for a breaking change. A release is
   `chore(release): 1.2.3`. `.githooks/commit-msg` refuses others and CI checks again; a clone switches it on with
   `git config core.hooksPath .githooks`. Never go around it with `--no-verify`.
   Work task by task from the plan. Commit after each. Run `cargo test` and clippy before each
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
9. Spotify is asked directly, never in the background: the sign-in window is the only webview it uses. It hands
   the `sp_dc` cookie over the pipe; `spotify.rs` seals it with DPAPI for this Windows user in
   `spotify/session.dpapi` (never logged, never plain in a file, never committed; signing out deletes the whole
   `spotify` folder). `spotify/api.rs` trades it for a token at `open.spotify.com/api/token` with an RFC 6238 TOTP
   code (secret from the gist list, baked fallback, counted on `/api/server-time`), then asks persisted GraphQL at
   `api-partner.spotify.com/pathfinder/v2/query` with `app-platform: WebPlayer`. Hash list
   (`spotify-gql-hashes.json`, verified entries only) is the fallback after the baked hash and its previous one
   (412). `isAnonymous: true` with a cookie sent = sign-in refused → `NoSpotify` and the refused note, never a
   silent anonymous fallback. YouTube's part of a page never waits for Spotify's. Its songs are looked up on
   YouTube Music only when they are about to play or be used, one search at a time.
10. Lyrics go through the ladder in `src/lyrics.rs` (spec §3.12). A source that is not keyed to the video
   must prove it is of the same recording. Unison's credit line stays.
11. Shared code serves Windows and Android: nothing outside `src/os/` and `android/` may assume Android, and what needs
    Windows stays behind `cfg(windows)`. `cfg(phone)` (set by `build.rs`: Android, or the feature `phone`) chooses the
    interface, not the system. Both interfaces use the globals of `ui/state.slint`: a change there is checked with and
    without `--features phone`.
