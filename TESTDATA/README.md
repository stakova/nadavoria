# TESTDATA

Synthetic fixtures for the offline test suite. They are written by hand (see the shapes in the
tests and `src/parse.rs`) and deliberately contain placeholder values only:

- IDs, names and numbers are made up (`vid00000001`, `Test Song One`, `Artist One`, ...).
- Media hosts are placeholders (`{{media}}`, `{{timedtext}}`, `{{expire}}`), expanded by
  `src/testserver.rs` in tests. Never put a real media URL here.

`tone.webm` and `tone.m4a` are 12 s of a generated 440 Hz sine wave, `tone-mono.webm` is 1 s of
it, and `tone.aac` its first 3 s as bare AAC frames (generated with ffmpeg; regenerate with the
commands in `scripts/` if needed).

Files:

- `search-*.json` — search shelves: songs, albums, artists, playlists, podcasts, episodes.
- `album.json`, `artist.json`, `playlist.json`, `podcast.json` — page shapes.
- `home.json` — two shelves plus a continuation token.
- `account-menu-premium.json` — signed-in account menu (`account/account_menu`).
- `visionos-player*.json` — player answers: normal, DRC pair, dubbed audio tracks, age gate,
  bot check, error, live manifest, captions list.
- `timedtext-json3.json` — caption events for the captions fallback.
- `ytdlp-omv.json` — a minimal yt-dlp JSON answer (one `webm/opus` format).
- `themes/*.theme` — themes as they are fetched, built by `tools/build.py` of the repository `nadavoria-themes`.
