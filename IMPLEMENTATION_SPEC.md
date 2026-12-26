# Nadavoria — Implementation Spec

Audience: an autonomous coding agent (Claude Code / Codex / OpenCode).
Goal: turn the verified resolver prototype in `core/` into a complete desktop music app.

Read this whole file first. Every constant, endpoint and edge case here was measured live
against the public endpoints on 2026-12-23; do not "improve" them from memory or guesswork.

---

## 1. What the app does

Nadavoria is a desktop music player that plays YouTube Music's catalog through YouTube's own
InnerTube API (the same API family the official clients use). Metadata comes from the YouTube
Music web client; audio comes from the embedded player client, which returns audio-only adaptive
formats whose URLs are playable as given (no `n` signature challenge, no PO token). Playback
happens in a local stream proxy so the UI can use a plain `<audio>` element with seeking.

Nothing about the flow requires a Google account, an API key, cookies, or a login. Everything
below was verified signed out from a residential IP.

---

## 2. What already exists (do not rewrite from scratch)

```
core/server.py          stdlib Python 3: catalog search + resolution + Range proxy + /api/health
core/web/index.html     minimal player UI: search -> queue -> <audio>
research/probe_*.py     raw probes used to derive the constants
```

`core/server.py` is the working baseline. Read it before changing anything. It already does:
- WEB_REMIX song search with correctly computed `clientVersion`
- VISIONOS -> IOS resolution with visitor caching (6 h) and visitor reset on bot-check
- format filtering (Opus 251 preferred, AAC-LC 140 fallback, 139 excluded, DRC/DRM/OTF excluded)
- Range-aware proxy with one re-resolve on upstream failure
- `GET /api/health`, `GET /api/search?q=`, `GET /api/stream/<videoId>`

Run it: `cd core && python server.py 8760` then open `http://127.0.0.1:8760/`.

---

## 3. Non-negotiable protocol contract

### 3.1 Two client identities, never mixed

| Use | Origin | Client | Header id | Version |
|---|---|---|---|---|
| Catalog (search, browse, next, lyrics, etc.) | `https://music.youtube.com` | `WEB_REMIX` | `67` | `"1." + UTC(now - 3 days).strftime("%Y%m%d") + ".01.00"` |
| Audio resolution | `https://www.youtube.com` | `VISIONOS` | `101` | `1.02` (constant) |
| Audio resolution fallback | `https://www.youtube.com` | `IOS` | `5` | `20.10.4` (constant) |

Rules:
- The player endpoint must be called **only** with `VISIONOS` or `IOS`. Do not call it with
  `WEB_REMIX`, `TVHTML5`, `ANDROID_VR`, `ANDROID_MUSIC` or `WEB`; those return either
  challenge-protected URLs or a login requirement.
- Never attach cookies or an auth session to the player request. It is always anonymous, with
  its own `visitorData` that is never derived from an account.
- `WEB_REMIX` version must be recomputed per process start (or per request); a hardcoded date
  goes stale.

### 3.2 VISIONOS client descriptor (exact)

```
clientName     VISIONOS
clientVersion  1.02
deviceMake     Apple
deviceModel    RealityDevice17,1
osName         visionOS
osVersion      26.5.23O471
userAgent      Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15
hl             en
timeZone       UTC
utcOffsetMinutes 0
visitorData    <from visitor_id, same descriptor>
```

IOS fallback descriptor (exact):
```
clientName IOS | clientVersion 20.10.4 | deviceMake Apple | deviceModel iPhone16,2
osName iPhone | osVersion 18.3.2.22D82
userAgent com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)
hl en | timeZone UTC | utcOffsetMinutes 0
```

### 3.3 Requests

Visitor:
```
POST https://www.youtube.com/youtubei/v1/visitor_id?prettyPrint=false
headers: Content-Type: application/json, User-Agent: <client UA>,
         Origin: https://www.youtube.com,
         X-YouTube-Client-Name: 101, X-YouTube-Client-Version: 1.02
body: {"context": {"client": <VISIONOS descriptor>}}
-> responseContext.visitorData   (about 450 chars)
```

Player:
```
POST https://www.youtube.com/youtubei/v1/player?prettyPrint=false
headers: same as above plus X-Goog-Visitor-Id: <visitorData>
body: {
  "context": {"client": <VISIONOS descriptor + visitorData>},
  "videoId": "<11-char id>",
  "playbackContext": {"contentPlaybackContext": {"html5Preference": "HTML5_PREF_WANTS"}},
  "contentCheckOk": true,
  "racyCheckOk": true
}
```

Catalog search (songs):
```
POST https://music.youtube.com/youtubei/v1/search?prettyPrint=false
headers: X-YouTube-Client-Name: 67, X-YouTube-Client-Version: <computed>,
         Origin/Referer: https://music.youtube.com,
         User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36
body: {
  "context": {"client": {"clientName": "WEB_REMIX", "clientVersion": <computed>, "hl": "en", "gl": "US"}},
  "query": "<text>",
  "params": "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D"
}
```

Other filters (same endpoint, different `params`):
- videos `EgWKAQIQAWoKEAkQChAFEAMQBA%3D%3D`
- albums `EgWKAQIYAWoKEAkQChAFEAMQBA%3D%3D`
- artists `EgWKAQIgAWoKEAkQChAFEAMQBA%3D%3D`
- playlists `EgeKAQQoAEABagoQCRAKEAUQAxAE`
- podcasts `EgWKAQJQAWoKEAkQBRAKEAMQBA%3D%3D`
- episodes `EgWKAQJIAWoKEAkQBRAKEAMQBA%3D%3D`

### 3.4 Parsing WEB_REMIX search songs

Path:
`contents.tabbedSearchResultsRenderer.tabs[0].tabRenderer.content.sectionListRenderer.contents[].musicShelfRenderer.contents[].musicResponsiveListItemRenderer`

- videoId: `playlistItemData.videoId`
- title: `flexColumns[0].musicResponsiveListItemFlexColumnRenderer.text.runs[].text`
- byline: `flexColumns[1]...text.runs[]`, joined = `"Artist • Album • m:ss"`. Split on `•`.
  First part = artist, next part(s) = album, a part matching `^\d+:\d{2}(?::\d{2})?$` = duration.
- plays: `flexColumns[2]` runs.
- thumbnails: `thumbnail.musicThumbnailRenderer.thumbnail.thumbnails[-1].url`

Never parse the duration from the last column; it holds the play count.

### 3.5 Format selection (apply in this order)

1. Only entries in `streamingData.adaptiveFormats` whose `mimeType` starts with `audio/`.
2. Reject any entry where: `isDrc` truthy; `drmFamilies` non-empty; `type` is
   `FORMAT_STREAM_TYPE_OTF`; `targetDurationSec` non-zero; `audioChannels` > 2;
   `spatialAudioType` non-empty; `url` missing; `n` present in the `url` query string;
   `approxDurationMs` is positive and < half of the video length.
3. Prefer `audio/webm` with `codecs="opus"`; highest `bitrate` → itag 251 (then 250, 249).
   Data-saver mode selects the lowest-bitrate Opus instead.
4. If no Opus passes, use `audio/mp4` with `codecs="mp4a.40.2"` (itag 140).
   Some official music videos expose only itag 139 and 140 — pick 140.
5. Never select itag 139 (HE-AAC, `mp4a.40.5`) — the app's decoder does not handle it.
6. Audio-track selection: prefer the original track (`audioTrack.id` language prefix before `.`).
   Avoid audio descriptions unless explicitly requested.

### 3.6 Visitor lifecycle

- One visitor per process, cached 6 hours, in memory only.
- On `playabilityStatus.status == "LOGIN_REQUIRED"` whose `reason` contains `not a bot`:
  drop the visitor, fetch a new one, retry the same video once.
- After any successful answer, keep `responseContext.visitorData` if present (it may differ).
- Concurrent resolves must share one in-flight visitor request (single-flight), so 20 parallel
  track lookups don't create 20 visitors.

### 3.7 Playback hygiene (must implement before shipping)

1. **Last-byte check** before handing a URL to the player:
   `GET <url>` with `Range: bytes=<contentLength-1>-<contentLength-1>`; expect 206. Some visitors
   are only served the first minute and 403 the rest; a last-byte check catches that at resolve
   time instead of mid-song. On a refusal: drop the visitor, re-fetch it, resolve once more.
   Implemented in `core/server.py:_last_byte_ok` + `resolve()` (retries each client twice, resetting
   the visitor on failure).
1b. **Always use a Range request upstream.** A googlevideo reply with NO `Range` header is
   throttled (~30 KB/s measured: 1 MB in 30 s), while `Range: bytes=0-` returns the same file at
   ~6 MB/s. So the proxy always sends `Range: <client's range or bytes=0->` and translates a 206
   back to 200 when the client asked for no range (strip `Content-Range`). Without this a full
   download appears to hang.
2. **Expiry**: read `expire` from the URL query (unix seconds; default now + 6 h). Cache resolved
   streams keyed by `<videoId>` and drop the entry 30 minutes before `expire`.
3. **Mid-play 403**: if the upstream refuses while the client is receiving a byte range, resolve
   again and resume the same range. Never restart the track from zero unless the range is 0-.
4. **Media host failover**: `googlevideo.com` URLs arrive with several hostnames / `c=` variants.
   If a host does not connect within 3 s (TLS included), try the next one. Remember dead hosts
   for 10 minutes.
5. **Backoff**: 3 refusals in a row → reset visitor, retry once, then pause the direct path for
   2 minutes, doubling to a 30-minute ceiling, until a resolve succeeds.

> Measured 2026-12-24: about 3 of 10 visitors are served only the start of a file as VISIONOS, and IOS
> was never served a whole one (0 of 20). The app therefore asks VISIONOS, IOS, then VISIONOS up to four
> times more, each with a new visitor.

### 3.8 Fallback ladder (when the direct path fails)

- Quick yt-dlp run (no JavaScript runtime needed):
  `yt-dlp --extractor-args "youtube:player_client=visionos;skip=hls,dash" -f "bestaudio" -g <url>`
- Full yt-dlp run (default clients + a JS runtime: Deno, Node, Bun or QuickJS) when the quick run
  fails, or when the player answer says the video has no streams for this client
  (made-for-kids content), or to find 5.1 surround.
- Honour `available_at` from yt-dlp's output: YouTube refuses the URL until that timestamp (up to
  30 s); sleep until then instead of retrying the request.
- Bound a track's resolve to ~90 s total; surface the plain-text reason when everything fails.

### 3.9 Live streams

- Player answer with `videoDetails.isLive` → use `streamingData.hlsManifestUrl`.
- Fetch master, pick audio rendition itag 234 (AAC-LC 44.1 kHz) or 233 (data saver).
- Start 3 segments behind the live edge; reload the media playlist about once per target
  duration; fetch each segment once.
- Never cache a live stream, never expose seeking.

### 3.10 What the app must NOT do

- No decryption, no DOM scraping, no client-side blocking. The adapter only consumes the
  audio-only adaptive formats returned by the embedded player client.
- Do not send the user's session to the player endpoint.
- Do not log full media URLs (they embed the user's IP) — log only host + itag + expiry.

### 3.11 Account sign-in and history reporting (already implemented in `core/account.py`)

Audio stays anonymous (VISIONOS/IOS); the account session is used only for catalog/personal
endpoints and history reporting. This is exactly what the reference implementation does, and why
the two can coexist: `docs/streams.md` says the audio route never carries cookies.

**Signing in.** Import a `Cookie:` header line (or Netscape `cookies.txt`) from a browser signed
in to `music.youtube.com`. Required cookie: one of `SAPISID`, `__Secure-1PAPISID`,
`__Secure-3PAPISID`. Verify by calling `account/account_menu` signed; parse
`actions[0].openPopupAction.popup.multiPageMenuRenderer.header.activeAccountHeaderRenderer.accountName`.
If the name is empty, reject the session. Persist to
`os.environ.get("NADA_SESSION")` if set, else `core/data/session.json` — both gitignored; never
log values, never commit them, never put them in `TESTDATA/`. The repo you were handed contains
no credentials; for the signed-in live check ask the user to paste a fresh `Cookie` header into
the UI (Sign in) or `POST /api/auth/cookie`.

**Multi-account sessions: `X-Goog-AuthUser` is the account index.** A browser session may hold
several Google accounts, numbered from 0 in the order the browser knows them; the cookies do not
say which one the user means. The web page tells it in `ytcfg.SESSION_INDEX`
(`window.ytcfg.data_.SESSION_INDEX`, e.g. `"1"`). Send the chosen index in `X-Goog-AuthUser`; the
account is selected by that header, and `account/account_menu` with index N returns that account's
name. Enumerate them (`core/account.py:list_accounts`) by asking index 0..4. Index 0 is often a
Google account that is **not** the one signed in on the YouTube Music page, and its YouTube watch
history may be off, so `browse FEmusic_history` there answers the "Turn on your YouTube watch
history" notifier and empty list even though another index of the same cookies has a full
history. Default is 0; expose a switcher
(`GET /api/auth/accounts` → `{accounts:[{index,name}],current}`, `POST /api/auth/account
{"index":N}`). Store `authUser` in the session file and use it for every signed request
(catalog, history, ping).

**Request signing.** For every signed request send:
```
Cookie: <full cookie header>
Authorization: SAPISIDHASH <ts>_<hex sha1(ts + " " + SAPISID + " " + https://music.youtube.com)>
               SAPISID1PHASH <ts>_<hex sha1(ts + " " + __Secure-1PAPISID + " " + origin)>
               SAPISID3PHASH <ts>_<hex sha1(ts + " " + __Secure-3PAPISID + " " + origin)>
X-Goog-AuthUser: 0
X-Origin: https://music.youtube.com
Origin/Referer: https://music.youtube.com
```
`ts` is unix seconds. Only emit the schemes for cookies actually present. Reference:
`internal/youtube/auth.go:authorization`.

**Recording a play (history).** When a track has played `min(30 s, duration/2)` (the reference's
`countAfter`), call:
1. signed `POST https://music.youtube.com/youtubei/v1/player` (WEB_REMIX client, `user: {}`,
   `videoId`, `playbackContext.contentPlaybackContext.signatureTimestamp = int(now/86400) - 3`).
2. Read `playbackTracking.videostatsPlaybackUrl.baseUrl` — must be `https://*.youtube.com`.
3. Append query `ver=2`, `c=WEB_REMIX`, `cpn=<16-char random nonce>` (keep existing params).
4. `GET` that URL with the same signed headers. Expect HTTP 204. That is precisely what the web
   player sends when a track starts, and it is what lands the play in the account's YouTube Music
   history and feeds home/radios.

**Likes and playlists.** All signed, WEB_REMIX, `POST music.youtube.com/youtubei/v1/<endpoint>`:

| What | Endpoint and body | Answer |
|---|---|---|
| Is a song liked | `next` `{videoId, isAudioOnly: true}` | the first `likeButtonRenderer.likeStatus`: `LIKE`, `INDIFFERENT` or `DISLIKE`. Rows of playlists carry one, too; rows of a search do not |
| Like, take back | `like/like`, `like/removelike` `{target: {videoId}}` | HTTP 200 |
| Playlists to add to | `playlist/get_add_to_playlist` `{videoIds: [id], excludeWatchLater: true}` | `playlistAddToOptionRenderer`s; leave out `LM`, the liked songs |
| New playlist | `playlist/create` `{title, privacyStatus: "PRIVATE", videoIds: [id]}` | `playlistId` |
| Add | `browse/edit_playlist` `{playlistId, actions: [{action: "ACTION_ADD_VIDEO", addedVideoId}]}` | `status`; the entry's `setVideoId` in `playlistEditResults` |
| Take out | the same with `{action: "ACTION_REMOVE_VIDEO", setVideoId, removedVideoId}` | `status` |

A refusal such as a song that is there already is HTTP 200 with `status: "STATUS_FAILED"` and the reason in
`responseText`: check `status`. `setVideoId` is the entry's place (`playlistItemData.playlistSetVideoId` of a row), since
one song can be in a playlist twice. A playlist of one's own has a `musicEditablePlaylistDetailHeaderRenderer` header.
`newHeader` of the answer tells the new number of songs.

**Radio.** Songs like one: `next` `{videoId, playlistId: "RDAMVM" + videoId, isAudioOnly: true}`, WEB_REMIX, sent
**without** the account. Some 50 `playlistPanelVideoRenderer`s, the song itself first. Endless play asks for the radio of
the last song in the queue once it plays, and leaves out what the queue has; of 50, about 35 are new each time.

**Episodes (podcasts).** The reference additionally drips `videostatsWatchtimeUrl` reports
(`cmt`, `st`, `et`, `rt`, `state`, `final`) on the player's schedule so resume-position is stored.
Not yet in the PoC; implement if podcast resume matters.

**Verification.** After reporting a play, `browse` `browseId: "FEmusic_history"` signed and look
for the video id (`/api/history/recent?videoId=`). Also check
`https://music.youtube.com/library/history` (or the YouTube Music app) manually.
Note: history can lag a few seconds to a minute.

**Confirmed end to end (2026-12-23, authUser=1):** `report_play("dQw4w9WgXcQ")` → HTTP 204, and
6 seconds later the signed `FEmusic_history` browse listed `dQw4w9WgXcQ` first. A real
music.youtube.com playback in the browser (same session, SESSION_INDEX=1) appeared at the top too.
The real web player posts its reports to `https://music.youtube.com/api/stats/playback|atr|watchtime`
(same query family: `cpn`, `ver=2`, `cmt`, `rt`, `st`, `et`, `docid`, `el=detailpage`), while the
signed `player` answer's `playbackTracking.videostatsPlaybackUrl` (`s.youtube.com/api/stats/playback`)
works equally — the verified ping above used the latter.

**Prerequisite: the account's YouTube watch history must be ON.** When it is paused/off, YouTube
accepts the ping (HTTP 204) but keeps nothing, and the `FEmusic_history` answer carries a
`musicNotifierShelfRenderer` reading "Turn on your YouTube watch history to keep personalized
music up to date." Detect it: `core/account.py:history_enabled()` returns False when that string
is present. Surface it in the UI (`/api/auth/status` → `watchHistory: false`) and tell the user to
turn it on at https://myactivity.google.com/product/youtube (or YouTube app → Settings → Manage
all history → YouTube History → Turn on). Re-check after enabling.

**Important.** Playback audio must still resolve through the anonymous VISIONOS/IOS path even
while signed in (a signed-in player request returns fewer streams). Only catalog calls and the
history ping carry the session.

### 3.12 Lyrics sources (`src/lyrics.rs`)

Asked in this order; the first that has words wins. All without an account, as `Nadavoria/<version>`,
and with 6 s for each request to 1 and 3-5. 401 (not in its cache), 404 and 429 mean "ask the next one".

| # | Source | Request | Taken when |
|---|---|---|---|
| 1 | Unison | `unison.betterlyrics.org/lyrics?v=<videoId>` | it has the video; TTML, LRC or plain |
| 2 | The song's lyrics, moved | song search, then 3-5 for that song, then the video's captions | the track has no album, so it may be a video; see below |
| 3 | Better Lyrics (Apple TTML) | `api.betterlyrics.org/getLyrics?s=&a=&al=&d=` | `<body dur>` is within 2 s of the track |
| 4 | Better Lyrics (QQ's QRC) | `api.betterlyrics.org/qq/getLyrics?s=&a=&al=&d=` | `[ti:]` names the same song, not a live version |
| 5 | LRCLIB | `lrclib.net/api/search`, then `/api/get` when none is as long | within 2 s; the sheets vote on the first line's time |
| 6 | YouTube captions | player answer, `fmt=json3` | people wrote them (not `kind=asr`) |
| 7 | YouTube Music's tab | `next` -> `browse` of `MPLY…` (WEB_REMIX) | plain words, no times |

- Videos have intros and scenes in between ("o,Tuan": 11.7 s), and LRCLIB has copies of the song's times
  under the video's length. `src/lyrics/fit.rs` pairs the words of the song's lyrics with the words of the
  video's captions, a machine's (`kind=asr`) first, and moves each line by the median of the 7 heard lines
  around it. Too few heard: they are taken unmoved only when name and length are the song's.
- `SaveTime` in QRC is no length: it is a date for some songs. Better Lyrics' `/kugou/getLyrics` is not
  used: it gave another song for the "Yellow" video, and its answer does not name the song.
- Unison's licence is for people, for projects that are not sold, and for open-source apps; from
  7 February 2027 it wants "Lyrics from Unison" and the submitter's name, both linked. Take it out of
  `LADDER` before selling the app or publishing it without its source.
- Never send a cookie to a lyrics host, and never call Unison's write endpoints.
- `nadavoria --lyrics <artist and song>` prints what is found.
- Romaji (`src/romaji.rs`): `lindera` splits a line into words, and its IPADIC dictionary knows how they are read. It is
  fetched at the first use from `github.com/lindera/lindera/releases/download/v7.4.3/lindera-ipadic-7.4.3.zip`
  (10,519,913 bytes, SHA-256 checked) to `%LOCALAPPDATA%\Nadavoria\ipadic-7.4.3`. The crate, the address with size and
  hash, and the folder's name change versions together.

---

## 4. Target architecture

**Decided 2026-12-24: one native Rust process.** No webview, no sidecar, no local HTTP server.
Measured idle, a Slint window took 6.9 MB in one process against 101 MB in seven for WebView2.
The plan is `docs/superpowers/plans/2026-12-24-nadavoria-native-rust.md`; its "Departures from the spec" table wins
over §4–§6 and §8 below, which stay as the feature list. §3 is binding as written.

- §4.1 no longer applies: no port is opened.
- §4.2 routes became Rust functions (`catalog`, `account`, `resolver`, `cache`, `lyrics`).
- §4.3 `<audio>`, browser storage and `mediaSession` became the cpal engine, JSON files and SMTC.

### 4.1 Security of the sidecar

- Bind to `127.0.0.1` only, random port chosen at start.
- Generate a per-run random token at start; print it to stdout; pass to the shell.
- Require `Authorization: Bearer <token>` on every `/api/*` route except `/api/health`.
- Reject requests whose `Origin`/`Referer` is not the shell's local origin.
- `GET /api/stream/<id>` accepts only `[A-Za-z0-9_-]{6,16}` and only `Range`-style GET/HEAD.

### 4.2 API contract (extend `core/server.py`)

| Route | Method | Returns |
|---|---|---|
| `/api/health` | GET | `{"ok":true,"service":"nadavoria-core","visitor":bool,"cached":n}` |
| `/api/auth/status` | GET | `{"signedIn":bool,"name":"","handle":"","authUser":0,"watchHistory":bool}` |
| `/api/auth/cookie` | POST | `{"cookie":"<Cookie header>"}` → signs in, returns name or 400 error |
| `/api/auth/logout` | POST | clears `core/data/session.json` |
| `/api/auth/accounts` | GET | `{"accounts":[{"index":0,"name":"..."}],"current":0}` — Google accounts of the session |
| `/api/auth/account` | POST | `{"index":1}` → switch which account requests act as (X-Goog-AuthUser) |
| `/api/history/play` | POST | `{"videoId":"..."}` → `{"reported":true,"status":204}` or `{"reason":"not signed in"}` |
| `/api/history/recent?videoId=` | GET | `{"ids":[...],"found":bool}` from `FEmusic_history` (signed in) |
| `/api/search?q=&filter=songs` | GET | `{query, filter, results:[track]}` |
| `/api/home` | GET | shelves from `music.youtube.com/youtubei/v1/browse` (`FEmusic_home`) |
| `/api/album/<id>` | GET | `{title, artist, year, tracks:[track]}` |
| `/api/artist/<id>` | GET | `{name, topTracks:[track], albums:[...]}` |
| `/api/playlist/<id>` | GET | `{title, tracks:[track]}` |
| `/api/lyrics?videoId=` | GET | `{source, synced:bool, lines:[{t,text}]}` |
| `/api/stream/<videoId>` | GET | 206 audio bytes; sets `Content-Type: audio/webm` or `audio/mp4`, `Content-Range`, `Accept-Ranges` |
| `/api/resolve?videoId=` | GET | `{videoId, itag, bitrate, durationMs, expiresAt, host}` for prefetch (no audio) |

`track` object:
```json
{"videoId":"XGTEK1G4K-k","title":"Siapa Di Hati Mu","artist":"Rahmat",
 "album":"Memori Hit - Rahmat & Ekamatra","durationSec":333,"length":"5:33",
 "plays":"60M plays","thumb":"https://...","url":"https://music.youtube.com/watch?v=XGTEK1G4K-k"}
```

Errors: JSON `{"error":"...","retryable":true|false}` with HTTP 502 for upstream failures, 400
for bad input, 404 for unknown routes.

### 4.3 Shell requirements (desktop app)

- Native window, dark UI; sidebar nav: Search, Home, Library, Queue, Now playing.
- Audio element (`preload="auto"`), persistent queue (localStorage/IndexedDB), shuffle/repeat.
- Prefetch: resolve next track's stream 1 s into the current track; start buffering it 10 s in.
- `navigator.mediaSession` metadata + action handlers (play/pause/prev/next/seek) for OS media keys.
- Download/offline cache: exactly the bytes fetched from `/api/stream/<id>` saved as
  `<videoId>.webm` / `.m4a`. Re-resolve on 403; cap cache size with LRU eviction.
- Settings: quality (best / data saver), cache folder, cache size, proxy.
- Optional lyrics panel (right side), full-screen Now playing with large cover + lyrics.
- Tray icon with play/pause/next; launch shortcut.
- All network calls go through `http://127.0.0.1:<port>`; the frontend never sees the token in
  logs and never calls youtube.com directly.

Shell choice guidance:
- **Tauri v2** (Rust + system WebView2/WebKitGTK): smallest install, WebView2 plays WebM/Opus and
  MP4/AAC natively. Nice to have: spawn the Python sidecar from Rust, or have the shell launch
  `python core/server.py`.
- **Electron**: fastest path, identical on all platforms, ~150 MB RAM. Only if Tauri build tooling
  is unavailable on the machine.
- Do **not** use a `<video>` element or embed a YouTube page. The `<audio>` element plus the range
  proxy is sufficient.

---

## 5. Milestones (execute in order, commit after each)

> Superseded by the tasks of the native plan (§4). Kept for the acceptance criteria.

> Account layer status: `core/account.py` already implements cookie sign-in (SAPISIDHASH),
> account verification, `report_play` (videostatsPlaybackUrl ping) and `recent_history`.
> `core/selftest_auth.py` passes offline. The signed-in **live** check needs the user's
> `music.youtube.com` cookie: sign in via the UI button or `POST /api/auth/cookie`, play a track
> 30 s, then confirm `/api/history/recent?videoId=<id>` returns `found: true`.


### M0 — Freeze the baseline (30 min)
- Read `core/server.py` fully.
- Add `TESTDATA/` with 3 recorded anonymous `player` and 1 `search` responses (strip `url` values,
  keep `streamingData` structure, `itag`, `bitrate`, `mimeType`, `isDrc`, `drmFamilies`).
- Add `pytest` with fixture-based tests for: format selection, byline parsing, visitor single-flight.
- Acceptance: `python -m pytest core/tests -q` passes offline.

### M1 — Harden the resolver (2–3 h)
- Move resolve logic to `core/resolver.py`; keep `server.py` as HTTP layer.
- Implement §3.7 items 1–4: last-byte check, expiry, 403 re-resolve, host failover, backoff.
- Add `--selftest` mode: resolve 3 known video ids, print status per stage.
- Acceptance: `python core/server.py --selftest` prints OK for all stages with a real video id;
  unit tests cover the refusal and reset paths with fixtures.

### M2 — API surface (2 h)
- Add `/api/home`, `/api/album/<id>`, `/api/artist/<id>`, `/api/playlist/<id>`, `/api/resolve`.
- Implement bearer token + loopback binding (§4.1).
- Acceptance: `curl -H "Authorization: Bearer <token>" .../api/album/MPREb_FhFNL0RYk0k` returns a
  track list with titles and durations; health without token still works.

### M3 — Web frontend against the core (3 h)
- Replace `core/web/index.html` with a multi-view player (search, album/artist pages, queue,
  now playing, settings).
- Prefetch + MediaSession (§4.3).
- Acceptance: play a 20-song search result start-to-finish without a dead transition; seeking
  backwards and forwards during playback works; next track starts within 300 ms of the current
  ending.

### M4 — Desktop shell (3–5 h)
- Scaffold `shell/` (Tauri v2 or Electron), spawn or embed the core, open the UI at the random
  port, tray + media keys.
- Build a Windows installer/portable binary into `shell/dist/`.
- Acceptance: launch the built app with no terminal; playback works; closing the window to tray
  keeps audio; installer is under 60 MB (Tauri build).

### M5 — Lyrics (1–2 h)
- `/api/lyrics?videoId=` using LRCLIB first
  (`https://lrclib.net/api/get?artist_name=&track_name=&album_name=&duration=`), then plain
  YouTube captions as a fallback (`streamingData` captions list).
- Sync display against `audio.currentTime`.
- Acceptance: a known track shows scrolling synced lyrics; a track with no lyrics shows a clean
  empty state.

### M6 — Offline cache & downloads (2–3 h)
- Save raw bytes from `/api/stream/<id>`; index in a JSON manifest; LRU eviction over a configured
  size; UI actions for download / remove / clear.
- Acceptance: with network disabled (mock by pointing the core at a dead upstream), a downloaded
  track still plays from disk; manifest survives restart.

### M7 — Polish & ship (variable)
- Playlists, shuffle/repeat, keyboard shortcuts, settings (quality, proxy, cache size).
- README with build + run instructions; `IMPLEMENTATION_SPEC.md` kept accurate.
- Acceptance: fresh clone → build → run, documented commands work on Windows.

---

## 6. Testing strategy

> Now `cargo test` offline, `NADAVORIA_LIVE=1 cargo test --test live`, and
> `nadavoria --selftest` in place of pytest and `core/smoke.py`.

- **Offline (default CI)**: fixture tests only. No network. Fixtures are recorded JSON responses
  with media URLs removed.
- **Live (opt-in)**: `NADAVORIA_LIVE=1 python -m pytest core/tests/test_live.py -q`, covering:
  search returns ≥ 10 tracks; resolve a known video id; last-byte check 206; full stream returns
  matching Content-Length; Range 0-1023 yields exactly 1024 bytes.
- **Smoke script** `core/smoke.py` (already present, `python core/smoke.py`): prints one line per
  video with client, itag, mime, bitrate, size, host, direct-URL yes/no, last-byte check and
  `adKeys`. Verified 2026-12-23: dQw4w9WgXcQ → VISIONOS itag 251, 5F28ye50-Kc → 251,
  BSTsnWoslP4 → itag 140 AAC (official MV), all direct + last-byte ok.
- **Git**: the folder is a git repo; commit after each milestone. Session files and build output
  are gitignored.

---

## 7. Known pitfalls (learned the hard way)

1. `python3` does not exist on this box; use `python`.
2. Do not pass `/d/...` paths to Windows binaries; use `D:/...`.
3. Never reuse a `visitorData` across a failed bot-check — fetch a new one.
4. `WEB_REMIX` search needs the computed version string; a stale date returns fewer results or
   an empty shelf.
5. Duration lives in the byline column, not the last column.
6. Some tracks return only AAC (140). Do not fall back to 139; either use 140 or hand off to yt-dlp.
7. Do not log the media URL (it carries the client IP); log host, itag, bitrate, expiry only.
8. When adding new catalog endpoints, fetch the real web page's request for that endpoint once and
   copy its `browseId`/`params` values; do not invent them.
9. If a resolve succeeds but the `<audio>` element errors, check the response Content-Type and
   Range handling before blaming the format.
10. A full download that "hangs" is almost always the Range-less throttling in §3.7 item 1b:
   googlevideo serves a no-Range reply at ~30 KB/s. Always send a Range upstream.
11. History silently not recording? Check the account index first (§3.11). Index 0 can be a
   different Google account than the one the browser uses (page `ytcfg.SESSION_INDEX`). Compare
   `GET /api/auth/accounts` names, switch with `POST /api/auth/account`, then check
   `watchHistory` in `/api/auth/status` before blaming the ping.

---

## 8. Definition of done

- `nadavoria --selftest` passes.
- `cargo test` passes offline; the live suite passes with `NADAVORIA_LIVE=1`.
- The built desktop app: search → play → queue → next/prev → seek → lyrics → download → restart
  with cached track plays offline.
- `src/ui/` makes no network calls of its own to YouTube (thumbnails aside).
- README documents the exact build commands that were actually run on this machine.
