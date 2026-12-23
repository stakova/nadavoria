"""Offline/live checks for the account layer (no session needed).

Run: python selftest_auth.py
"""
import hashlib
import json
import os
import sys
import time
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import account  # noqa: E402


def check(label, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + label + ((" :: " + detail) if detail else ""))
    return ok


def main():
    ok = True

    # 1. SAPISIDHASH formula: SHA1(ts + " " + SAPISID + " " + origin), hex, prefixed SCHEME ts_
    ts = 1700000000
    sap = "abc123"
    origin = "https://music.youtube.com"
    expect = f"SAPISIDHASH {ts}_" + hashlib.sha1(f"{ts} {sap} {origin}".encode()).hexdigest()
    got = account.authorization({"SAPISID": sap}, now=ts, origin=origin)
    ok &= check("authorization() matches SAPISIDHASH spec", got == expect, got[:60])

    # 2. All three cookie names produce three schemes in order
    got3 = account.authorization({"SAPISID": "a", "__Secure-1PAPISID": "b", "__Secure-3PAPISID": "c"},
                                 now=ts, origin=origin)
    ok &= check("three schemes emitted", got3.count("SAPISID") == 3 and "SAPISID1PHASH" in got3
                and "SAPISID3PHASH" in got3)

    # 3. cookie parsing: header form and Netscape form
    hdr = account.parse_cookie_header("Cookie: SAPISID=x1; __Secure-3PAPISID=x3; PREF=hl=en")
    ok &= check("cookie header parsed", hdr.get("SAPISID") == "x1" and hdr.get("PREF") == "hl=en")
    ns = account.parse_cookie_header(".youtube.com\tTRUE\t/\tTRUE\t0\tSAPISID\tx1\n")
    ok &= check("netscape line parsed", ns.get("SAPISID") == "x1")

    # 4. signed headers shape
    h = account._headers(None, "67", "1.20261220.01.00", {"SAPISID": "x1"})
    ok &= check("signed headers", h.get("X-YouTube-Client-Name") == "67" and
                h.get("Cookie") == "SAPISID=x1" and h.get("Authorization", "").startswith("SAPISIDHASH ")
                and h.get("X-Origin") == origin)

    # 5. Live: the playback ping endpoint accepts our query params (anonymous, no history effect)
    resp = account._post("player", {
        "context": account._ctx(), "user": {}, "videoId": "XGTEK1G4K-k",
        "playbackContext": {"contentPlaybackContext": {"signatureTimestamp": int(time.time() // 86400) - 3}},
    }, account._headers(None, "67", account.web_mix_version(), None))
    base = resp.get("playbackTracking", {}).get("videostatsPlaybackUrl", {}).get("baseUrl", "")
    ok &= check("player answer has videostatsPlaybackUrl", bool(base), base[:80])
    if base:
        u = base + "&ver=2&c=WEB_REMIX&cpn=selftestnonce16"
        code = account._get(u, {"User-Agent": account.UA_WEB, "Origin": origin, "Referer": origin + "/"})
        ok &= check("anonymous ping accepted (204)", code == 204, f"HTTP {code}")

    # 6. Session-file behaviour: signed_out leaves a clean state. Runs on a copy of the
    #    real session file, so a working sign-in is never clobbered.
    saved = None
    if os.path.exists(account.SESSION_FILE):
        with open(account.SESSION_FILE, "r", encoding="utf-8") as f:
            saved = f.read()
    try:
        before = account.signed_in()
        account.signed_out()
        ok &= check("not signed in after logout", not account.signed_in(), f"was {before}")
    finally:
        if saved is not None:
            with open(account.SESSION_FILE, "w", encoding="utf-8") as f:
                f.write(saved)
            account._session = {}
            account._load()
        else:
            if os.path.exists(account.SESSION_FILE):
                os.remove(account.SESSION_FILE)
            account._session = {}

    print("RESULT:", "ALL PASS" if ok else "FAILURES")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
