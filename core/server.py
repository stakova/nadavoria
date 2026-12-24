"""Nadavoria core PoC.

Proves the ad-free YouTube Music path end to end with stdlib only:
  - catalog: YouTube Music InnerTube, WEB_REMIX client (signed out, no key)
  - audio:   YouTube InnerTube player API as the VISIONOS client (signed out),
             which returns adaptive audio URLs that play as given (no `n`
             challenge, no signature cipher) and no adPlacements/playerAds.
  - server:  HTTP API + Range-aware stream proxy + minimal web player.

Run:  python server.py [port]
"""
from __future__ import annotations

import json
import os
import re
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import account

# ---------------------------------------------------------------- clients ----

UA_WEB = ("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
          "(KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36")

VISION = {
    "clientName": "VISIONOS", "clientVersion": "1.02",
    "deviceMake": "Apple", "deviceModel": "RealityDevice17,1",
    "osName": "visionOS", "osVersion": "26.5.23O471",
    "userAgent": ("Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 "
                  "(KHTML, like Gecko) Version/26.0 Safari/605.1.15"),
    "hl": "en", "timeZone": "UTC", "utcOffsetMinutes": 0,
}

# iOS client behaves like visionOS here and is the fallback if VISIONOS refuses.
IOS = {
    "clientName": "IOS", "clientVersion": "20.10.4",
    "deviceMake": "Apple", "deviceModel": "iPhone16,2",
    "osName": "iPhone", "osVersion": "18.3.2.22D82",
    "userAgent": "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
    "hl": "en", "timeZone": "UTC", "utcOffsetMinutes": 0,
}

AUDIO_CLIENTS = [
    (VISION, "101"),
    (IOS, "5"),
]

SONGS_FILTER = "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D"  # songs-only search filter (YouTube Music search params)

# ------------------------------------------------------------------ inner ----

_http = urllib.request.build_opener()
_visitor = {"id": "", "at": 0.0}
_visitor_lock = threading.Lock()
_streams: dict[str, dict] = {}
_streams_lock = threading.Lock()

VISITOR_TTL = 6 * 3600


def _post(origin: str, endpoint: str, payload: dict, headers: dict, timeout: int = 20):
    url = origin + "/youtubei/v1/" + endpoint + "?prettyPrint=false"
    req = urllib.request.Request(url, data=json.dumps(payload).encode(), method="POST")
    req.add_header("Content-Type", "application/json")
    for k, v in headers.items():
        req.add_header(k, v)
    with _http.open(req, timeout=timeout) as r:
        return json.loads(r.read())


def _client_headers(client: dict, num: str, origin: str, visitor: str = "") -> dict:
    h = {
        "User-Agent": client["userAgent"],
        "Origin": origin,
        "X-YouTube-Client-Name": num,
        "X-YouTube-Client-Version": client["clientVersion"],
    }
    if visitor:
        h["X-Goog-Visitor-Id"] = visitor
    return h


def get_visitor() -> str:
    with _visitor_lock:
        if _visitor["id"] and time.time() - _visitor["at"] < VISITOR_TTL:
            return _visitor["id"]
        ans = _post("https://www.youtube.com", "visitor_id",
                    {"context": {"client": VISION}},
                    _client_headers(VISION, "101", "https://www.youtube.com"))
        _visitor["id"] = ans["responseContext"]["visitorData"]
        _visitor["at"] = time.time()
        return _visitor["id"]


def reset_visitor():
    with _visitor_lock:
        _visitor["id"] = ""
        _visitor["at"] = 0.0


# ----------------------------------------------------------------- catalog ---


def web_mix_version() -> str:
    return "1." + time.strftime("%Y%m%d", time.gmtime(time.time() - 3 * 86400)) + ".01.00"


def search_songs(query: str) -> list[dict]:
    payload = {
        "context": {"client": {"clientName": "WEB_REMIX", "clientVersion": web_mix_version(),
                               "hl": "en", "gl": "US"}},
        "query": query,
        "params": SONGS_FILTER,
    }
    if account.signed_in():
        headers = account._headers(None, "67", web_mix_version(), account.cookies())
    else:
        headers = _client_headers({"userAgent": UA_WEB, "clientVersion": web_mix_version()},
                                  "67", "https://music.youtube.com")
    ans = _post("https://music.youtube.com", "search", payload, headers)
    out = []
    tabs = (ans.get("contents", {}).get("tabbedSearchResultsRenderer", {}).get("tabs") or [{}])
    sections = (tabs[0].get("tabRenderer", {}).get("content", {})
                .get("sectionListRenderer", {}).get("contents", []))
    for s in sections:
        shelf = s.get("musicShelfRenderer")
        if not shelf:
            continue
        for item in shelf.get("contents", []):
            r = item.get("musicResponsiveListItemRenderer")
            if not r:
                continue
            vid = (r.get("playlistItemData") or {}).get("videoId")
            if not vid:
                continue
            cols = [c.get("musicResponsiveListItemFlexColumnRenderer", {}).get("text", {})
                    for c in r.get("flexColumns", [])]

            def runs(i):
                if i >= len(cols):
                    return []
                c = cols[i]
                if c.get("runs"):
                    return [x.get("text", "") for x in c["runs"]]
                return [c.get("simpleText", "")] if c.get("simpleText") else []

            title = "".join(runs(0))
            parts = [t.strip() for t in runs(1) if t and t.strip() and t.strip() != "•"]
            artist = parts[0] if parts else ""
            album = parts[1] if len(parts) > 1 else ""
            length = ""
            duration = 0
            for p in parts[1:]:
                m = re.fullmatch(r"(\d+):(\d{2})(?::(\d{2}))?", p)
                if m:
                    if m.group(3):
                        duration = int(m.group(1)) * 3600 + int(m.group(2)) * 60 + int(m.group(3))
                    else:
                        duration = int(m.group(1)) * 60 + int(m.group(2))
                    length = p
                    break
            meta = " ".join(runs(len(cols) - 1)) if cols else ""
            thumbs = (r.get("thumbnail", {}).get("musicThumbnailRenderer", {})
                      .get("thumbnail", {}).get("thumbnails", []))
            thumb = thumbs[-1]["url"] if thumbs else ""
            out.append({"videoId": vid, "title": title, "artist": artist, "album": album,
                        "length": length, "durationSec": duration, "plays": meta, "thumb": thumb})
    return out


# ------------------------------------------------------------------ stream ---


def _direct_url(fmt: dict) -> bool:
    u = fmt.get("url", "")
    if not u:
        return False
    return "n" not in urllib.parse.parse_qs(urllib.parse.urlparse(u).query)


def _plain(fmt: dict) -> bool:
    return (not fmt.get("isDrc") and not fmt.get("drmFamilies")
            and fmt.get("targetDurationSec", 0) in (0, None)
            and (fmt.get("audioChannels") or 2) <= 2
            and fmt.get("type") != "FORMAT_STREAM_TYPE_OTF")


def _pick_audio(formats: list[dict]) -> dict | None:
    audio = [f for f in formats if f.get("mimeType", "").startswith("audio/") and _plain(f)]
    opus = [f for f in audio if "opus" in f.get("mimeType", "") and _direct_url(f)]
    if opus:
        return max(opus, key=lambda f: f.get("bitrate", 0))
    aac = [f for f in audio if f.get("mimeType", "").startswith("audio/mp4")
           and "mp4a.40.2" in f.get("mimeType", "") and _direct_url(f)]
    if aac:
        return max(aac, key=lambda f: f.get("bitrate", 0))
    return None


def _last_byte_ok(fmt: dict) -> bool:
    """Ask the media server for the stream's final byte (Range size-1).

    Some visitor IDs are served only the first minute and 403 the rest (#1323);
    a last-byte check catches that at resolve time instead of mid-play.
    """
    size = int(fmt.get("contentLength", 0) or 0)
    if size < 2 or not fmt.get("url"):
        return True
    req = urllib.request.Request(fmt["url"], headers={
        "User-Agent": VISION["userAgent"], "Range": f"bytes={size - 1}-{size - 1}"})
    try:
        with _http.open(req, timeout=15) as r:
            r.read(8)
            return r.status in (200, 206)
    except Exception:
        return False


def resolve(video_id: str) -> dict:
    now = time.time()
    with _streams_lock:
        cached = _streams.get(video_id)
        if cached and cached["expire"] - 1800 > now:
            return cached

    last_err = None
    attempts = [(client, num) for client, num in AUDIO_CLIENTS] * 2
    for client, num in attempts:
        visitor = get_visitor()
        c = dict(client)
        c["visitorData"] = visitor
        payload = {
            "context": {"client": c},
            "videoId": video_id,
            "playbackContext": {"contentPlaybackContext": {"html5Preference": "HTML5_PREF_WANTS"}},
            "contentCheckOk": True, "racyCheckOk": True,
        }
        try:
            ans = _post("https://www.youtube.com", "player", payload,
                        _client_headers(client, num, "https://www.youtube.com", visitor))
        except Exception as e:  # network / HTTP
            last_err = e
            continue
        ps = ans.get("playabilityStatus", {})
        if ps.get("status") != "OK":
            last_err = RuntimeError(f"{ps.get('status')}: {ps.get('reason', '')}")
            if ps.get("status") == "LOGIN_REQUIRED" and "bot" in ps.get("reason", "").lower():
                reset_visitor()
                continue
            continue
        fmt = _pick_audio(ans.get("streamingData", {}).get("adaptiveFormats", []))
        if not fmt:
            last_err = RuntimeError("no directly playable audio format")
            continue
        if not _last_byte_ok(fmt):
            last_err = RuntimeError("media server refused the stream's last byte (visitor not trusted)")
            reset_visitor()
            continue
        q = urllib.parse.parse_qs(urllib.parse.urlparse(fmt["url"]).query)
        expire = int(q.get("expire", [now + 6 * 3600])[0]) if q.get("expire") else int(now + 6 * 3600)
        rec = {
            "videoId": video_id,
            "title": ans.get("videoDetails", {}).get("title", ""),
            "author": ans.get("videoDetails", {}).get("author", ""),
            "lengthSeconds": int(ans.get("videoDetails", {}).get("lengthSeconds", 0) or 0),
            "url": fmt["url"],
            "mime": fmt.get("mimeType", ""),
            "itag": fmt.get("itag"),
            "bitrate": int(fmt.get("bitrate", 0)),
            "size": int(fmt.get("contentLength", 0) or 0),
            "expire": expire,
            "client": client["clientName"],
        }
        with _streams_lock:
            _streams[video_id] = rec
        return rec
    raise RuntimeError(f"resolve failed for {video_id}: {last_err}")


# ------------------------------------------------------------------ server ---

HERE = os.path.dirname(os.path.abspath(__file__))
INDEX = os.path.join(HERE, "web", "index.html")


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, fmt, *args):  # quiet default stdout spam
        sys.stderr.write("nadavoria: " + (fmt % args) + "\n")

    def _json(self, code: int, obj):
        body = json.dumps(obj, ensure_ascii=False).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def _html(self, path: str):
        try:
            with open(path, "rb") as f:
                body = f.read()
        except OSError:
            self._json(404, {"error": "not found"})
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        u = urllib.parse.urlparse(self.path)
        length = int(self.headers.get("Content-Length") or 0)
        try:
            body = json.loads(self.rfile.read(length) or b"{}")
        except ValueError:
            return self._json(400, {"error": "bad json"})
        if u.path == "/api/auth/cookie":
            text = body.get("cookie", "")
            if not text:
                return self._json(400, {"error": "missing cookie"})
            try:
                me = account.sign_in(text)
            except Exception as e:
                return self._json(400, {"error": str(e)})
            return self._json(200, {"signedIn": True, "name": me.get("name", ""),
                                    "handle": me.get("handle", "")})
        if u.path == "/api/auth/logout":
            account.signed_out()
            return self._json(200, {"signedIn": False})
        if u.path == "/api/auth/account":
            if not account.signed_in():
                return self._json(400, {"error": "not signed in"})
            try:
                idx = int(body.get("index", 0))
                return self._json(200, account.set_account(idx))
            except Exception as e:
                return self._json(400, {"error": str(e)})
        if u.path == "/api/history/play":
            vid = body.get("videoId", "")
            if not re.fullmatch(r"[A-Za-z0-9_-]{6,16}", vid):
                return self._json(400, {"error": "bad videoId"})
            if not account.signed_in():
                return self._json(200, {"reported": False, "reason": "not signed in"})
            try:
                res = account.report_play(vid)
            except Exception as e:
                return self._json(502, {"reported": False, "error": str(e)})
            return self._json(200, res)
        return self._json(404, {"error": "not found"})

    def do_GET(self):
        u = urllib.parse.urlparse(self.path)
        if u.path in ("/", "/index.html"):
            return self._html(INDEX)
        if u.path == "/api/health":
            return self._json(200, {"ok": True, "service": "nadavoria-core",
                                    "visitor": bool(get_visitor()), "cached": len(_streams)})
        if u.path == "/api/auth/status":
            s = account._load()
            body = {"signedIn": account.signed_in(),
                    "name": s.get("name", ""), "handle": s.get("handle", ""),
                    "authUser": account.account_index()}
            if body["signedIn"]:
                try:
                    body["sessionValid"] = account.session_alive()
                    body["watchHistory"] = account.history_enabled() if body["sessionValid"] else None
                except Exception:
                    body["sessionValid"] = None
                    body["watchHistory"] = None
            if body.get("sessionValid") is False:
                body["note"] = "stored cookie is no longer accepted; paste a fresh Cookie header"
            return self._json(200, body)
        if u.path == "/api/auth/accounts":
            try:
                return self._json(200, {"accounts": account.list_accounts(),
                                        "current": account.account_index()})
            except Exception as e:
                return self._json(502, {"error": str(e)})
        if u.path == "/api/history/recent":
            vid = urllib.parse.parse_qs(u.query).get("videoId", [""])[0]
            try:
                ids = account.recent_history(int(urllib.parse.parse_qs(u.query).get("limit", ["20"])[0] or 20))
                enabled = account.history_enabled()
            except Exception as e:
                return self._json(502, {"error": str(e)})
            return self._json(200, {"ids": ids, "found": bool(vid and vid in ids),
                                    "watchHistory": enabled})
        if u.path == "/api/search":
            q = urllib.parse.parse_qs(u.query).get("q", [""])[0].strip()
            if not q:
                return self._json(400, {"error": "missing q"})
            try:
                return self._json(200, {"query": q, "results": search_songs(q)})
            except Exception as e:
                return self._json(502, {"error": str(e)})
        if u.path.startswith("/api/stream/"):
            vid = u.path[len("/api/stream/"):]
            if not re.fullmatch(r"[A-Za-z0-9_-]{6,16}", vid):
                return self._json(400, {"error": "bad video id"})
            try:
                rec = resolve(vid)
            except Exception as e:
                return self._json(502, {"error": str(e)})
            return self._proxy_audio(rec)
        return self._json(404, {"error": "not found"})

    def _proxy_audio(self, rec: dict):
        rng = self.headers.get("Range")
        # googlevideo throttles a reply with no Range header (~30 KB/s in testing),
        # so always ask upstream with a Range and translate the answer for the client.
        headers = {"User-Agent": VISION["userAgent"], "Range": rng or "bytes=0-"}
        req = urllib.request.Request(rec["url"], headers=headers)
        up = None
        try:
            up = _http.open(req, timeout=30)
        except urllib.error.HTTPError as e:
            detail = ""
            try:
                detail = e.read(200).decode("utf-8", "replace")
            except Exception:
                pass
            e._nadavoria = f"HTTP {e.code} {detail}"  # type: ignore[attr-defined]
            last = e
        except Exception as e:
            last = e
        if up is None:
            # URL expired or refused: drop cache, resolve once more
            with _streams_lock:
                _streams.pop(rec["videoId"], None)
            try:
                rec2 = resolve(rec["videoId"])
                req2 = urllib.request.Request(rec2["url"], headers=headers)
                up = _http.open(req2, timeout=30)
            except urllib.error.HTTPError as e:
                detail = ""
                try:
                    detail = e.read(200).decode("utf-8", "replace")
                except Exception:
                    pass
                return self._json(502, {"error": f"upstream: {getattr(last, '_nadavoria', last)} / HTTP {e.code} {detail}"})
            except Exception as e2:
                return self._json(502, {"error": f"upstream: {getattr(last, '_nadavoria', last)} / {e2}"})
        try:
            # A client that asked for no Range gets a plain 200, even though upstream
            # answered our `bytes=0-` with 206.
            status = up.status if (rng and up.status in (200, 206)) else 200
            self.send_response(status)
            ctype = "audio/webm" if rec["mime"].startswith("audio/webm") else "audio/mp4"
            self.send_header("Content-Type", ctype)
            cl = up.headers.get("Content-Length")
            if cl:
                self.send_header("Content-Length", cl)
            cr = up.headers.get("Content-Range")
            if cr and rng:
                self.send_header("Content-Range", cr)
            self.send_header("Accept-Ranges", "bytes")
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            while True:
                chunk = up.read(64 * 1024)
                if not chunk:
                    break
                self.wfile.write(chunk)
                self.wfile.flush()
        except (BrokenPipeError, ConnectionResetError):
            pass
        finally:
            up.close()


def main():
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8760
    srv = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    print(f"nadavoria core on http://127.0.0.1:{port}/", flush=True)
    srv.serve_forever()


if __name__ == "__main__":
    main()
