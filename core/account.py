"""Signed-in YouTube Music session for Nadavoria core.

Adds an optional account layer on top of the anonymous catalog/audio path:

  * cookie import (a `Cookie:` header line or a Netscape cookies.txt)
  * SAPISIDHASH request signing, the same scheme music.youtube.com's own pages use
  * account check (`account/account_menu`)
  * history reporting: the player response's `playbackTracking.videostatsPlaybackUrl`
    is pinged with `ver=2&c=WEB_REMIX&cpn=<nonce>`, exactly what the web player does
    when a track starts, so the play lands in the account's YouTube Music history.

The audio path is untouched: streams are still resolved anonymously (VISIONOS/IOS),
because YouTube serves fewer streams to a signed-in request.
"""
from __future__ import annotations

import hashlib
import json
import os
import secrets
import threading
import time
import urllib.parse
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
DATA_DIR = os.path.join(HERE, "data")
# Session file lives outside version control; override with NADA_SESSION to keep the
# cookies out of the project folder entirely (recommended).
SESSION_FILE = os.environ.get("NADA_SESSION") or os.path.join(DATA_DIR, "session.json")

UA_WEB = ("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
          "(KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36")
ORIGIN = "https://music.youtube.com"

# Cookie names that sign a request, and the scheme each one gets in Authorization.
AUTH_HASHES = (
    ("SAPISID", "SAPISIDHASH"),
    ("__Secure-1PAPISID", "SAPISID1PHASH"),
    ("__Secure-3PAPISID", "SAPISID3PHASH"),
)

_lock = threading.Lock()
_session: dict = {}


# ------------------------------------------------------------------ cookies ---


def parse_cookie_header(text: str) -> dict[str, str]:
    """Parse a Cookie header, a Netscape cookies.txt, or a bare `a=b; c=d` line."""
    cookies: dict[str, str] = {}
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if "\t" in line:  # Netscape cookies.txt: domain, flag, path, secure, expiry, name, value
            parts = line.split("\t")
            if len(parts) >= 7 and ("youtube" in parts[0] or "google" in parts[0]):
                cookies[parts[5]] = parts[6]
            continue
        if line.lower().startswith("cookie:"):
            line = line.split(":", 1)[1].strip()
        for pair in line.split(";"):
            if "=" not in pair:
                continue
            k, v = pair.split("=", 1)
            k = k.strip()
            if k:
                cookies[k] = v.strip()
    return cookies


def cookie_header(cookies: dict[str, str]) -> str:
    return "; ".join(f"{k}={v}" for k, v in cookies.items())


# ------------------------------------------------------------------ signing ---


def authorization(cookies: dict[str, str], now: float | None = None,
                  origin: str = ORIGIN) -> str:
    """Authorization header: one `SCHEME <ts>_<sha1(ts + ' ' + cookie + ' ' + origin)>` per cookie."""
    ts = str(int(now if now is not None else time.time()))
    parts = []
    for name, scheme in AUTH_HASHES:
        value = cookies.get(name)
        if not value:
            continue
        digest = hashlib.sha1(f"{ts} {value} {origin}".encode()).hexdigest()
        parts.append(f"{scheme} {ts}_{digest}")
    return " ".join(parts)


def _auth_user() -> int:
    """Index of the Google account of the session to act as (X-Goog-AuthUser).

    A browser session signed in to several Google accounts numbers them from 0.
    The cookies alone don't say which one the user means: YouTube Music's own page
    tells it in `SESSION_INDEX`. Stored as `authUser` in the session file.
    """
    try:
        return int(_load().get("authUser") or 0)
    except (TypeError, ValueError):
        return 0


def _headers(client: dict, num: str, version: str, signed: dict | None) -> dict:
    h = {
        "User-Agent": (UA_WEB if signed or not client else client["userAgent"]),
        "Origin": ORIGIN,
        "Referer": ORIGIN + "/",
        "Content-Type": "application/json",
        "X-YouTube-Client-Name": num,
        "X-YouTube-Client-Version": version,
    }
    if signed:
        h["Cookie"] = cookie_header(signed)
        auth = authorization(signed)
        if auth:
            h["Authorization"] = auth
        h["X-Goog-AuthUser"] = str(_auth_user())
        h["X-Origin"] = ORIGIN
    return h


def _post(endpoint: str, payload: dict, headers: dict, origin: str = ORIGIN,
          timeout: int = 20) -> dict:
    url = origin + "/youtubei/v1/" + endpoint + "?prettyPrint=false"
    req = urllib.request.Request(url, data=json.dumps(payload).encode(), method="POST")
    for k, v in headers.items():
        req.add_header(k, v)
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read())


def _get(url: str, headers: dict, timeout: int = 20) -> int:
    req = urllib.request.Request(url, method="GET")
    for k, v in headers.items():
        req.add_header(k, v)
    with urllib.request.urlopen(req, timeout=timeout) as r:
        r.read(64)
        return r.status


# ------------------------------------------------------------------ session ---


def _load() -> dict:
    global _session
    with _lock:
        if _session:
            return _session
        try:
            with open(SESSION_FILE, "r", encoding="utf-8") as f:
                _session = json.load(f)
        except (OSError, ValueError):
            _session = {}
        return _session


def _save(data: dict) -> None:
    global _session
    os.makedirs(DATA_DIR, exist_ok=True)
    with _lock:
        _session = data
        tmp = SESSION_FILE + ".tmp"
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(data, f, ensure_ascii=False)
        try:
            os.replace(tmp, SESSION_FILE)
        except OSError:
            pass
    if os.name != "nt":
        try:
            os.chmod(SESSION_FILE, 0o600)
        except OSError:
            pass


def signed_in() -> bool:
    s = _load()
    return bool(s.get("cookies")) and any(k in s["cookies"] for k, _ in AUTH_HASHES)


def cookies() -> dict | None:
    s = _load()
    return s.get("cookies") or None


def signed_out() -> None:
    _save({})


# -------------------------------------------------------------- version/ctx ---


def web_mix_version() -> str:
    return "1." + time.strftime("%Y%m%d", time.gmtime(time.time() - 3 * 86400)) + ".01.00"


def _ctx() -> dict:
    return {"client": {"clientName": "WEB_REMIX", "clientVersion": web_mix_version(),
                       "hl": "en", "gl": "US"}}


def sign_in(cookie_text: str) -> dict:
    """Store cookies, verify the session, list its Google accounts."""
    parsed = parse_cookie_header(cookie_text)
    if not any(k in parsed for k, _ in AUTH_HASHES):
        raise ValueError("no SAPISID cookie found in the pasted text")
    _save({"cookies": parsed, "savedAt": int(time.time())})
    me = whoami()
    if not me.get("name"):
        _save({})
        raise ValueError("YouTube Music did not accept the session (account menu empty)")
    _save({"cookies": parsed, "name": me.get("name", ""), "handle": me.get("handle", ""),
           "authUser": _auth_user(), "savedAt": int(time.time())})
    return me


def list_accounts() -> list[dict]:
    """Every Google account the session is signed in to, by X-Goog-AuthUser index."""
    cs = cookies()
    if not cs:
        return []
    out = []
    for idx in range(0, 5):
        try:
            n = _post("account/account_menu", {"context": _ctx(), "user": {}},
                      _with_auth_user(_headers(None, "67", web_mix_version(), cs), idx))
        except Exception:
            break
        h = (n.get("actions", [{}])[0].get("openPopupAction", {}).get("popup", {})
             .get("multiPageMenuRenderer", {}).get("header", {}).get("activeAccountHeaderRenderer", {}))
        name = "".join(r.get("text", "") for r in (h.get("accountName", {}).get("runs") or [])) or \
               h.get("accountName", {}).get("simpleText", "")
        if not name:
            continue
        out.append({"index": idx, "name": name,
                    "handle": h.get("channelHandle", {}).get("simpleText", "")})
    return out


def _with_auth_user(h: dict, idx: int) -> dict:
    h["X-Goog-AuthUser"] = str(idx)
    return h


def set_account(idx: int) -> dict:
    """Switch which Google account of the session requests act as."""
    s = _load()
    if not s.get("cookies"):
        raise RuntimeError("not signed in")
    s["authUser"] = int(idx)
    _save(s)  # so whoami() signs as the new index
    me = whoami()
    if me.get("name"):
        s = _load()
        s["name"], s["handle"] = me.get("name", ""), me.get("handle", "")
        _save(s)
    s = _load()
    return {"index": int(idx), "name": s.get("name", ""), "handle": s.get("handle", "")}


def account_index() -> int:
    return _auth_user()


def _logged_in(n: dict) -> bool | None:
    """Whether YouTube answered as signed in: the `logged_in` tracking param (0/1)."""
    for s in (n.get("responseContext", {}) or {}).get("serviceTrackingParams", []) or []:
        for p in s.get("params", []) or []:
            if p.get("key") == "logged_in":
                return p.get("value") == "1"
    return None


def whoami() -> dict:
    cs = cookies()
    if not cs:
        return {}
    body = {"context": _ctx(), "user": {}}
    try:
        n = _post("account/account_menu", body, _headers(None, "67", web_mix_version(), cs))
    except Exception:
        return {}
    if _logged_in(n) is False:
        return {}
    h = (n.get("actions", [{}])[0].get("openPopupAction", {}).get("popup", {})
         .get("multiPageMenuRenderer", {}).get("header", {}).get("activeAccountHeaderRenderer", {}))
    name = "".join(r.get("text", "") for r in (h.get("accountName", {}).get("runs") or [])) or \
           h.get("accountName", {}).get("simpleText", "")
    return {"name": name, "handle": h.get("channelHandle", {}).get("simpleText", "")}


def session_alive() -> bool:
    """Whether YouTube still accepts the stored cookies (not merely present)."""
    return bool(whoami().get("name"))


# ---------------------------------------------------------- history reporting --


def _nonce() -> str:
    return secrets.token_urlsafe(12)[:16].replace(".", "-")[:16]


def report_play(video_id: str) -> dict:
    """Tell YouTube Music this account played video_id.

    Mirrors the web player: signed-in `player` request (signatureTimestamp of a few
    days ago) -> playbackTracking.videostatsPlaybackUrl -> GET with ver=2, c=WEB_REMIX,
    cpn nonce, signed with SAPISIDHASH. Returns {"reported": bool, "status": int}.
    """
    cs = cookies()
    if not cs:
        raise RuntimeError("not signed in")
    sig_ts = int(time.time() // 86400) - 3
    body = {
        "context": _ctx(),
        "user": {},
        "videoId": video_id,
        "playbackContext": {"contentPlaybackContext": {"signatureTimestamp": sig_ts}},
    }
    ans = _post("player", body, _headers(None, "67", web_mix_version(), cs))
    status = ans.get("playabilityStatus", {})
    if status.get("status") != "OK":
        return {"reported": False, "reason": status.get("status"),
                "detail": status.get("reason", "")}
    base = (ans.get("playbackTracking", {}).get("videostatsPlaybackUrl", {}).get("baseUrl", ""))
    if not base:
        return {"reported": False, "reason": "no playbackTracking URL in the player answer"}
    u = urllib.parse.urlsplit(base)
    q = urllib.parse.parse_qs(u.query)
    q["ver"] = ["2"]
    q["c"] = ["WEB_REMIX"]
    q["cver"] = [web_mix_version()]
    q["cpn"] = [_nonce()]
    url = urllib.parse.urlunsplit((u.scheme, u.netloc, u.path, urllib.parse.urlencode(q, doseq=True), ""))
    host = (u.hostname or "").lower()
    if u.scheme != "https" or not (host == "youtube.com" or host.endswith(".youtube.com")):
        raise RuntimeError(f"refusing to report to {host}")
    code = _get(url, _headers(None, "67", web_mix_version(), cs))
    return {"reported": 200 <= code < 300, "status": code}


def recent_history(limit: int = 20) -> list[str]:
    """Video ids on the account's YouTube Music history page (newest first)."""
    cs = cookies()
    if not cs:
        return []
    n = history_page()
    ids: list[str] = []

    def walk(node):
        if isinstance(node, dict):
            r = node.get("musicResponsiveListItemRenderer")
            if r:
                vid = (r.get("playlistItemData") or {}).get("videoId")
                if vid and vid not in ids:
                    ids.append(vid)
            for v in node.values():
                walk(v)
        elif isinstance(node, list):
            for v in node:
                walk(v)

    walk(n.get("contents", {}))
    return ids[:limit]


def history_page() -> dict:
    cs = cookies()
    if not cs:
        return {}
    return _post("browse", {"context": _ctx(), "browseId": "FEmusic_history"},
                 _headers(None, "67", web_mix_version(), cs))


def history_enabled() -> bool | None:
    """Whether the account's YouTube watch history is on (None when the session is invalid).

    YouTube Music's history page carries a `musicNotifierShelfRenderer` advertising
    "Turn on your YouTube watch history..." when the setting is paused/off; without
    it, plays are accepted (204) but never appear in the history. A logged-out answer
    has neither, so check `logged_in` first.
    """
    try:
        n = history_page()
    except Exception:
        return False
    if _logged_in(n) is False:
        return None
    shelf = json.dumps(n.get("contents", {}))
    return "Turn on your YouTube watch history" not in shelf
