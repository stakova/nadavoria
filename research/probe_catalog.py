"""Live probe 2: YouTube Music catalog (WEB_REMIX innerTube) + player across clients."""
import json, sys, urllib.request, urllib.parse, time

UA_WEB = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36"


def post(origin, endpoint, payload, headers, query=None):
    q = {"prettyPrint": "false"}
    if query:
        q.update(query)
    url = origin + "/youtubei/v1/" + endpoint + "?" + urllib.parse.urlencode(q)
    req = urllib.request.Request(url, data=json.dumps(payload).encode(), method="POST")
    req.add_header("Content-Type", "application/json")
    for k, v in headers.items():
        req.add_header(k, v)
    try:
        r = urllib.request.urlopen(req, timeout=25)
        return r.status, json.loads(r.read())
    except urllib.error.HTTPError as e:
        return e.code, e.read()[:300].decode("utf-8", "replace")


def remix_search(query):
    ver = "1." + time.strftime("%Y%m%d", time.gmtime(time.time() - 3 * 86400)) + ".01.00"
    payload = {
        "context": {"client": {"clientName": "WEB_REMIX", "clientVersion": ver, "hl": "en", "gl": "US"}},
        "query": query,
        "params": "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D",  # songs filter (typical)
    }
    h = {
        "User-Agent": UA_WEB, "Origin": "https://music.youtube.com",
        "Referer": "https://music.youtube.com/",
        "X-YouTube-Client-Name": "67", "X-YouTube-Client-Version": ver,
    }
    st, data = post("https://music.youtube.com", "search", payload, h)
    return st, data


def walk_songs(node, out):
    if isinstance(node, dict):
        if "videoId" in node and "title" in node:
            title = node["title"]
            if isinstance(title, dict) and "runs" in title:
                t = "".join(r.get("text", "") for r in title["runs"])
            elif isinstance(title, dict):
                t = title.get("simpleText") or title.get("content", "")
            else:
                t = str(title)
            artists = []
            for a in (node.get("longBylineText") or node.get("ownerText") or {}).get("runs", []):
                if a.get("text") and a["text"] != " • ":
                    artists.append(a["text"])
                    break
            out.append((node.get("videoId"), t, "/".join(artists),
                        "".join(x.get("text", "") for x in (node.get("lengthText") or {}).get("runs", []))))
        for v in node.values():
            walk_songs(v, out)
    elif isinstance(node, list):
        for v in node:
            walk_songs(v, out)


CLIENTS = {
    "VISIONOS": ({"clientName": "VISIONOS", "clientVersion": "1.02", "deviceMake": "Apple",
                  "deviceModel": "RealityDevice17,1", "osName": "visionOS", "osVersion": "26.5.23O471",
                  "userAgent": "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
                  "hl": "en", "timeZone": "UTC", "utcOffsetMinutes": 0}, "101", "https://www.youtube.com"),
    "ANDROID_VR": ({"clientName": "ANDROID_VR", "clientVersion": "1.71.26", "deviceMake": "Oculus",
                    "deviceModel": "Quest 3", "androidSdkVersion": 32, "osName": "Android", "osVersion": "12",
                    "userAgent": "com.google.android.apps.youtube.vr.oculus/1.71.26 (Linux; U; Android 12; en_US; Quest 3 Build/SQ3A.220605.009.A1) gzip",
                    "hl": "en", "timeZone": "UTC", "utcOffsetMinutes": 0}, "28", "https://www.youtube.com"),
    "IOS": ({"clientName": "IOS", "clientVersion": "20.10.4", "deviceMake": "Apple", "deviceModel": "iPhone16,2",
             "osName": "iPhone", "osVersion": "18.3.2.22D82",
             "userAgent": "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
             "hl": "en", "timeZone": "UTC", "utcOffsetMinutes": 0}, "5", "https://www.youtube.com"),
    "WEB_REMIX": ({"clientName": "WEB_REMIX", "clientVersion": "1.20251222.01.00", "hl": "en", "gl": "US"},
                  "67", "https://music.youtube.com"),
    "ANDROID_MUSIC": ({"clientName": "ANDROID_MUSIC", "clientVersion": "8.28.51", "androidSdkVersion": 34,
                       "osName": "Android", "osVersion": "14", "hl": "en", "gl": "US",
                       "userAgent": "com.google.android.apps.youtube.music/8.28.51 (Linux; U; Android 14) gzip"},
                      "21", "https://music.youtube.com"),
}


def probe_client(vid, name, vid_visitor):
    client, num, origin = CLIENTS[name]
    c = dict(client)
    c["visitorData"] = vid_visitor
    payload = {"context": {"client": c}, "videoId": vid,
               "playbackContext": {"contentPlaybackContext": {"signatureTimestamp": int(time.time() // 86400) - 7, "html5Preference": "HTML5_PREF_WANTS"}},
               "contentCheckOk": True, "racyCheckOk": True}
    h = {"User-Agent": c.get("userAgent", UA_WEB), "Origin": origin,
         "X-YouTube-Client-Name": num, "X-YouTube-Client-Version": c["clientVersion"],
         "X-Goog-Visitor-Id": vid_visitor}
    st, ans = post(origin, "player", payload, h)
    if st != 200:
        return f"{name}: HTTP {st} {ans[:120]}"
    ps = ans.get("playabilityStatus", {})
    fmts = ans.get("streamingData", {}).get("adaptiveFormats", [])
    audio = [f for f in fmts if f.get("mimeType", "").startswith("audio/")]
    direct = [f for f in audio if f.get("url") and "n" not in urllib.parse.parse_qs(urllib.parse.urlparse(f["url"]).query)]
    ciphered = [f for f in audio if not f.get("url") or "n" in urllib.parse.parse_qs(urllib.parse.urlparse(f.get("url", "")).query)]
    ads = [k for k in ("adPlacements", "playerAds", "adSlots") if k in ans]
    return (f"{name}: {ps.get('status')} {ps.get('reason','')} audio={len(audio)} direct={len(direct)} "
            f"ciphered/po={len(ciphered)} ads={ads} keys_ok={[f.get('itag') for f in direct][:8]}")


def main():
    q = sys.argv[1] if len(sys.argv) > 1 else "never gonna give you up"
    st, data = remix_search(q)
    songs = []
    walk_songs(data, songs)
    # dedupe by videoId
    seen, uniq = set(), []
    for s in songs:
        if s[0] and s[0] not in seen:
            seen.add(s[0]); uniq.append(s)
    print("search status", st, "songs:", len(uniq))
    for s in uniq[:5]:
        print("  ", s)
    if not uniq:
        print(str(data)[:600]); return
    vid = uniq[0][0]
    print("probing player for", vid)
    # visitor from VISIONOS client
    v_payload = {"context": {"client": CLIENTS["VISIONOS"][0]}}
    st, vans = post("https://www.youtube.com", "visitor_id", v_payload,
                    {"User-Agent": CLIENTS["VISIONOS"][0]["userAgent"], "Origin": "https://www.youtube.com",
                     "X-YouTube-Client-Name": "101", "X-YouTube-Client-Version": "1.02"})
    visitor = vans.get("responseContext", {}).get("visitorData", "")
    print("visitor len", len(visitor))
    for name in CLIENTS:
        try:
            print(probe_client(vid, name, visitor))
        except Exception as e:
            print(name, "ERR", type(e).__name__, e)


if __name__ == "__main__":
    main()
