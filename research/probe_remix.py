"""Live probe 2: YouTube Music catalog (WEB_REMIX innerTube search) + player across clients."""
import json, sys, urllib.request, urllib.parse, time

UA_WEB = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36"
SONGS = "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D"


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
        return e.code, e.read().decode("utf-8", "replace")[:400]


def remix_search(query):
    ver = "1." + time.strftime("%Y%m%d", time.gmtime(time.time() - 3 * 86400)) + ".01.00"
    payload = {"context": {"client": {"clientName": "WEB_REMIX", "clientVersion": ver, "hl": "en", "gl": "US"}},
               "query": query, "params": SONGS}
    h = {"User-Agent": UA_WEB, "Origin": "https://music.youtube.com", "Referer": "https://music.youtube.com/",
         "X-YouTube-Client-Name": "67", "X-YouTube-Client-Version": ver}
    return post("https://music.youtube.com", "search", payload, h)


def parse_songs(n):
    out = []
    sections = (((n.get("contents") or {}).get("tabbedSearchResultsRenderer") or {}).get("tabs") or [{}])[0] \
        .get("tabRenderer", {}).get("content", {}).get("sectionListRenderer", {}).get("contents", [])
    for s in sections:
        shelf = s.get("musicShelfRenderer")
        if not shelf:
            continue
        for item in shelf.get("contents", []):
            r = item.get("musicResponsiveListItemRenderer")
            if not r:
                continue
            vid = (r.get("playlistItemData") or {}).get("videoId") or ""
            cols = [c.get("musicResponsiveListItemFlexColumnRenderer", {}).get("text", {})
                    for c in r.get("flexColumns", [])]

            def txt(col):
                return "".join(x.get("text", "") for x in col.get("runs", []) or []) or col.get("simpleText", "")

            def runs(i):
                return [x.get("text", "") for x in (cols[i].get("runs") if i < len(cols) else []) or []]

            title = txt(cols[0]) if cols else ""
            artist = runs(1)[0] if len(cols) > 1 else ""
            length = txt(cols[-1]) if cols else ""
            out.append({"videoId": vid, "title": title, "artist": artist, "length": length,
                        "album": txt(cols[2]) if len(cols) > 2 else ""})
    return out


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
    "TVHTML5": ({"clientName": "TVHTML5", "clientVersion": "5.20260707", "deviceMake": "Samsung",
                 "deviceModel": "UKS9800", "osName": "Tizen", "osVersion": "2.4.0",
                 "userAgent": "Mozilla/5.0 (SMART-TV; Linux; Tizen 2.4.0) AppleWebKit/538.1 (KHTML, like Gecko) Version/2.4.0 TV Safari/538.1",
                 "hl": "en", "timeZone": "UTC", "utcOffsetMinutes": 0}, "7", "https://www.youtube.com"),
}


def probe_client(vid, name, visitor):
    client, num, origin = CLIENTS[name]
    c = dict(client); c["visitorData"] = visitor
    payload = {"context": {"client": c}, "videoId": vid,
               "playbackContext": {"contentPlaybackContext": {"signatureTimestamp": int(time.time() // 86400) - 7, "html5Preference": "HTML5_PREF_WANTS"}},
               "contentCheckOk": True, "racyCheckOk": True}
    h = {"User-Agent": c.get("userAgent", UA_WEB), "Origin": origin,
         "X-YouTube-Client-Name": num, "X-YouTube-Client-Version": c["clientVersion"], "X-Goog-Visitor-Id": visitor}
    st, ans = post(origin, "player", payload, h)
    if st != 200 or not isinstance(ans, dict):
        return f"{name}: HTTP {st} {str(ans)[:120]}"
    ps = ans.get("playabilityStatus", {})
    fmts = ans.get("streamingData", {}).get("adaptiveFormats", [])
    audio = [f for f in fmts if f.get("mimeType", "").startswith("audio/")]
    direct = [f for f in audio if f.get("url") and "n" not in urllib.parse.parse_qs(urllib.parse.urlparse(f["url"]).query)]
    po = [f for f in audio if not f.get("url") or "n" in urllib.parse.parse_qs(urllib.parse.urlparse(f.get("url", "")).query)]
    ads = [k for k in ("adPlacements", "playerAds", "adSlots") if k in ans]
    it_s = [(f.get("itag"), f.get("bitrate")) for f in direct]
    return (f"{name}: {ps.get('status')} {str(ps.get('reason',''))[:60]} | audio={len(audio)} direct={len(direct)} "
            f"po/cipher={len(po)} adKeys={ads} direct_itags={it_s[:6]}")


def main():
    q = sys.argv[1] if len(sys.argv) > 1 else "lofi hip hop"
    st, data = remix_search(q)
    songs = parse_songs(data) if isinstance(data, dict) else []
    print("search status", st, "songs:", len(songs))
    for s in songs[:5]:
        print("  ", s)
    if not songs:
        print(str(data)[:800]); return
    vid = songs[0]["videoId"]
    print("probing player for", vid, songs[0]["title"])
    st, vans = post("https://www.youtube.com", "visitor_id",
                    {"context": {"client": CLIENTS["VISIONOS"][0]}},
                    {"User-Agent": CLIENTS["VISIONOS"][0]["userAgent"], "Origin": "https://www.youtube.com",
                     "X-YouTube-Client-Name": "101", "X-YouTube-Client-Version": "1.02"})
    visitor = (vans.get("responseContext") or {}).get("visitorData", "")
    print("visitor len", len(visitor), "status", st)
    for name in CLIENTS:
        try:
            print(probe_client(vid, name, visitor))
        except Exception as e:
            print(name, "ERR", type(e).__name__, str(e)[:120])


if __name__ == "__main__":
    main()
