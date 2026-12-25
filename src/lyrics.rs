//! The words of a track: LRCLIB first, then captions that people wrote.

mod ttml;

use serde_json::Value;

use crate::{
    account::is_youtube,
    error::{Error, Result},
    innertube::{Client, InnerTube},
    model::Track,
};

#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    pub at_ms: u32,
    pub text: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Lyrics {
    pub source: &'static str,
    /// Whether the times of the lines mean anything.
    pub synced: bool,
    pub lines: Vec<Line>,
}

const MAX_ANSWER: u64 = 2 << 20;

pub fn fetch(yt: &InnerTube, t: &Track) -> Result<Option<Lyrics>> {
    let mut asked = lrclib(yt, t, true);
    if matches!(asked, Ok(Found::Unknown)) && !t.album.is_empty() {
        asked = lrclib(yt, t, false);
    }
    match asked {
        Ok(Found::Words(l)) => Ok(Some(l)),
        Ok(Found::Instrumental) => Ok(None),
        Ok(Found::Unknown) => captions(yt, &t.video_id),
        // Without captions, too, it stays unknown whether there are words.
        Err(e) => captions(yt, &t.video_id)?.map(Some).ok_or(e),
    }
}

enum Found {
    Words(Lyrics),
    Instrumental,
    Unknown,
}

fn lrclib(yt: &InnerTube, t: &Track, with_album: bool) -> Result<Found> {
    let mut url =
        format!("{}/api/get?artist_name={}&track_name={}", yt.origins.lrclib, percent(&t.artist), percent(&t.title));
    if with_album && !t.album.is_empty() {
        url += &format!("&album_name={}", percent(&t.album));
    }
    if t.duration_s > 0 {
        url += &format!("&duration={}", t.duration_s);
    }
    let (status, body) = yt.http.get(&url, &[("User-Agent", "nadavoria".into())], MAX_ANSWER)?;
    match status {
        200 => {}
        404 => return Ok(Found::Unknown),
        code => return Err(Error::Http(code)),
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| Error::Parse("lyrics"))?;
    if v["instrumental"] == true {
        return Ok(Found::Instrumental);
    }
    let words = |synced, lines| Found::Words(Lyrics { source: "LRCLIB", synced, lines });
    let synced = parse_lrc(v["syncedLyrics"].as_str().unwrap_or_default());
    if !synced.is_empty() {
        return Ok(words(true, synced));
    }
    let plain = v["plainLyrics"].as_str().unwrap_or_default().trim();
    if plain.is_empty() {
        return Ok(Found::Unknown);
    }
    Ok(words(false, plain.lines().map(|l| Line { at_ms: 0, text: l.trim().into() }).collect()))
}

fn percent(s: &str) -> String {
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"-._~".contains(&b);
    s.bytes().map(|b| if safe(b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

fn captions(yt: &InnerTube, video_id: &str) -> Result<Option<Lyrics>> {
    let player = yt.player(Client::Vision, video_id)?.json;
    let Some(url) = caption_url(&player, &yt.origins.www) else { return Ok(None) };
    let (status, body) = yt.http.get(&url, &Client::Vision.headers(), MAX_ANSWER)?;
    if status != 200 {
        return Err(Error::Http(status));
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| Error::Parse("captions"))?;
    let lines = v["events"].as_array().into_iter().flatten().filter_map(|e| {
        let parts = e["segs"].as_array()?.iter().filter_map(|s| s["utf8"].as_str());
        let text = parts.collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
        let at_ms = e["tStartMs"].as_u64()?.try_into().ok()?;
        (!text.is_empty()).then_some(Line { at_ms, text })
    });
    let lines: Vec<Line> = lines.collect();
    Ok((!lines.is_empty()).then_some(Lyrics { source: "YouTube captions", synced: true, lines }))
}

/// The captions people wrote: in the track's main language, or the first there are.
fn caption_url(player: &Value, www: &str) -> Option<String> {
    let list = player.pointer("/captions/playerCaptionsTracklistRenderer")?;
    let tracks = list["captionTracks"].as_array()?;
    let main = list.pointer("/audioTracks/0/defaultCaptionTrackIndex").and_then(Value::as_u64);
    let track = main.and_then(|i| tracks.get(i as usize)).into_iter().chain(tracks).find(|t| t["kind"] != "asr")?;
    let url = track["baseUrl"].as_str()?;
    (is_youtube(url) || url.starts_with(&format!("{www}/"))).then(|| format!("{url}&fmt=json3"))
}

/// Lines of `[mm:ss.xx]words`, in the order they are sung. A line may have several stamps.
pub fn parse_lrc(s: &str) -> Vec<Line> {
    let mut out = vec![];
    for l in s.lines() {
        let mut rest = l.trim();
        let mut stamps = vec![];
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(ms) = stamp(tag) else { break };
            stamps.push(ms);
            rest = after.trim_start();
        }
        out.extend(stamps.into_iter().map(|at_ms| Line { at_ms, text: rest.trim().into() }));
    }
    out.sort_by_key(|l| l.at_ms);
    out
}

fn stamp(tag: &str) -> Option<u32> {
    let (m, s) = tag.split_once(':')?;
    let m: u32 = m.parse().ok()?;
    let s: f64 = s.parse().ok().filter(|s| (0.0..60.0).contains(s))?;
    m.checked_mul(60_000)?.checked_add((s * 1000.0).round() as u32)
}

/// What is on stage for a while: a line, or a break, which has no text.
#[derive(Clone, PartialEq, Debug)]
pub struct Part {
    pub at_ms: u32,
    pub text: String,
}

/// A break shorter than this is only a breath.
pub(crate) const BREAK_MS: u32 = 3_000;
/// Lines as they are sung, and the breaks between them. The duration may be 0 for unknown.
pub fn stage(lines: &[Line], duration_ms: u32) -> Vec<Part> {
    // "♪" and the like stand for a break.
    let silent = |l: &Line| !l.text.chars().any(char::is_alphanumeric);
    let mut out: Vec<Part> = vec![];
    let mut quiet = Some(0);
    for l in lines {
        if silent(l) {
            quiet = quiet.or(Some(l.at_ms));
            continue;
        }
        if let Some(at_ms) = quiet.take().filter(|q| l.at_ms.saturating_sub(*q) >= BREAK_MS) {
            out.push(Part { at_ms, text: String::new() });
        }
        out.push(Part { at_ms: l.at_ms, text: l.text.clone() });
    }
    if let Some(at_ms) = quiet.filter(|q| !out.is_empty() && duration_ms.saturating_sub(*q) >= BREAK_MS) {
        out.push(Part { at_ms, text: String::new() });
    }
    out
}

/// How much of a part is over, from 0 to 1.
pub fn passed(parts: &[Part], i: usize, at_ms: u32, duration_ms: u32) -> f32 {
    let from = parts[i].at_ms;
    let to = parts.get(i + 1).map_or(duration_ms, |p| p.at_ms);
    (at_ms.saturating_sub(from) as f32 / to.saturating_sub(from).max(1) as f32).min(1.0)
}

/// Where in the lyrics a position of the track is, when they come `shift_ms` later than written.
pub fn clock(position_s: f64, shift_ms: i32) -> u32 {
    (position_s * 1000.0 - f64::from(shift_ms)).max(0.0) as u32
}

/// The part that is on at a time.
pub fn active(parts: &[Part], at_ms: u32) -> Option<usize> {
    parts.partition_point(|p| p.at_ms <= at_ms).checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        net::{Http, Origins},
        testserver::{Req, Resp, TestServer, fixture},
    };
    use serde_json::json;

    #[test]
    fn shifted_lyrics_come_later_or_earlier() {
        let parts = stage(&parse_lrc("[00:01.00]one\n[00:10.00]two"), 20_000);
        let on = |s, shift| active(&parts, clock(s, shift)).map(|i| &*parts[i].text);
        assert_eq!((on(10.0, 0), on(10.0, 500), on(10.5, 500)), (Some("two"), Some("one"), Some("two")));
        assert_eq!((on(9.6, 0), on(9.6, -500)), (Some("one"), Some("two")));
        assert_eq!(clock(0.2, 500), 0, "never before the start");
    }

    fn line(at_ms: u32, text: &str) -> Line {
        Line { at_ms, text: text.into() }
    }
    fn track() -> Track {
        Track {
            video_id: "3IUqoyTxEU8".into(),
            title: "Hati-Hati & di Jalan?".into(),
            artist: "Tulus".into(),
            album: "Manusia".into(),
            duration_s: 242,
            ..Track::default()
        }
    }
    /// LRCLIB as given; YouTube with the recorded captions.
    fn serve(lrclib: impl Fn(&Req) -> Resp + Send + Sync + 'static) -> (TestServer, InnerTube) {
        let base = std::sync::Arc::new(std::sync::OnceLock::<String>::new());
        let b = base.clone();
        let s = TestServer::start(move |r| {
            if r.path.starts_with("/api/get") {
                lrclib(r)
            } else if r.path.contains("visitor_id") {
                Resp::json(&json!({"responseContext": {"visitorData": "V"}}))
            } else if r.path.contains("/player") {
                Resp::json(&fixture("visionos-player-captions", b.get().unwrap()))
            } else {
                Resp::json(&fixture("timedtext-json3", ""))
            }
        });
        base.set(s.base.clone()).unwrap();
        let yt = InnerTube::new(Http::new(None).unwrap(), Origins::all(&s.base));
        (s, yt)
    }

    #[test]
    fn lrc_lines() {
        assert_eq!(parse_lrc("[01:02.50]Hi"), [line(62_500, "Hi")]);
        assert_eq!(
            parse_lrc("[ar:X]\n[00:10.00][00:05.5] Again \n[00:07.123]mid\n[00:08]\n"),
            [line(5_500, "Again"), line(7_123, "mid"), line(8_000, ""), line(10_000, "Again")]
        );
        for junk in ["", "[1:2]", "[", "[]", "[::]", "[99999999999:00.00]x", "[00:0é.00]x", "no stamp", "[-1:00.00]x"]
        {
            parse_lrc(junk);
        }
        assert_eq!(parse_lrc("no stamp"), []);
    }

    #[test]
    fn the_line_that_is_sung() {
        let l = stage(&[line(1000, "a"), line(2000, "b"), line(2000, "c")], 0);
        let at = [0, 999, 1000, 1999, 2000, 99_999].map(|ms| active(&l, ms));
        assert_eq!(at, [None, None, Some(0), Some(0), Some(2), Some(2)]);
        assert_eq!(active(&[], 5), None);
    }

    fn shown(p: &[Part]) -> Vec<(u32, &str)> {
        p.iter().map(|p| (p.at_ms, &*p.text)).collect()
    }

    #[test]
    fn breaks_without_words_are_parts_too() {
        let l = [
            line(9_000, "one"),
            line(12_000, ""),
            line(13_000, "two"),
            line(16_000, "♪"),
            line(17_000, ""),
            line(30_000, "three"),
        ];
        let p = stage(&l, 60_000);
        assert_eq!(shown(&p), [(0, ""), (9_000, "one"), (13_000, "two"), (16_000, ""), (30_000, "three")]);
        let at = [16_000, 23_000, 30_000, 99_000].map(|ms| passed(&p, 3, ms, 60_000));
        assert_eq!(at, [0.0, 0.5, 1.0, 1.0], "a break lasts until the next words");
        assert_eq!(passed(&p, 4, 45_000, 60_000), 0.5, "and the last part until the end");
        assert!(passed(&p, 4, 45_000, 0).is_finite());
        // Words that begin soon need no announcement; the end of the song is a break as well.
        assert_eq!(shown(&stage(&[line(2_000, "a"), line(5_000, "")], 20_000)), [(2_000, "a"), (5_000, "")]);
        assert_eq!(shown(&stage(&[line(2_000, "a"), line(5_000, "")], 0)), [(2_000, "a")]);
        assert_eq!(stage(&[], 1000), []);
    }

    #[test]
    fn lrclib_is_asked_for_exactly_this_track() {
        let (s, yt) = serve(|_| Resp::json(&json!({"plainLyrics": "p", "syncedLyrics": "[00:01.00]one"})));
        let l = fetch(&yt, &track()).unwrap().unwrap();
        assert_eq!((l.synced, &l.lines[..], l.source), (true, &[line(1000, "one")][..], "LRCLIB"));
        let r = &s.requests("/api/get")[0];
        assert_eq!(
            r.path,
            "/api/get?artist_name=Tulus&track_name=Hati-Hati%20%26%20di%20Jalan%3F&album_name=Manusia&duration=242"
        );
        assert_eq!(r.headers["user-agent"], "nadavoria");
        assert_eq!(s.count("/player"), 0);
    }

    #[test]
    fn plain_words_and_none_at_all() {
        let (_s, yt) = serve(|_| Resp::json(&json!({"plainLyrics": "one\n\ntwo\n", "syncedLyrics": null})));
        let l = fetch(&yt, &track()).unwrap().unwrap();
        assert!(!l.synced);
        assert_eq!(l.lines.iter().map(|l| &*l.text).collect::<Vec<_>>(), ["one", "", "two"]);
        let (s, yt) = serve(|_| Resp::json(&json!({"instrumental": true, "plainLyrics": null, "syncedLyrics": null})));
        assert_eq!(fetch(&yt, &track()).unwrap(), None);
        assert_eq!(s.count("/player"), 0, "an instrumental has no words to look for");
    }

    #[test]
    fn an_unknown_album_is_left_out() {
        let (s, yt) = serve(|r| {
            if r.path.contains("album_name") { Resp::new(404, "") } else { Resp::json(&json!({"plainLyrics": "p"})) }
        });
        assert!(fetch(&yt, &track()).unwrap().is_some());
        assert_eq!(s.count("/api/get"), 2);
    }

    #[test]
    fn captions_stand_in() {
        let (s, yt) = serve(|_| Resp::new(404, ""));
        let l = fetch(&yt, &track()).unwrap().unwrap();
        assert_eq!((l.synced, l.source), (true, "YouTube captions"));
        assert_eq!(l.lines[0], line(1000, "la la la"));
        assert!(l.lines.iter().any(|l| l.text == "second line here"));
        assert!(l.lines.iter().all(|l| !l.text.trim().is_empty() && !l.text.contains('\n')));
        let asked = s.requests("/api/timedtext");
        assert_eq!(asked.len(), 1);
        assert!(asked[0].path.ends_with("&lang=en&fmt=json3") && !asked[0].path.contains("kind=asr"));
    }

    #[test]
    fn captions_a_machine_heard_are_not_lyrics() {
        let only = |kind: &str, url: &str| json!({"captions": {"playerCaptionsTracklistRenderer": {"captionTracks": [{"baseUrl": url, "kind": kind}]}}});
        assert_eq!(caption_url(&only("asr", "https://www.youtube.com/api/timedtext?v=1"), "x"), None);
        let ok = "https://www.youtube.com/api/timedtext?v=1";
        assert_eq!(caption_url(&only("", ok), "x"), Some(format!("{ok}&fmt=json3")));
        assert_eq!(caption_url(&only("", "https://evil.example/api/timedtext?v=1"), "x"), None);
        assert_eq!(caption_url(&json!({}), "x"), None);
    }

    #[test]
    fn trouble_is_told_apart_from_no_lyrics() {
        let (_s, yt) = serve(|_| Resp::new(500, ""));
        assert!(fetch(&yt, &track()).unwrap().is_some(), "captions help here, too");
        let s = TestServer::start(|_| Resp::new(500, ""));
        let yt = InnerTube::new(Http::new(None).unwrap(), Origins::all(&s.base));
        assert!(fetch(&yt, &track()).is_err());
    }
}
