# CLAUDE.md — Nadavoria

Desktop music player for YouTube Music. The resolver prototype is done and verified; your job is
to turn it into the full app.

**Read `IMPLEMENTATION_SPEC.md` before touching code.** It holds the exact client descriptors,
endpoints, parsing paths, format rules, edge cases and the milestone list. Do not re-derive
constants from memory.

## Environment

- Windows 11, Git Bash (MinGW64) — not WSL, not Linux. Use `/d/...` in shell, `D:/...` for
  anything a Windows binary consumes.
- `python` is 3.14 (use `python`, not `python3`). Node 26 / npm 11, Go 1.27, Rust 1.98 available.
- Work in `D:/Tugas/Project/nadavoria`. Deliverables stay in the project; never write to Desktop.

## Layout

```
core/server.py            working resolver + Range proxy + /api/health (extend this)
core/web/index.html       throwaway player UI; replace with the real frontend
research/probe_*.py       raw probes, useful when the client fingerprint changes
reference/                 read-only Go reference implementation
RESEARCH.md               background analysis
IMPLEMENTATION_SPEC.md    the contract — single source of truth
```

Run baseline: `cd core && python server.py 8760` then `http://127.0.0.1:8760/`.

## Rules

1. Audio resolution uses the `VISIONOS` client id/101 (fallback `IOS` id/5) against
   `https://www.youtube.com/youtubei/v1/player`, anonymous, with its own `visitorData` from
   `/youtubei/v1/visitor_id`. Catalog uses `WEB_REMIX` id/67 against `music.youtube.com`.
   Never swap them.
2. Never log or commit a media URL. Redact `url` fields in `TESTDATA/` fixtures.
3. Implement resolver rules in spec §3.7 (last-byte check, expiry, 403 re-resolve, host failover,
   backoff) before building UI.
4. Every endpoint goes through the loopback core on `127.0.0.1` with a per-run bearer token;
   the frontend never talks to youtube.com directly.
5. Work milestone by milestone from spec §5. Commit after each. Run `python -m pytest` before
   each commit; the live suite is gated on `NADAVORIA_LIVE=1`.
6. When something breaks after a YouTube-side change, run `core/smoke.py` first: it prints which
   client answered, the chosen itag/bitrate, and whether the last-byte check passed.
7. Account layer: `core/account.py`. Audio stays anonymous (VISIONOS/IOS) even when signed in;
   the session only powers signed catalog calls and history reports
   (`playbackTracking.videostatsPlaybackUrl` ping, `ver=2&c=WEB_REMIX&cpn=`). Never leak cookie
   values into logs or files other than `core/data/session.json`. See spec §3.11.
8. Multi-account sessions: the account is chosen by `X-Goog-AuthUser` (0..N), not by the cookies.
   Ask `/api/auth/accounts` for the list and `/api/auth/account` to switch; the browser's own page
   says which index it uses in `ytcfg.SESSION_INDEX`. History pings go to the selected index only.
