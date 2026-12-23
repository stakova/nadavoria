# Nadavoria

YouTube Music streaming core + player UI (research prototype).

- `IMPLEMENTATION_SPEC.md` — agent-executable build contract (protocol, constants, milestones)
- `CLAUDE.md` — agent entry point / repo rules
  Spotify modes, desktop architecture recommendation)
- `reference/` — cloned upstream repo, read-only reference (`docs/streams.md`, `docs/spotify*.md`,
  `docs/architecture/`, `internal/stream/innertube.go`, `internal/youtube/client.go`).
- `core/server.py` — stdlib-only resolver + HTTP API + Range-capable stream proxy.
- `core/account.py` — optional account layer: cookie sign-in (SAPISIDHASH), account check,
  multi-account switch (`X-Goog-AuthUser`), history reporting (`videostatsPlaybackUrl`),
  recent-history lookup.
- `core/smoke.py` — resolver smoke matrix (run when something breaks).
- `core/selftest_auth.py` — offline checks for the account layer (signing formula, parsing,
  ping endpoint, signed-out behaviour).
- `core/web/index.html` — minimal player UI (search, queue, `<audio>`, Sign in, account switcher).
- `research/probe_*.py` — probes that produced the evidence in `RESEARCH.md`.

## Run

```bash
cd /d/Tugas/Project/nadavoria/core
python server.py 8760
# open http://127.0.0.1:8760/
python smoke.py          # resolver smoke test
python selftest_auth.py  # offline account-layer checks
```

Signed-in mode is optional: paste a `Cookie` header from music.youtube.com into the UI (Sign in).
The session file is written to `$NADA_SESSION` if set, else `core/data/session.json`, and is
gitignored. No credentials are stored in this repo.

## Hand-off

The folder is a self-contained git repo for a coding agent: `CLAUDE.md` (entry, rules) →
`IMPLEMENTATION_SPEC.md` (contract + milestones) → `core/` (working PoC to extend).
`reference/` is an untracked read-only reference clone; do not scan it wholesale.

API:
- `GET /api/health`
- `GET /api/search?q=<query>` → YouTube Music songs (title, artist, album, duration, thumb)
- `GET /api/stream/<videoId>` → Range-aware audio proxy (Opus WebM, or AAC-LC MP4)
- `GET /api/auth/status`, `POST /api/auth/cookie`, `POST /api/auth/logout`
- `GET /api/auth/accounts`, `POST /api/auth/account` → which Google account of the session acts (`X-Goog-AuthUser`)
- `POST /api/history/play`, `GET /api/history/recent` → history reporting / verification

## Docs

- `IMPLEMENTATION_SPEC.md` — contract for building the full app (for coding agents)
- `CLAUDE.md` — agent entry point / repo rules
- `RESEARCH.md` — background analysis

## Verified

- The embedded player client (`VISIONOS`, fallback `IOS`) answers signed out with audio-only
  adaptive formats whose URLs are directly playable (no `n` challenge, no PO token).
- `WEB_REMIX` / `TVHTML5` player answers return challenge-protected URLs — never used for audio.
- Full track downloads decode as Opus 48 kHz stereo or AAC-LC; browser `<audio>` plays through
  the proxy with working seeking.
