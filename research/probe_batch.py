"""Live probe 3: resolve N tracks via VISIONOS, verify last byte, download one full track."""
import json, sys, time, urllib.request, urllib.parse, subprocess, os

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from probe_remix import post, remix_search, parse_songs, CLIENTS, UA_WEB

V = CLIENTS["VISIONOS"][0]


def visitor():
    st, ans = post("https://www.youtube.com", "visitor_id", {"context": {"client": V}},
                   {"User-Agent": V["userAgent"], "Origin": "https://www.youtube.com",
                    "X-YouTube-Client-Name": "101", "X-YouTube-Client-Version": "1.02"})
    return ans["responseContext"]["visitorData"]


def resolve(vid, visitor_id):
    c = dict(V); c["visitorData"] = visitor_id
    payload = {"context": {"client": c}, "videoId": vid,
               "playbackContext": {"contentPlaybackContext": {"html5Preference": "HTML5_PREF_WANTS"}},
               "contentCheckOk": True, "racyCheckOk": True}
    h = {"User-Agent": V["userAgent"], "Origin": "https://www.youtube.com",
         "X-YouTube-Client-Name": "101", "X-YouTube-Client-Version": "1.02", "X-Goog-Visitor-Id": visitor_id}
    st, ans = post("https://www.youtube.com", "player", payload, h)
    if st != 200:
        return {"err": f"HTTP {st}"}
    ps = ans.get("playabilityStatus", {})
    fmts = [f for f in ans.get("streamingData", {}).get("adaptiveFormats", [])
            if f.get("mimeType", "").startswith("audio/") and f.get("url")
            and "n" not in urllib.parse.parse_qs(urllib.parse.urlparse(f["url"]).query)
            and not f.get("isDrc") and not f.get("drmFamilies")]
    opus = [f for f in fmts if "opus" in f.get("mimeType", "")]
    pick = max(opus, key=lambda f: f.get("bitrate", 0)) if opus else (fmts[0] if fmts else None)
    return {"status": ps.get("status"), "reason": ps.get("reason", ""), "title": ans.get("videoDetails", {}).get("title"),
            "pick": pick, "ads": [k for k in ("adPlacements", "playerAds") if k in ans]}


def check_last_byte(f):
    size = int(f.get("contentLength", 0))
    req = urllib.request.Request(f["url"], headers={"User-Agent": V["userAgent"],
                                                    "Range": f"bytes={size-1}-{size-1}"})
    try:
        r = urllib.request.urlopen(req, timeout=20)
        r.read()
        return f"{r.status} {r.headers.get('Content-Range')}"
    except Exception as e:
        return f"ERR {e}"


def main():
    vis = visitor()
    print("visitor ok", len(vis))
    queries = ["The Weeknd Blinding Lights", "Taylor Swift Shake It Off", "Tulus Hati-Hati di Jalan",
               "Dangdut Koplo", "Queen Bohemian Rhapsody"]
    for q in queries:
        st, data = remix_search(q)
        songs = parse_songs(data) if isinstance(data, dict) else []
        if not songs:
            print(q, "-> no songs"); continue
        s = songs[0]
        res = resolve(s["videoId"], vis)
        if "err" in res:
            print(q, "->", s["title"], res["err"]); continue
        p = res["pick"]
        if not p:
            print(q, "->", s["title"], res["status"], res["reason"], "NO DIRECT AUDIO")
            continue
        print(f'{q!r} -> {res["title"][:40]!r} status={res["status"]} itag={p["itag"]} br={p["bitrate"]} '
              f'size={p.get("contentLength")} lastbyte={check_last_byte(p)} ads={res["ads"]}')
        if "Blinding" in q:
            fn = "sample_blinding_lights.webm"
            req = urllib.request.Request(p["url"], headers={"User-Agent": V["userAgent"]})
            with urllib.request.urlopen(req, timeout=60) as r, open(fn, "wb") as fh:
                fh.write(r.read())
            print("saved", fn, os.path.getsize(fn), "bytes")
            try:
                out = subprocess.run(["ffprobe", "-v", "error", "-show_entries",
                                      "format=duration,bit_rate,format_name:stream=codec_name,channels,sample_rate",
                                      "-of", "default=nw=1", fn], capture_output=True, text=True, timeout=30)
                print("ffprobe:", out.stdout.strip() or out.stderr.strip()[:300])
            except FileNotFoundError:
                print("ffprobe not installed")


if __name__ == "__main__":
    main()
