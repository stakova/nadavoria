"""Nadavoria resolver smoke test.

Run:  python smoke.py [videoId ...]
Default ids are a mix of a standard MV, a topic track and an official music video
(the last one usually has no Opus, to exercise the AAC path).

Prints one line per video: which client answered, itag, bitrate, size, last-byte
check, direct-URL yes/no, and whether the answer carries any ad metadata keys.
Exit code 0 when every video resolved with a playable direct stream.
"""
from __future__ import annotations

import os
import sys
import time
import urllib.parse
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import server  # noqa: E402

DEFAULT_IDS = [
    "dQw4w9WgXcQ",   # standard music video, Opus
    "5F28ye50-Kc",   # Tulus - Teh Hijau, topic track
    "BSTsnWoslP4",   # Queen - Bohemian Rhapsody, official MV (AAC-only in testing)
]


def probe_player(vid: str) -> dict:
    """One raw player call as VISIONOS, for the diagnostics this script prints."""
    visitor = server.get_visitor()
    c = dict(server.VISION)
    c["visitorData"] = visitor
    payload = {
        "context": {"client": c},
        "videoId": vid,
        "playbackContext": {"contentPlaybackContext": {"html5Preference": "HTML5_PREF_WANTS"}},
        "contentCheckOk": True, "racyCheckOk": True,
    }
    return server._post("https://www.youtube.com", "player", payload,
                        server._client_headers(server.VISION, "101", "https://www.youtube.com", visitor))


def main(argv: list[str]) -> int:
    ids = argv[1:] or DEFAULT_IDS
    ok = True
    for vid in ids:
        try:
            rec = server.resolve(vid)
        except Exception as e:
            print(f"{vid}: RESOLVE FAILED: {e}")
            ok = False
            continue
        raw = probe_player(vid)
        ad_keys = [k for k in ("adPlacements", "playerAds", "adSlots") if k in raw]
        try:
            parsed = urllib.parse.urlparse(rec["url"])
            host = parsed.netloc
            has_n = "n" in urllib.parse.parse_qs(parsed.query)
        except Exception:
            host, has_n = "?", None
        last = server._last_byte_ok({"url": rec["url"], "contentLength": rec["size"]})
        # headers-only probe: fetch 1 KB through the named format
        print(f"{vid}: client={rec['client']} itag={rec['itag']} "
              f"mime={rec['mime'].split(';')[0]} bitrate={rec['bitrate']} "
              f"size={rec['size']} host={host} direct={'yes' if not has_n else 'no'} "
              f"lastbyte={'ok' if last else 'FAIL'} adKeys={ad_keys or 'none'} "
              f"title={rec['title'][:40]!r}")
        if last is False or has_n:
            ok = False
    print("RESULT:", "ALL PASS" if ok else "FAILURES")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
