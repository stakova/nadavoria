"""Live probe: YouTube Music innerTube player API, signed out, as the visionOS client.
Raw probe of the player API as the visionos client.
"""
import json, sys, urllib.request, urllib.parse

VISION = {
    "clientName": "VISIONOS",
    "clientVersion": "1.02",
    "deviceMake": "Apple",
    "deviceModel": "RealityDevice17,1",
    "osName": "visionOS",
    "osVersion": "26.5.23O471",
    "userAgent": "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
    "hl": "en", "timeZone": "UTC", "utcOffsetMinutes": 0,
}
UA = VISION["userAgent"]


def post(endpoint, payload, client):
    url = "https://www.youtube.com/youtubei/v1/" + endpoint + "?prettyPrint=false"
    body = json.dumps(payload).encode()
    req = urllib.request.Request(url, data=body, method="POST")
    req.add_header("Content-Type", "application/json")
    req.add_header("User-Agent", UA)
    req.add_header("Origin", "https://www.youtube.com")
    req.add_header("X-YouTube-Client-Name", "101")
    req.add_header("X-YouTube-Client-Version", client["clientVersion"])
    return json.loads(urllib.request.urlopen(req, timeout=20).read())


def visitor():
    r = post("visitor_id", {"context": {"client": VISION}}, VISION)
    return r["responseContext"]["visitorData"]


def player(vid, visitor_id):
    c = dict(VISION)
    c["visitorData"] = visitor_id
    p = {
        "context": {"client": c},
        "videoId": vid,
        "playbackContext": {"contentPlaybackContext": {"html5Preference": "HTML5_PREF_WANTS"}},
        "contentCheckOk": True,
        "racyCheckOk": True,
    }
    url = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false"
    req = urllib.request.Request(url, data=json.dumps(p).encode(), method="POST")
    req.add_header("Content-Type", "application/json")
    req.add_header("User-Agent", UA)
    req.add_header("Origin", "https://www.youtube.com")
    req.add_header("X-YouTube-Client-Name", "101")
    req.add_header("X-YouTube-Client-Version", VISION["clientVersion"])
    req.add_header("X-Goog-Visitor-Id", visitor_id)
    return json.loads(urllib.request.urlopen(req, timeout=20).read())


def main(vid):
    v = visitor()
    print("visitor:", v[:30], "len", len(v))
    ans = player(vid, v)
    print("top keys:", sorted(ans.keys()))
    print("playability:", ans.get("playabilityStatus"))
    vd = ans.get("videoDetails", {})
    print("title:", vd.get("title"), "| len:", vd.get("lengthSeconds"), "live:", vd.get("isLive"))
    for adkey in ("adPlacements", "playerAds", "adSlots", "adBreakHeartbeatParams"):
        print("  ad key", adkey, "present:", adkey in ans)
    fmts = ans.get("streamingData", {}).get("adaptiveFormats", [])
    audio = [f for f in fmts if f.get("mimeType", "").startswith("audio/")]
    print("audio formats:", len(audio))
    for f in audio:
        u = f.get("url", "")
        q = urllib.parse.parse_qs(urllib.parse.urlparse(u).query)
        print(" itag", f.get("itag"), f.get("mimeType", "")[:40], "br", f.get("bitrate"),
              "ch", f.get("audioChannels"), "drc", f.get("isDrc"),
              "url?", bool(u), "has_n?", "n" in q, "len", f.get("contentLength"))
    best = max((f for f in audio if f.get("url") and "opus" in f.get("mimeType", "")),
               key=lambda f: f.get("bitrate", 0), default=None)
    if not best:
        best = max((f for f in audio if f.get("url")), key=lambda f: f.get("bitrate", 0), default=None)
    if best:
        u = best["url"]
        size = int(best.get("contentLength", 0))
        # last-byte check like Direct.check
        req = urllib.request.Request(u, headers={"User-Agent": UA, "Range": f"bytes={size-1}-{size-1}"})
        r = urllib.request.urlopen(req, timeout=20)
        print("last-byte check:", r.status, "content-range:", r.headers.get("Content-Range"), "bytes:", len(r.read()))
        # first 64k download
        req2 = urllib.request.Request(u, headers={"User-Agent": UA, "Range": "bytes=0-65535"})
        r2 = urllib.request.urlopen(req2, timeout=20)
        data = r2.read()
        print("first 64k:", r2.status, len(data), "magic:", data[:4].hex())
        print("host:", urllib.parse.urlparse(u).netloc)
    print("expire:", (urllib.parse.parse_qs(urllib.parse.urlparse(best["url"]).query).get("expire") if best else None))


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "dQw4w9WgXcQ")
