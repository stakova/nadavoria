# Nadavoria Native Rust Player Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Turn the Python resolver prototype into a complete, single-process, single-exe Windows music player in Rust that uses tens of MB of RAM.

**Architecture:** One native process, no webview, no sidecar, no local HTTP server. Slint (software renderer) draws the UI; blocking worker threads talk to YouTube through `ureq`; Symphonia plus libopus decode; `cpal` plays. Every track is streamed into a cache file in 256 KiB chunks and decoded from that file, so streaming, seeking, prefetch and offline playback are one mechanism.

**Tech Stack:** Rust 1.100.1 (MSVC), slint 1.19, ureq 3.6 (native-tls), symphonia 0.6, symphonia-adapter-libopus 0.3, cpal 0.18, rtrb, souvlaki 0.9, serde/serde_json, image (jpeg), sha1_smol, getrandom.

**Spec:** `IMPLEMENTATION_SPEC.md`. §3 (protocol) is binding as written. §4, §5 and §8 are replaced where "Departures from the spec" says so. The Python PoC in `core/` is the reference implementation to port from.

## Departures from the spec

The request is "super lightweight" and "use Rust". The spec prefers Tauri plus a Python sidecar. Both shells were prototyped on this machine on 2026-12-24 (release builds, 1000×680 window, 500 rows, idle):

| | Processes | Private working set | exe |
|---|---|---|---|
| Slint, software renderer | 1 | 6.9 MB | 8.8 MB |
| WebView2 through wry (what Tauri uses) | 7 | 101 MB | 0.5 MB + system WebView2 |

| Spec | This plan |
|---|---|
| §4 two processes, web frontend, Tauri | One process, native UI |
| §4.1 token, origin checks, loopback; §4.2 HTTP routes; CLAUDE.md rule 4 | No port is opened, so there is nothing to protect. The routes become Rust functions. The intent (UI never talks to YouTube) becomes: `src/ui/` never imports `net` |
| §4.3 `<audio>`, localStorage, mediaSession | cpal engine, JSON state file, SMTC through souvlaki |
| §6 pytest | `cargo test`; live suite still gated on `NADAVORIA_LIVE=1` |
| §3.7.5 rest the direct path after refusals | Only when yt-dlp is installed. With no other route, resting would just fail every track |

## Global Constraints

- Windows 11 x64, target `x86_64-pc-windows-msvc`, toolchain pinned to `1.100.1` in `rust-toolchain.toml`. Building libopus needs `cmake` on PATH (present: Strawberry).
- Budgets, release build: exe ≤ 15 MB; private working set ≤ 40 MB idle after a search, ≤ 60 MB while playing; average CPU ≤ 2 % of one core while playing with the window hidden; no async runtime, no webview.
- Audio resolves only as `VISIONOS` (101, `1.02`) then `IOS` (5, `20.10.4`), anonymous, own `visitorData`. Catalog only as `WEB_REMIX` (67, version = `"1." + UTC(now − 3 days) as YYYYMMDD + ".01.00"`). Never mixed. Cookies never reach the player endpoint on `www.youtube.com` or `googlevideo.com`.
- Descriptors, endpoints, filter `params` and headers: copy character for character from spec §3.1–§3.3 (same values in `core/server.py`).
- Every media request carries a `Range` header.
- Never log, display, commit or put in an error message a media URL, caption URL or cookie value. Log host, itag, bitrate, expiry.
- Only dependencies listed in Task 1. A new one needs a reason in its commit message.
- UI thread never blocks: network, disk scans and decoding run on worker threads; results return through `slint::invoke_from_event_loop`.
- `cargo test` passes offline and `cargo clippy -- -D warnings` is clean before every commit. One commit per task at least. No attribution lines in commit messages.
- User data: `%APPDATA%\Nadavoria\` (settings, state, session); cache: `%LOCALAPPDATA%\Nadavoria\cache\`. `NADA_DATA=<dir>` moves both under `<dir>` (tests and portable use). `NADA_SESSION` still overrides the session file.

## Review Focus

1. **Network drops mid-song.** What is buffered keeps playing, the bar shows "Buffering…", playback resumes when the network returns. It must not skip through the queue. (Tasks 7, 9)
2. **Unplayable track in the queue** (region-locked, age-gated, removed). Skip it with a visible reason; after 3 failures in a row stop instead of racing to the end. (Task 9)
3. **Output device disappears** (headphones unplugged, Bluetooth off, resume from sleep). Playback continues on the new default device from the same position. (Task 8)
4. **Searches finishing out of order.** Results always belong to the newest query. (Task 10)
5. **App killed mid-write or hand-edited JSON.** It starts with defaults, keeps the bad file as `*.bad`, and never loses the downloads index because of one broken entry. (Tasks 5, 7)

## Verified facts to build on

Measured in throwaway builds on this machine; do not re-derive.

- `opus-decoder` (pure Rust) needs 15.7 s to decode 60 s of audio. Unusable. `symphonia-adapter-libopus` needs 0.10 s and matches ffmpeg to 7e-9 RMS, pre-skip included.
- Symphonia's Matroska `seek` overshoots: for a target past the first cluster it lands on about the **last** packet of the target's cluster (asked 45.0 s, got 49.975 s; clusters 5–10 s). Seeking near the end returns `OutOfRange`. Seeking after EOF errors. The Task 8 seek algorithm exists because of this. M4A seeks are exact to one packet.
- cpal's WASAPI output sets `AUTOCONVERTPCM`, so a stream opens at 48000 or 44100 whatever the device's mix rate is. No resampler needed.
- Slint 1.19 has `SystemTrayIcon` as a top-level component (feature `system-tray`) and `slint::run_event_loop_until_quit()`.
- ureq's `timeout_connect` covers the TLS handshake. Its `NativeTls` provider must be set explicitly.
- `reference/internal/{youtube,stream}/testdata/` holds real recorded answers with URLs already replaced by `{{media}}` and expiries by `{{expire}}`. reference player offers an MIT licence.
- `handle` in the account menu is `channelHandle.runs[].text`; the PoC reads only `simpleText` and gets an empty string.

## File Structure

```
Cargo.toml  rust-toolchain.toml  .cargo/config.toml  build.rs
src/main.rs         entry: --selftest, --play, or the window
src/lib.rs          module list
src/error.rs        Error, Result, retryable()
src/log.rs          file log and the redaction helper
src/net.rs          Http: JSON POST, bounded GET, range GET, mirror failover
src/innertube.rs    client descriptors, headers, bodies, visitor lifecycle
src/formats.rs      which audio format to play (pure)
src/resolver.rs     video id -> Stream, checked and cached; ranges with re-resolve
src/fallback.rs     yt-dlp ladder and the direct route's rest
src/live.rs         HLS live audio as a forward-only reader
src/catalog.rs      search, home, album, artist, playlist, podcast, library calls
src/parse.rs        InnerTube JSON -> model (pure)
src/model.rs        Track, Card, Shelf, Page
src/account.rs      cookies, signing, account switch, history
src/lyrics.rs       LRCLIB, captions, LRC parsing
src/store.rs        paths, atomic JSON, Settings, SavedState
src/cache.rs        chunked track files, index, pinning, LRU
src/decode.rs       file -> f32 frames, seek
src/engine.rs       playback threads, ring, output, gapless
src/queue.rs        order, shuffle, repeat (pure)
src/player.rs       joins queue, resolver, cache, engine, history
src/ui/mod.rs       window setup, callbacks, view models
src/ui/images.rs    thumbnails: fetch, decode, small LRU
src/ui/shell.rs     tray, media keys, single instance
ui/*.slint          app, theme, playbar, tracklist, pages, nowplaying, settings, tray
tests/live.rs       network suite, gated
TESTDATA/           recorded fixtures
scripts/install.ps1 per-user install and Start menu shortcut
```

`core/` and `research/` stay untouched as the reference until Task 15.

---

### Task 1: Project skeleton that links everything

**Files:**
- Create: `Cargo.toml`, `rust-toolchain.toml`, `.cargo/config.toml`, `build.rs`, `src/main.rs`, `src/lib.rs`, `src/error.rs`, `src/log.rs`, `ui/app.slint`, `ui/theme.slint`, `TESTDATA/*`, `TESTDATA/README.md`
- Modify: `.gitignore`, `IMPLEMENTATION_SPEC.md` (§4, §5, §6, §8), `CLAUDE.md`

**Interfaces:**
- Produces: `error::{Error, Result<T>}` with
  `enum Error { Net(String), Http(u16), Refused(String), Unplayable(String), Parse(&'static str), Io(std::io::Error), SignedOut, SessionRejected, Cancelled }`, `Display`, `From<io::Error>`, and `fn retryable(&self) -> bool` (true for `Net`, `Refused`, `Http(429 | 500..=599)`).
- Produces: `log::init(path)`, `log::line(&str)`, `log::redact(&str) -> String` (every `http(s)://…` run up to whitespace or a quote becomes `<host>`), called by `line`.

- [ ] **Step 1: Cargo.toml and toolchain.** Package `nadavoria`, edition 2024, lib + bin.

```toml
[dependencies]
slint = { version = "1.19.1", default-features = false, features = ["std", "compat-1-2", "backend-winit", "renderer-software", "software-renderer-systemfonts", "accessibility", "system-tray", "raw-window-handle-06"] }
ureq = { version = "3.6", default-features = false, features = ["native-tls", "gzip", "json", "socks-proxy"] }
symphonia = { version = "0.6.1", default-features = false, features = ["mkv", "isomp4", "aac", "opt-simd"] }
symphonia-adapter-libopus = "0.3"
cpal = "0.18"
rtrb = "0.4"
souvlaki = "0.9"
raw-window-handle = "0.6"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
sha1_smol = "1"
getrandom = "0.4"
image = { version = "0.25", default-features = false, features = ["jpeg"] }
[build-dependencies]
slint-build = "1.19.1"
winresource = "0.1"
[dev-dependencies]
tiny_http = "0.12"
tempfile = "3"
[profile.release]
opt-level = "s"
lto = "fat"
codegen-units = 1
panic = "abort"
strip = true
[profile.dev.package."*"]
opt-level = 2
```

`.cargo/config.toml`: `target-feature=+crt-static` for the MSVC target, so the exe needs no VC++ redistributable. `main.rs` has `#![windows_subsystem = "windows"]`; for `--selftest` and `--play` it calls `AttachConsole(ATTACH_PARENT_PROCESS)` through an `extern "system"` declaration.

- [ ] **Step 2: Empty window.** `ui/app.slint` exports `AppWindow` (1000×680, minimum 720×480). `ui/theme.slint` is a global with the PoC palette: bg `#0b0b0f`, panel `#15151d`, line `#262634`, hover `#1c1c27`, text `#e9e9f0`, dim `#8b8b9b`, accent `#ff4d8d`, on-accent `#14060c`; font Segoe UI.
- [ ] **Step 3: Fixtures.** Copy into `TESTDATA/` from `reference/internal/youtube/testdata/`: `search-{songs,albums,artists,playlists,podcasts,episodes}`, `home`, `album`, `artist`, `playlist`, `podcast`, `account-menu-{free,premium}` (all `.json`); from `reference/internal/stream/testdata/`: `visionos-player`, `-drc`, `-dubbed`, `-live`, `-bot-check`, `-age`, `-error`, `-captions`, `timedtext-json3`, `ytdlp-omv`. The README gives the origin and reproduces `reference/LICENSE-MIT`. Generate two 12 s audio fixtures:

```bash
cd /d/Tugas/Project/nadavoria/TESTDATA
SRC='sine=440:d=12:r=48000'
ffmpeg -v error -y -f lavfi -i "$SRC" -ac 2 -c:a libopus -b:a 96k -cluster_time_limit 5000 -cues_to_front 1 -reserve_index_space 1024 tone.webm
ffmpeg -v error -y -f lavfi -i "$SRC" -ar 44100 -ac 2 -c:a aac -b:a 96k -movflags +faststart tone.m4a
```

`.gitignore` ignores `*.webm` and `*.m4a`: add `!TESTDATA/tone.*` and `/target/`.

- [ ] **Step 4: Failing test** in `src/log.rs`:

```rust
#[test] fn redacts_urls() {
    let s = redact("got https://rr1---sn-x.googlevideo.com/videoplayback?ip=1.2.3.4&n=1 itag 251");
    assert_eq!(s, "got <rr1---sn-x.googlevideo.com> itag 251");
}
```

- [ ] **Step 5: Implement `error.rs` and `log.rs`; run** `cargo test` → 1 passed. `Error` built from a `ureq` error passes its text through `redact`.
- [ ] **Step 6: Check the link.** `cargo build --release && ls -la target/release/nadavoria.exe`. Expected: builds with libopus and the static CRT, under 15 MB, the window opens. If the static CRT conflicts with libopus, drop `+crt-static` and note the VC++ runtime requirement in the README.
- [ ] **Step 7: Amend the docs.** Put the departures table into spec §4; change §5, §6 and §8 to point at this plan and at `cargo test` / `nadavoria --selftest`. In `CLAUDE.md`: Layout, Run and verify, rule 4 ("`src/ui/` never imports `net`; all network access goes through resolver, catalog, account or lyrics"), rule 5 (`cargo test`), and the Rust version.
- [ ] **Step 8: Commit** `Scaffold native Rust app with fixtures`.

---

### Task 2: HTTP layer, clients and visitor

**Files:**
- Create: `src/net.rs`, `src/innertube.rs`, `src/testserver.rs` (`#[cfg(test)]`)

**Interfaces:**
- Produces:

```rust
pub struct Origins { pub www: String, pub music: String, pub lrclib: String } // Default = real hosts
pub struct Http { /* ureq agents */ }
impl Http {
    pub fn new(proxy: Option<&str>) -> Result<Http>;            // http://, https:// and socks5://
    pub fn post_json(&self, url: &str, headers: &[(&str, String)], body: &Value) -> Result<Value>;
    pub fn get(&self, url: &str, headers: &[(&str, String)], max: usize) -> Result<(u16, Vec<u8>)>;
    pub fn get_range(&self, urls: &[String], start: u64, end_incl: u64) -> Result<RangeReply>;
}
pub struct RangeReply { pub status: u16, pub total: Option<u64>, pub body: Vec<u8>, pub used: usize /* index in urls */ }

pub enum Client { Vision, Ios }
pub const PLAYER_CLIENTS: [Client; 2];
pub struct InnerTube { pub http: Http, pub origins: Origins, /* visitor */ }
impl InnerTube {
    pub fn new(http: Http, origins: Origins) -> InnerTube;
    pub fn player(&self, client: Client, video_id: &str) -> Result<Value>;
    pub fn visitor(&self) -> Result<String>;
    pub fn drop_visitor(&self, used: &str);   // no-op unless `used` is still the current one
}
pub fn web_remix_version(unix_now: u64) -> String;
pub fn valid_video_id(s: &str) -> bool;       // [A-Za-z0-9_-]{6,16}
```

- `testserver::TestServer::start(handler) -> TestServer { base: String }` on tiny_http, port 0, with a recorded request list (`path`, `headers`, `body`). All later tests use it.

- [ ] **Step 1: Failing tests**
  - `web_remix_version_is_three_days_back`: `1_798_070_400` (2026-12-24T00:00Z) → `"1.20261221.01.00"`; `1_709_337_600` (2024-03-02) → `"1.20240228.01.00"`.
  - `player_request_matches_contract`: `player(Vision, "dQw4w9WgXcQ")`. Header `X-YouTube-Client-Name` is `101`, `X-YouTube-Client-Version` `1.02`, `X-Goog-Visitor-Id` is the served visitor, no `Cookie` or `Authorization`; body `context.client.deviceModel == "RealityDevice17,1"`, `contentCheckOk == true`, `playbackContext.contentPlaybackContext.html5Preference == "HTML5_PREF_WANTS"`.
  - `twenty_parallel_calls_share_one_visitor`: 20 threads call `visitor()`; the server saw one `/youtubei/v1/visitor_id`.
  - `visitor_expires_after_six_hours` and `answer_visitor_replaces_current` (a player answer with `responseContext.visitorData: "NEW"` makes `visitor()` return `"NEW"`). Pass the clock in as `fn() -> u64`.
  - `range_fails_over_to_next_server`: `get_range(&[closed_port_url, good_url], 0, 9)` → 206, 10 bytes, `used == 1`; a second call to the same two asks the good host first (dead hosts remembered 10 minutes).
  - `refusal_is_an_answer_not_a_failover`: first host replies 403 → `status == 403`, second host saw no request.
- [ ] **Step 2: Run** `cargo test net innertube` → fails to compile.
- [ ] **Step 3: Implement.** `http_status_as_error(false)`, `TlsProvider::NativeTls`, global timeout 20 s for JSON. `get_range`: `timeout_connect` 3 s when another URL is left, otherwise 10 s; `timeout_per_read` 15 s; `User-Agent` is the VISIONOS one. Civil date from unix seconds is a ten-line days-to-date function, not a date crate.
- [ ] **Step 4: Run** `cargo test net innertube` → all pass.
- [ ] **Step 5: Commit** `Add HTTP layer, InnerTube clients and visitor lifecycle`.

---

### Task 3: Format selection and the resolver

**Files:**
- Create: `src/formats.rs`, `src/resolver.rs`, `tests/live.rs`
- Modify: `src/main.rs` (`--selftest`)

**Interfaces:**
- Consumes: `InnerTube`, `Http::get_range`, `valid_video_id`.
- Produces:

```rust
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)] pub enum Quality { #[default] Best, DataSaver }
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)] pub enum Container { WebM, M4a } // ext(): "webm" | "m4a"
pub struct Picked { pub url: String, pub itag: u32, pub container: Container, pub bitrate: u32, pub size: Option<u64>, pub duration_ms: u64 }
pub fn pick_audio(answer: &Value, q: Quality) -> Option<Picked>;

#[derive(Clone)] pub struct Stream { pub video_id: String, pub urls: Vec<String>, pub itag: u32, pub container: Container,
    pub bitrate: u32, pub size: u64, pub duration_ms: u64, pub expires_at: u64, pub client: &'static str }
pub enum Resolved { File(Stream), Live { manifest: String } }
impl Resolver {
    pub fn new(yt: Arc<InnerTube>, quality: Quality) -> Resolver;
    pub fn set_quality(&self, q: Quality);                    // also clears cached streams
    pub fn resolve(&self, video_id: &str) -> Result<Resolved>;
    pub fn forget(&self, video_id: &str);
    pub fn range(&self, s: &Stream, start: u64, end_incl: u64) -> Result<Vec<u8>>; // Refused on 403/410
}
pub fn mirrors(url: &str) -> Vec<String>;
```

- [ ] **Step 1: Failing tests** in `formats.rs` against `TESTDATA/` (load replacing `{{media}}` with `https://m.test`, `{{expire}}` with a future time):
  - `visionos-player.json`: Best → itag 251, bitrate 128000, size 2000000, 200379–200401 ms; DataSaver → itag 249.
  - `visionos-player-drc.json`: Best → 251 with bitrate 96000 (never the DRC twin at 108013).
  - `visionos-player-dubbed.json`: Best → 251 with bitrate **140000** (the original `en-US.4`; the Spanish and Hindi dubs, the cipher-only, `n`-param, DRC and spatial entries all lose).
  - Same answer with every Opus entry removed → itag 140. With only itag 139 left → `None`.
  - `approxDurationMs` under half of `videoDetails.lengthSeconds` → rejected.
- [ ] **Step 2: Implement `pick_audio`** in the order of spec §3.5. "Original" is the track whose `displayName` ends in `original`, else the one with `audioIsDefault`, else entries without `audioTrack`. A name containing `descriptive` loses to any other.
- [ ] **Step 3: Failing tests** in `resolver.rs` with `TestServer`:
  - `last_byte_refused_gets_new_visitor`: media host 403s the last byte for visitor `A`, serves it for `B` → `resolve` succeeds and two visitors were requested.
  - `bot_check_retries_once_with_new_visitor`: `visionos-player-bot-check.json` first, a good answer second → succeeds.
  - `falls_back_to_ios`: VISIONOS answers HTTP 500, IOS answers OK → `client == "IOS"`.
  - `age_gate_reports_reason`: → `Unplayable("Sign in to confirm your age")`, exactly one request per client, no visitor reset.
  - `cached_until_30_min_before_expiry`: two resolves, one player call; with the clock at `expire − 1799` it asks again.
  - `live_answer_is_live`: `visionos-player-live.json` → `Resolved::Live`.
  - `mirrors_from_mn`: host `rr3---sn-a.googlevideo.com`, query `mn=sn-a,sn-b&mvi=3&fvip=5` → that URL, then `rr5---sn-b.googlevideo.com` with `fallback_count=1`. Any other host → itself only.
- [ ] **Step 4: Implement.** Port `core/server.py:resolve`: each client twice, visitor reset on a refused last byte or a `not a bot` reason. An `Unplayable` status from both clients returns at once. A missing `contentLength` is read from the last-byte reply (`bytes=0-0`, `Content-Range` total). `mirrors` ports `reference/internal/stream/servers.go:servers`. Total time bounded to 90 s.
- [ ] **Step 5: `--selftest`** resolves the three ids of `core/smoke.py` and prints the same line format (client, itag, mime, bitrate, size, host, lastbyte), then `RESULT: ALL PASS` with exit 0, else exit 1.
- [ ] **Step 6: Live suite.** `tests/live.rs` returns early unless `NADAVORIA_LIVE=1`; it resolves `dQw4w9WgXcQ` and asserts `range(0, 1023)` returns exactly 1024 bytes.
- [ ] **Step 7: Run** `cargo test`, then `NADAVORIA_LIVE=1 cargo test --test live`, then `cargo run --release -- --selftest`. Expected: pass; `dQw4w9WgXcQ` itag 251, `BSTsnWoslP4` itag 140. Compare with `python core/smoke.py` if they differ.
- [ ] **Step 8: Commit** `Port resolver with last-byte check, failover and selftest`.

---

### Task 4: Catalog

**Files:**
- Create: `src/model.rs`, `src/parse.rs`, `src/catalog.rs`
- Modify: `tests/live.rs`

**Interfaces:**
- Consumes: `InnerTube.http`, `origins.music`, `web_remix_version`.
- Produces:

```rust
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)]
pub struct Track { pub video_id: String, pub title: String, pub artist: String, pub artist_id: Option<String>,
    pub album: String, pub album_id: Option<String>, pub duration_s: u32, pub plays: String, pub thumb: String, pub explicit: bool }
#[derive(Clone, Copy, PartialEq)] pub enum CardKind { Album, Artist, Playlist, Podcast }
#[derive(Clone, PartialEq)] pub struct Card { pub kind: CardKind, pub id: String, pub title: String, pub subtitle: String, pub thumb: String }
#[derive(Clone, PartialEq)] pub enum Item { Track(Track), Card(Card) }
pub struct Shelf { pub title: String, pub items: Vec<Item> }
pub struct Page { pub title: String, pub subtitle: String, pub thumb: String, pub tracks: Vec<Track>, pub shelves: Vec<Shelf>, pub more: Option<String> }
#[derive(Clone, Copy, PartialEq)] pub enum Filter { Songs, Videos, Albums, Artists, Playlists, Podcasts, Episodes } // params(): spec §3.3

pub trait Signer: Send + Sync { fn headers(&self) -> Vec<(&'static str, String)>; }  // empty when signed out
impl Catalog {
    pub fn new(yt: Arc<InnerTube>, signer: Arc<dyn Signer>) -> Catalog;
    pub fn search(&self, q: &str, f: Filter) -> Result<Vec<Item>>;
    pub fn home(&self) -> Result<Vec<Shelf>>;                    // follows up to 3 continuations
    pub fn open(&self, kind: CardKind, id: &str) -> Result<Page>;
    pub fn more(&self, token: &str) -> Result<(Vec<Track>, Option<String>)>;
    pub fn library(&self, list: LibraryList) -> Result<Vec<Card>>;  // Playlists | Albums | Artists
}
```

- Playlist ids are stored without the `VL` prefix; `open(Playlist, id)` browses `VL{id}`. Liked songs are playlist `LM`.

- [ ] **Step 1: Failing parser tests** (pure, on fixtures):

| Fixture | Assert |
|---|---|
| `search-songs` | 6 tracks; first: `vid00000001`, "Test Song One", artist "DJT", album "Test Album Page", 208 s, plays "21K plays" |
| `search-albums` | 6 cards; first: Album, `MPREbalbum0000000001`, "Test Album 1", subtitle "Album • Artist One • 2026" |
| `search-artists` | first: Artist, `UCtestartist00000001`, "Test Artist 1" |
| `search-playlists` | first: Playlist, id `PLtestlist0000000001` |
| `search-podcasts` / `search-episodes` | 2 Podcast cards, first `MPSPtestshow00000001` / 2 tracks, first `ep000000001` |
| `album` | "Test Album Page", 6 tracks; first `vid00000001`, "GG", 148 s, artist "DJT", album "Test Album Page", thumb not empty (artist and artwork inherited from the header) |
| `playlist` | "Test Playlist Page", 6 tracks |
| `artist` | "DJT", 5 tracks; shelves "Albums" (1), "Singles & EPs" (6), "Videos" (4) |
| `podcast` | 3 tracks, first `ep000000001` |
| `home` | shelves "Fresh picks" (6), "Community lists" (6) |

  Also: a shelf whose items are garbage (`{"contents":[{"x":1},null]}`) is skipped and the rest still parses; an empty object → `Err(Parse)` for a page, `[]` for a search; a continuation token is found in both `continuationItemRenderer.continuationEndpoint.continuationCommand.token` and `continuations[0].nextContinuationData.continuation`.
- [ ] **Step 2: Implement `parse.rs`** over `serde_json::Value` with `.pointer()` and one helper `text(&Value) -> String` (joins `runs[].text`, else `simpleText`). Byline runs are read by their link's `pageType` (`MUSIC_PAGE_TYPE_ARTIST`, `_USER_CHANNEL`, `_ALBUM`), then by shape (duration `^\d+:\d{2}(:\d{2})?$`), falling back to position. Structure to follow: `reference/internal/youtube/{parse,browse,album,artist,playlist,home}.go`. Upgrade `=w60-h60` in googleusercontent thumbs to `=w226-h226-l90-rj` (`-rj` forces JPEG).
- [ ] **Step 3: Failing `catalog.rs` tests**: search posts `params` for each of the 7 filters exactly as in spec §3.3 and header `X-YouTube-Client-Name: 67`; `Signer` headers are attached when not empty; `home` stops after 3 continuations; `more` returns the next token. Browse ids: home `FEmusic_home`; library `FEmusic_liked_playlists`, `FEmusic_liked_albums`, `FEmusic_library_corpus_artists` (drop playlist `LM` from the list, it has its own entry).
- [ ] **Step 4: Implement, run** `cargo test parse catalog` → pass. Add to the live suite: search "Tulus" returns ≥ 10 tracks; the album `MPREb_FhFNL0RYk0k` has titles and durations.
- [ ] **Step 5: Commit** `Add catalog: search, home, album, artist, playlist, podcast, library`.

---

### Task 5: Settings and saved state

**Files:**
- Create: `src/store.rs`, `src/queue.rs`

**Interfaces:**
- Consumes: `Track`, `Quality`.
- Produces:

```rust
pub struct Paths { pub data: PathBuf, pub cache: PathBuf, pub session: PathBuf }   // Paths::from_env()
pub fn read_json<T: DeserializeOwned + Default>(p: &Path) -> T;   // bad file: renamed to *.bad, returns Default
pub fn write_json<T: Serialize>(p: &Path, v: &T) -> Result<()>;   // <name>.tmp, sync_all, rename
#[serde(default)] pub struct Settings { pub quality: Quality /*Best*/, pub cache_dir: Option<PathBuf>, pub cache_limit_mb: u32 /*2048*/,
    pub proxy: String, pub close_to_tray: bool /*true*/ }
#[serde(default)] pub struct SavedState { pub queue: Queue, pub position_s: f64, pub volume: f32 /*0.8*/ }

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)] pub enum Repeat { #[default] Off, All, One }
impl Queue {                                                      // Serialize, Deserialize, Default, Clone
    pub fn set(&mut self, items: Vec<Track>, start: usize);
    pub fn play_next(&mut self, t: Track);  pub fn append(&mut self, t: Vec<Track>);
    pub fn remove(&mut self, i: usize);     pub fn clear(&mut self);      // i = index in items()
    pub fn jump(&mut self, i: usize) -> Option<&Track>;
    pub fn advance(&mut self, by_user: bool) -> Option<&Track>;
    pub fn peek_next(&self) -> Option<&Track>;                    // what advance(false) would return
    pub fn back(&mut self) -> Option<&Track>;
    pub fn set_shuffle(&mut self, on: bool, seed: u64);
    pub fn items(&self) -> &[Track]; pub fn current(&self) -> Option<&Track>; pub fn current_index(&self) -> Option<usize>;
    pub shuffle: bool, pub repeat: Repeat,
}
```

- [ ] **Step 1: Failing tests**
  - Store: `corrupt_file_gives_default_and_is_kept` (writes `{"volume":`, gets defaults, `state.json.bad` exists); `unknown_and_missing_fields_are_fine`; `write_replaces_atomically` (no `.tmp` left behind); `NADA_DATA` and `NADA_SESSION` honoured.
  - Queue: `One` repeats on `advance(false)` but moves on `advance(true)`; `Off` at the end → `None` and the current track stays; `All` wraps; shuffle plays each track exactly once and keeps the current one first; turning shuffle off continues from the current track in the original order; removing before / at / after the current index keeps the right track (at: the following one becomes current); `peek_next` equals `advance(false)` in every mode; every operation on an empty queue returns `None`; a deserialized queue whose indices are out of range resets its position instead of panicking.
- [ ] **Step 2: Implement.** Shuffle is a Fisher–Yates over an index vector with a small xorshift seeded by the caller; no `rand`.
- [ ] **Step 3: Run** `cargo test store queue` → pass. **Commit** `Add settings, saved state and queue`.

---

### Task 6: Account and history

**Files:**
- Create: `src/account.rs`

**Interfaces:**
- Consumes: `InnerTube.http`, `origins.music`, `catalog::Signer`, `store::{read_json, write_json}`.
- Produces:

```rust
#[derive(Clone, Default, Serialize, Deserialize)] #[serde(default, rename_all = "camelCase")]
pub struct Session { pub cookies: BTreeMap<String, String>, pub name: String, pub handle: String, pub auth_user: u32, pub saved_at: u64 }
#[derive(Clone)] pub struct Profile { pub index: u32, pub name: String, pub handle: String }
pub struct Status { pub signed_in: bool, pub name: String, pub session_valid: bool, pub watch_history: bool }
impl Account {                      // implements Signer
    pub fn open(yt: Arc<InnerTube>, file: PathBuf) -> Account;
    pub fn signed_in(&self) -> bool;
    pub fn sign_in(&self, pasted: &str) -> Result<Profile>;
    pub fn sign_out(&self) -> Result<()>;
    pub fn accounts(&self) -> Result<Vec<Profile>>;       // indexes 0..=4
    pub fn switch(&self, index: u32) -> Result<Profile>;
    pub fn status(&self) -> Result<Status>;
    pub fn report_play(&self, video_id: &str) -> Result<()>;
    pub fn recent_history(&self) -> Result<Vec<String>>;
}
pub fn parse_cookies(text: &str) -> BTreeMap<String, String>;
pub fn authorization(cookies: &BTreeMap<String, String>, unix_now: u64) -> String;
```

The file has the PoC's keys (`cookies`, `name`, `handle`, `authUser`, `savedAt`), so an existing session keeps working.

- [ ] **Step 1: Failing tests**, porting `core/selftest_auth.py`:
  - `authorization({"SAPISID":"abc123"}, 1700000000)` equals `"SAPISIDHASH 1700000000_" + sha1("1700000000 abc123 https://music.youtube.com")`; three cookies give `SAPISIDHASH`, `SAPISID1PHASH`, `SAPISID3PHASH` in that order.
  - Cookies parse from `Cookie: a=b; PREF=hl=en` (value keeps its `=`), a bare line, and a Netscape line; Netscape lines for other domains are ignored.
  - `account-menu-premium.json` → name "Test Account", handle "@testaccount".
  - `failed_sign_in_keeps_previous_session`: signed in as A, pasting cookies YouTube rejects returns `SessionRejected` and A is still on disk. (The PoC loses A here.)
  - `sign_in_without_sapisid` → an error that says which cookie is missing; no request made.
  - `report_play` sends the signed player call with `signatureTimestamp == now/86400 − 3`, then a GET whose query keeps existing params and adds `ver=2`, `c=WEB_REMIX` and a 16-character `cpn`; a `baseUrl` on `https://evil.test` or `https://notyoutube.com` is refused without a request.
  - `status`: history page containing "Turn on your YouTube watch history" → `watch_history == false`; a `logged_in` tracking param of `"0"` → `session_valid == false`.
  - `Debug`/`Display` of `Account` and its errors contain no cookie value.
- [ ] **Step 2: Implement** from `core/account.py` and spec §3.11. Read and write the file with `store::{read_json, write_json}`.
- [ ] **Step 3: Run** `cargo test account` → pass. **Commit** `Add account layer: signing, switching, history`.

---

### Task 7: Track files, cache and downloads

**Files:**
- Create: `src/cache.rs`

**Interfaces:**
- Consumes: `Resolver::{resolve, range, forget}`, `Stream`, `Track`, `store::{read_json, write_json}`.
- Produces:

```rust
pub const CHUNK: u64 = 256 * 1024;
impl TrackFile {                                  // always used as Arc<TrackFile>
    pub fn reader(self: &Arc<Self>, cancel: Arc<AtomicBool>) -> TrackReader;  // Read + Seek + symphonia MediaSource
    pub fn container(&self) -> Container;  pub fn size(&self) -> u64;  pub fn duration_ms(&self) -> u64;
    pub fn progress(&self) -> f32;  pub fn is_complete(&self) -> bool;  pub fn stalled(&self) -> bool;
    pub fn failure(&self) -> Option<String>;
}
pub struct Entry { pub track: Track, pub size: u64, pub pinned: bool, pub last_played: u64 }
impl Cache {
    pub fn open(dir: &Path, limit: u64) -> Result<Arc<Cache>>;
    pub fn track(self: &Arc<Self>, t: &Track, r: &Arc<Resolver>) -> Result<Arc<TrackFile>>; // from disk, in flight, or started
    pub fn download(self: &Arc<Self>, t: &Track, r: &Arc<Resolver>) -> Result<Arc<TrackFile>>; // pinned
    pub fn remove(&self, id: &str) -> Result<()>;  pub fn clear(&self) -> Result<()>;  // clear keeps pinned tracks
    pub fn entries(&self) -> Vec<Entry>;  pub fn used(&self) -> u64;  pub fn set_limit(&self, bytes: u64);
}
```

- Files are `<id>.webm` / `<id>.m4a`; unfinished ones `<id>.part`, deleted at `open`. The index is `index.json`.
- `track` on a live video returns `Err(Unplayable("live"))`; Task 14 handles live before calling it.

- [ ] **Step 1: Failing tests** with `TestServer` serving `tone.webm` as media:
  - `streams_and_becomes_complete`: a reader returns the exact bytes; afterwards the file is on disk without `.part`; a second `track` call makes no request.
  - `reader_position_steers_download`: 5 MB body, server delayed 50 ms per chunk; seek to 4 MB and read; that chunk is requested within the next two requests and the holes are filled afterwards.
  - `same_track_twice_is_one_download`.
  - `refused_mid_file_re_resolves_same_range`: third chunk 403s once → a new player call, the same `Range` again, bytes still exact.
  - `format_change_on_re_resolve_fails_cleanly`: the re-resolve returns another itag or size → `failure()` is set, the reader errors, no mixed bytes are kept.
  - `network_loss_waits_then_continues`: server closed for 2 s, then back → `stalled()` becomes true, the read completes with exact bytes. Retry delays 0.5, 1, 2, 4, then 5 s; give up after 60 s without a byte.
  - `cancel_unblocks_reader_within_200ms`.
  - `drop_stops_download`: dropping the last `Arc` of an unpinned file ends its thread and removes `.part`. A pinned download survives.
  - `lru_evicts_oldest_unpinned`: limit 3 files, a 4th arrives → the least recently played goes; pinned and in-use files stay even over the limit.
  - `broken_index_entry_does_not_lose_the_rest`; `missing_file_drops_its_entry`; a file with no index entry is re-added with its id as title.
  - `plays_offline_after_restart`: reopen `Cache` with the server gone → `track` still succeeds.
  - `rejects_bad_ids`: `../x` → error, nothing is created.
- [ ] **Step 2: Implement.** One downloader thread per file. The file is `set_len` up front and written with `std::os::windows::fs::FileExt::seek_write`; a `Vec<bool>` of chunks behind a `Mutex` + `Condvar` says what is there. The next chunk is the first missing one at or after the last reader position, else the first missing. Readers wait in 100 ms slices, checking `cancel`. This keeps a 10-hour mix off the heap.
- [ ] **Step 3: Run** `cargo test cache` → pass. **Commit** `Add chunked track cache with pinning and LRU`.

---

### Task 8: Decoder and playback engine

**Files:**
- Create: `src/decode.rs`, `src/engine.rs`
- Modify: `src/main.rs` (`--play <videoId>`)

**Interfaces:**
- Consumes: `TrackFile`, `TrackReader`, `Container`.
- Produces:

```rust
impl Decoder {
    pub fn open(make: Box<dyn Fn() -> Box<dyn MediaSource> + Send>, c: Container) -> Result<Decoder>;
    pub fn rate(&self) -> u32;
    pub fn next(&mut self, out: &mut Vec<f32>) -> Result<bool>;   // stereo interleaved; false at the end
    pub fn seek(&mut self, to: Duration) -> Result<Duration>;     // where it landed
}
pub trait Output { fn failed(&self) -> bool; fn play(&self); fn pause(&self); }
pub type OutputFactory = Box<dyn Fn(u32 /*rate*/, rtrb::Consumer<f32>, Arc<Shared>) -> Result<Box<dyn Output>> + Send>;
pub enum Cmd { Load { gen: u64, track: Arc<TrackFile>, at: Duration, play: bool }, Next(Option<(u64, Arc<TrackFile>)>), Play, Pause, Seek(Duration), Volume(f32), Stop }
pub enum Event { Started { gen: u64, duration: Duration }, Position { gen: u64, at: Duration }, Buffering(bool), Ended { gen: u64 }, Failed { gen: u64, why: String } }
impl Engine {
    pub fn spawn(factory: OutputFactory, on: Box<dyn Fn(Event) + Send>) -> Engine;
    pub fn send(&self, c: Cmd);
}
pub fn cpal_output() -> OutputFactory;
```

`Shared` holds atomics: volume bits, frames played, failed flag.

- [ ] **Step 1: Failing decoder tests** on `tone.webm` and `tone.m4a`:
  - Frame totals: 12 s ± 50 ms at 48000 and 44100. Mono input comes out as stereo. The dominant frequency of a middle second is 440 Hz ± 2 (count zero crossings).
  - `seek_lands_on_target`: for targets 0, 0.02, 3, 5, 7.3, 11 and then back to 2 s: landed ≤ target and target − landed ≤ 30 ms, and the time decoded until the end equals `12 s − landed` ± 50 ms.
  - `seek_past_end_is_end`: seeking to 60 s → `next` returns `false`, no error.
  - `seek_after_eof_works`.
- [ ] **Step 2: Implement `decode.rs`.** One `CodecRegistry` with Symphonia's enabled codecs plus `symphonia_adapter_libopus::OpusDecoder`. The seek must be exactly this, because Symphonia overshoots on WebM and cannot seek after EOF:

```text
ask = target − 10 s for WebM, target for M4A
loop:
    reopen the reader (bytes come from the cache file, so this is cheap)
    if ask <= 0: start = beginning; break
    landed = reader.seek(ask); on error or landed > target: ask −= 10 s; continue
    break
drop packets without decoding while packet.pts + packet.dur <= target − 80 ms
decode the rest and discard frames before target   (80 ms is the Opus pre-roll)
```

- [ ] **Step 3: Failing engine tests** with a fake `Output` that drains the ring on a thread at 20× speed, collects samples and can be told to fail:
  - `plays_to_end`: `Started`, rising `Position`s, one `Ended`.
  - `gapless_next`: `Load` A, `Next(B)` at the same rate → `Started{B}` arrives when B's first frame is played, no `Ended{A}` in between, and the total collected is len(A) + len(B) ± 1 packet.
  - `rate_change_reopens_output`: WebM then M4A → the factory is called with 48000, then 44100.
  - `pause_stops_position`; `seek_while_paused_stays_paused`; `volume_zero_is_silent`.
  - `load_during_blocked_read_is_prompt`: the first track's reader blocks forever; a second `Load` starts within 300 ms.
  - `output_failure_reopens_at_position`: the fake fails at 5 s → the factory is called again and the next `Position` is 5 s ± 300 ms. If the factory also fails, retry every second and report `Buffering(true)`.
  - `events_of_old_generation_never_follow_new_started`.
- [ ] **Step 4: Implement `engine.rs`.** An engine thread owns the output and handles commands; a decode thread per loaded track fills an `rtrb` ring of 400 ms. The audio callback only pops, scales by volume and counts frames: no locks, no allocation. A seek or load drops the ring and the stream and builds new ones. `Position` goes out 4 times a second. Pause calls `Output::pause`, so an idle player uses no CPU. `cpal_output` opens the default device with two `f32` channels at the asked rate and sets `failed` from the error callback; the engine also compares the default device's id every second, to follow a changed default.
- [ ] **Step 5: `--play <videoId>`** resolves, plays through the real device, prints the position each second and exits at the end.
- [ ] **Step 6: Run** `cargo test decode engine` → pass; then by ear `cargo run --release -- --play dQw4w9WgXcQ` (Opus) and `BSTsnWoslP4` (AAC): clean sound within 2 s. Add to the live suite: open the real WebM of `dQw4w9WgXcQ` through `Cache`, seek to 100 s, landed within 30 ms (YouTube's cluster layout may differ from ffmpeg's).
- [ ] **Step 7: Commit** `Add native decoder and gapless playback engine`.

---

### Task 9: Player

**Files:**
- Create: `src/player.rs`

**Interfaces:**
- Consumes: everything above.
- Produces:

```rust
#[derive(Clone, Default)] pub struct Snapshot { pub track: Option<Track>, pub index: Option<usize>, pub playing: bool, pub buffering: bool,
    pub position_s: f64, pub duration_s: f64, pub volume: f32, pub shuffle: bool, pub repeat: Repeat, pub message: String, pub live: bool }
impl Player {
    pub fn new(cache: Arc<Cache>, resolver: Arc<Resolver>, account: Arc<Account>, output: OutputFactory, saved: SavedState, changed: Box<dyn Fn() + Send + Sync>) -> Arc<Player>;
    pub fn snapshot(&self) -> Snapshot;
    pub fn with_queue<R>(&self, f: impl FnOnce(&mut Queue) -> R) -> R;   // refreshes prefetch afterwards
    pub fn play_all(&self, tracks: Vec<Track>, start: usize);
    pub fn toggle(&self);  pub fn next(&self);  pub fn previous(&self);  pub fn seek(&self, s: f64);  pub fn set_volume(&self, v: f32);
    pub fn saved(&self) -> SavedState;
}
```

- [ ] **Step 1: Failing tests** with `TestServer` and the fake output:
  - `plays_three_tracks_in_order` without a dead transition (the second track's first frame follows within 300 ms).
  - `next_is_resolved_early_and_buffered_at_10s`: the next track's player call comes after 1 s of play, its first media request not before 10 s; changing the queue re-targets both.
  - `skips_unplayable_with_reason`: the middle track answers `visionos-player-error.json` → the third plays, `message` contains "This video is unavailable".
  - `three_failures_in_a_row_stop`: ten unplayable tracks → exactly 3 are tried, playback stops, the message stays.
  - `offline_does_not_skip`: the server goes away while a track is buffering → `buffering == true`, `index` unchanged. A `Net` failure stops on the same track with a retry on `toggle()`; only `Unplayable` skips.
  - `history_once_per_play_at_min_30s_half`: 200 s track → one report after 30 s of *played* time; 40 s track → after 20 s; seeking forward does not count; repeat-one reports again; signed out → never.
  - `restores_paused_at_position`: a saved state with position 42 → a snapshot at 42, paused, no request until `toggle()`, which then starts at 42.
  - `previous_restarts_after_3s`, otherwise goes back.
  - `rapid_next_plays_only_the_last`: 5 calls to `next()` within 50 ms → one `Started`, for the final track.
- [ ] **Step 2: Implement.** State sits behind one `Mutex`; resolving and history run on worker threads tagged with a generation, and a stale generation is discarded. Never hold the lock over I/O. `changed` fires on every visible change, and on positions at most 4 times a second.
- [ ] **Step 3: Run** `cargo test player` → pass. **Commit** `Add player: prefetch, skipping, history, restore`.

---

### Task 10: Main window with search, pages, queue and play bar

**Files:**
- Create: `src/ui/mod.rs`, `src/ui/images.rs`, `ui/playbar.slint`, `ui/tracklist.slint`, `ui/pages.slint`, `scripts/measure.ps1`
- Modify: `ui/app.slint`, `src/main.rs`

**Interfaces:**
- Consumes: `Player`, `Catalog`, `Cache`, `Account`, `Paths`, `Settings`.
- Produces: `ui::run(app: Arc<App>) -> Result<()>`, where `App { player, catalog, cache, account, resolver, settings: Mutex<Settings>, paths }`; `ui::Latest` with `begin(&self) -> u64` and `is_current(&self, u64) -> bool`; `images::Images::get(url: &str, px: u32, done: impl FnOnce(slint::Image))`.

Layout: left sidebar 180 px (Search, Home, Library, Queue, Now playing, Settings); content; play bar 72 px at the bottom with cover, title and artist, previous / play / next, shuffle, repeat, seek slider with times, volume. Track rows are 52 px: cover 36 px, title over artist, album, duration; double-click or Enter plays from there with the list as the queue; the context menu has Play next, Add to queue, Download / Remove download, Go to artist, Go to album. All long lists use `ListView`, which only builds visible rows. Cards are 160 px covers in rows.

- [ ] **Step 1: Failing tests** (plain Rust): `stale_results_are_dropped` (begin A, begin B, finish B, finish A → the model holds B's rows); `format_time` 0 → `0:00`, 208 → `3:28`, 3725 → `1:02:05`; `image_cache_is_bounded` (200 distinct images → at most 120 kept, the oldest dropped); `non_jpeg_bytes_give_placeholder`; back navigation returns to the previous page and its scroll position without a request.
- [ ] **Step 2: Implement search and play bar.** Enter searches; the seven filters are chips and changing one searches again. States: "Searching…", "No results for “…”", and an error text with a Retry button when `retryable()`.
- [ ] **Step 3: Implement home, album, artist, playlist, podcast and queue pages** with Back, "Play all" and "Shuffle". Playlists load `more` when the list nears its end. Home loads on first visit and is kept 30 minutes. In the queue, the current track is marked and rows can be removed.
- [ ] **Step 4: Images.** Four worker threads, requested at drawn size × scale factor by rewriting the googleusercontent size suffix, decoded and resized with `image`, 120 entries. Disk copies are not kept (`shortcut: covers are fetched again after a restart, add a disk cache if that annoys`). Only fetch covers for rows that become visible.
- [ ] **Step 5: Save state** 2 seconds after the last queue or volume change, every 10 seconds while playing, and at exit.
- [ ] **Step 6: Check by hand** (`cargo run --release`): search "Tulus", play, seek both ways, next / previous, open an album, an artist and a playlist, search "米津玄師" and "أم كلثوم" and an emoji title (no empty boxes; if some appear, name a fallback font in `theme.slint`), resize to the minimum, check at 100 % and 150 % scaling, restart and see the queue return.
- [ ] **Step 7: Measure.** `scripts/measure.ps1` starts the release exe with a temporary `NADA_DATA`, waits, sums `WorkingSetPrivate` over the process and its children, and gives CPU over 20 s and the exe size; `-ProcessId` measures a running one instead. Expected: ≤ 40 MB idle after a search. If it is over, reduce the image cache first.
- [ ] **Step 8: Commit** `Add main window: search, pages, queue, play bar`.

---

### Task 11: Library, downloads, account and settings

**Files:**
- Create: `ui/settings.slint`
- Modify: `src/ui/mod.rs`, `ui/pages.slint`

**Interfaces:**
- Consumes: `Cache::{entries, download, remove, clear, used, set_limit}`, `Account`, `Catalog::library`, `Settings`.

- [ ] **Step 1: Failing test** `view_models`: `fn library_sections(signed_in: bool, entries: &[Entry]) -> Vec<Section>` gives Downloads (pinned) and Recently played (unpinned, newest first) always, and Liked songs, Playlists, Albums, Artists only when signed in.
- [ ] **Step 2: Library page** from that function. A download shows its progress in its row and an error with Retry. Downloads work offline and signed out.
- [ ] **Step 3: Account section in Settings.** A multi-line field for the pasted cookie, cleared as soon as it is submitted, with the steps to copy it (DevTools → Network → any request → `Cookie`). Then: name and handle, account switcher when there are two or more, Sign out. Texts:
  - Session refused: "YouTube no longer accepts this sign-in. Paste a fresh Cookie header."
  - History off: "Watch history is off for this account, so plays are not kept. Turn it on at myactivity.google.com/product/youtube."
- [ ] **Step 4: Other settings.** Quality (Best / Data saver); cache folder (typed path, checked to be creatable; existing files stay in the old folder) and limit (256 MB – 50 GB); space used and Clear cache (keeps downloads, says so); proxy (validated by `Http::new`); close to tray; `AboutSlint` for Slint's royalty-free licence, plus version. Quality, limit and tray apply at once; folder and proxy say "Applies after restart".
- [ ] **Step 5: Check by hand:** download a track, disconnect the network, restart, play it. Ask the user to do the signed-in check with their own cookie: play a track for 30 s, then expect `recent_history` to list it (index per spec §3.11).
- [ ] **Step 6: Commit** `Add library, downloads, account and settings`.

---

### Task 12: Lyrics and Now playing

**Files:**
- Create: `src/lyrics.rs`, `ui/nowplaying.slint`
- Modify: `src/ui/mod.rs`

**Interfaces:**
- Produces:

```rust
pub struct Line { pub at_ms: u32, pub text: String }
pub struct Lyrics { pub source: &'static str, pub synced: bool, pub lines: Vec<Line> }
pub fn fetch(yt: &InnerTube, t: &Track) -> Result<Option<Lyrics>>;    // LRCLIB, then captions, then None
pub fn parse_lrc(s: &str) -> Vec<Line>;
pub fn active(lines: &[Line], at_ms: u32) -> Option<usize>;
```

- [ ] **Step 1: Failing tests**
  - `parse_lrc`: `[01:02.50]Hi` → 62500; two stamps on one line give two lines; `[ar:X]` is ignored; the output is sorted; `[1:2]`, an empty string and garbage do not panic.
  - `active`: before the first line → `None`; exactly on a stamp → that line; after the last → the last.
  - LRCLIB request has `artist_name`, `track_name`, `album_name`, `duration` percent-encoded and a generic `User-Agent: nadavoria`; `syncedLyrics` wins over `plainLyrics`; 404 → captions; `instrumental: true` → `None`.
  - Captions: from `visionos-player-captions.json`, the `en` manual track with `&fmt=json3`; `timedtext-json3.json` → first line 1360 ms `la la la`, "second line here" joined on one line, newline-only events dropped; automatic (`kind: asr`) tracks are not used.
- [ ] **Step 2: Implement.** Keep results for the last 20 tracks in memory. When the album makes LRCLIB answer 404, ask once more without it.
- [ ] **Step 3: Now playing page:** large cover, title, artist, and the lyrics to its right (below it under 860 px). The active line is accent-coloured and kept in the middle; clicking a synced line seeks; scrolling by hand pauses following for 4 s. No lyrics → "No lyrics for this track."
- [ ] **Step 4: Check by hand** with a well-known song (synced) and a podcast episode (empty state). **Commit** `Add synced lyrics and Now playing`.

---

### Task 13: Tray, media keys, shortcuts, single instance

**Files:**
- Create: `src/ui/shell.rs`, `ui/tray.slint`, `assets/icon.ico`, `assets/icon.png`
- Modify: `build.rs`, `src/main.rs`, `src/ui/mod.rs`

**Interfaces:**
- Consumes: `Player`, `Snapshot`, `AppWindow`.

- [ ] **Step 1: Failing test** `media_event_maps_to_player`: a pure `fn action(MediaControlEvent, &Snapshot) -> Option<Action>`: Toggle, Play while playing → `None`, Pause while paused → `None`, Next, Previous, `SetPosition`, `SeekBy` ±, Stop → pause.
- [ ] **Step 2: Tray.** `Tray inherits SystemTrayIcon` with a menu: Play/Pause, Previous, Next, Show, Quit; a click shows the window. Closing the window hides it when `close_to_tray` is set, else quits. The program runs in `run_event_loop_until_quit()`. While hidden, no UI updates are pushed.
- [ ] **Step 3: Media keys** through souvlaki with the window's HWND: title, artist, album, `cover_url` (the thumb), duration, position and state. Check that keys still work after hide → show. If Slint destroyed the window, recreate `MediaControls` on show; if they stop while hidden, minimise instead of hiding.
- [ ] **Step 4: Shortcuts** when no text field has focus: Space toggle, ←/→ seek 5 s, Ctrl+←/→ previous / next, ↑/↓ volume 5 %, Ctrl+F or `/` focus search, S shuffle, R repeat, Esc back.
- [ ] **Step 5: Single instance.** A named mutex `Local\Nadavoria`; a second launch signals a named event `Local\Nadavoria.Show` and exits, the first shows its window. Declared through `extern "system"`; skipped when `NADA_DATA` is set, so tests and a portable copy can run beside it.
- [ ] **Step 6: Icon** in the exe through `winresource`, and in the tray: a simple accent-coloured note on the dark background; legible at 16 px.
- [ ] **Step 7: Check by hand:** close to tray keeps playing; keyboard media keys and the Windows media flyout work with the right cover; headphones unplugged mid-song continue on the speakers; sleep and resume; second launch raises the window; Quit leaves no process. **Commit** `Add tray, media keys, shortcuts, single instance`.

---

### Task 14: Fallback ladder and live streams

**Files:**
- Create: `src/fallback.rs`, `src/live.rs`
- Modify: `src/resolver.rs`, `src/player.rs`, `src/engine.rs`

**Interfaces:**
- Produces: `fallback::YtDlp::find() -> Option<YtDlp>` (PATH), `YtDlp::stream(&self, id: &str, q: Quality, skip_quick: bool, budget: Duration) -> Result<Stream>`, `fallback::Rest { refused(), succeeded(), resting(now) -> bool }`; `live::LiveReader: MediaSource` (not seekable); `Cmd::LoadLive { gen: u64, reader: LiveReader }`.

- [ ] **Step 1: Failing tests, fallback:**
  - `ytdlp-omv.json` → WebM, itag 251, size 6000000, `available_at` 1799999400 awaited with an injected clock, never more than 30 s.
  - The quick run's arguments are exactly those of spec §3.8 with `-J` in place of `-g` (the JSON carries `available_at` and size); a video the player answered "no streams" for skips the quick run; the video id follows `--` as a full `https://www.youtube.com/watch?v=` URL.
  - `Rest`: 3 refusals → rests 2 min, then 4, 8, 16, 30, 30; a success resets. Without yt-dlp the resolver never rests.
  - Quick 30 s + full bounded so the whole resolve stays ≤ 90 s; a timed-out child is killed. Child processes use `CREATE_NO_WINDOW`.
  - The final error is one plain sentence with the player's reason and has no URL.
- [ ] **Step 2: Implement** and call it from `Resolver::resolve` after the direct clients fail with `Refused`, `Net` or "no format", not for `Unplayable` age or region answers.
- [ ] **Step 3: Failing tests, live:** the master playlist picks itag 234, or 233 for data saver (match `/itag/234/` in the URI or the rendition's `GROUP-ID`); the media playlist parses target, sequence and relative URIs; it starts 3 segments from the end; each segment is fetched once across reloads; a reload happens about once per target duration; `#EXT-X-ENDLIST` ends the reader; the ID3 tag at a segment's start is skipped; an encrypted playlist → `Unplayable`; an error never quotes the playlist.
- [ ] **Step 4: Implement `live.rs`** as a thread feeding a bounded buffer (30 s) that `LiveReader` reads as ADTS (Symphonia's `aac` feature includes the ADTS reader). itag 233 is HE-AAC and Symphonia decodes only its LC core, so data saver sounds duller at 22 kHz: accept this and say so in a comment. `Player` sends `LoadLive`, sets `Snapshot.live`, and the bar shows "LIVE" instead of the slider. Pause on a live stream stops; play rejoins the live edge. Live is never cached or prefetched.
- [ ] **Step 5: Check by hand:** a 24/7 radio stream found with the Videos filter plays for 5 minutes. Point `Origins.www` at a dead host in a debug run with yt-dlp installed: a track still plays. **Commit** `Add yt-dlp fallback and live streams`.

---

### Task 15: Ship

**Files:**
- Create: `scripts/install.ps1`
- Modify: `README.md`, `CLAUDE.md`, `IMPLEMENTATION_SPEC.md`

- [ ] **Step 1: `install.ps1`** copies the exe to `%LOCALAPPDATA%\Programs\Nadavoria\` and creates the Start menu shortcut; `-Uninstall` removes both and leaves user data. The bare exe also works as a portable app.
- [ ] **Step 2: Budgets.** With `scripts/measure.ps1`, record the results in the README: idle after a search, playing, hidden and playing, a 10-hour mix after 5 minutes, exe size, start to window. All within Global Constraints; if not, fix before shipping.
- [ ] **Step 3: Full pass** on the release build:

```bash
cargo test && cargo clippy --all-targets -- -D warnings
NADAVORIA_LIVE=1 cargo test --test live
cargo build --release && ./target/release/nadavoria.exe --selftest
```

  Then by hand, spec §8: search → play → queue → next / previous → seek → lyrics → download → restart → offline play. Then 20 songs from one search start to finish without a dead transition.
- [ ] **Step 4: Docs.** README with the exact build, run, install and test commands that were run here, the budgets table, and licences (Slint royalty-free 2.0, Symphonia MPL-2.0, libopus BSD, reference player MIT for fixtures and ported logic). Update `CLAUDE.md` layout and commands; mark `core/` as the frozen Python reference.
- [ ] **Step 5: Fresh clone check:** `git clone` into a temporary folder, `cargo build --release`, start it. **Commit** `Ship: measure, install, docs`.

---

## Left out on purpose

- Podcast resume reports (`videostatsWatchtimeUrl`): the spec makes them optional.
- Radio / autoplay after the queue ends, 5.1 surround, equaliser, Spotify: not in the spec's feature list.
- Editing playlists and likes on the account: the spec only reads the library.
- An MSI or Inno Setup installer: the exe is one file and `install.ps1` makes the shortcut.
- macOS and Linux builds: `seek_write`, the single-instance code and the budgets are Windows-only here.
