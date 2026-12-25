//! The words of a track, from whoever has them best timed.

mod fit;
mod ttml;

use std::time::Duration;

use serde_json::{Value, json};

use crate::{
    account::is_youtube,
    catalog,
    error::{Error, Result},
    innertube::{Client, InnerTube, valid_video_id},
    model::{Filter, Item, Track},
    parse,
};

#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    pub at_ms: u32,
    pub text: String,
}

/// Who wrote the lyrics down, and their page.
#[derive(Clone, PartialEq, Debug)]
pub struct Credit {
    pub name: String,
    pub url: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Lyrics {
    pub source: &'static str,
    /// Whether the times of the lines mean anything.
    pub synced: bool,
    pub lines: Vec<Line>,
    /// The page of these lyrics, where the source asks for a link.
    pub page: Option<String>,
    pub by: Option<Credit>,
}

/// Where Unison's lyrics and the people who wrote them have their pages.
pub const UNISON: &str = "https://unison.betterlyrics.org/";
const AGENT: &str = concat!("Nadavoria/", env!("CARGO_PKG_VERSION"));
/// LRCLIB sends all lyrics it found at once.
const MAX_ANSWER: u64 = 4 << 20;
/// How long one service may take, as others are still to be asked.
const PATIENCE: Duration = Duration::from_secs(6);
/// Two lengths further apart than this are of two recordings.
const SAME_LENGTH_MS: i64 = 2_000;

/// Best first: timed to this very video or moved to fit it, then to the same recording, then the rest.
const LADDER: [fn(&InnerTube, &Track) -> Result<Found>; 7] = [unison, video, apple, qq, lrclib, captions, tab];

pub fn fetch(yt: &InnerTube, t: &Track) -> Result<Option<Lyrics>> {
    let mut trouble = None;
    for ask in LADDER {
        match ask(yt, t) {
            Ok(Found::Words(l)) => return Ok(Some(l)),
            Ok(Found::Instrumental) => return Ok(None),
            Ok(Found::Unknown) => {}
            Err(e) => trouble = Some(e),
        }
    }
    // With one of them silent it stays unknown whether there are words.
    trouble.map_or(Ok(None), Err)
}

enum Found {
    Words(Lyrics),
    Instrumental,
    Unknown,
}

fn found(source: &'static str, synced: bool, lines: Vec<Line>) -> Found {
    if lines.iter().all(|l| l.text.is_empty()) {
        return Found::Unknown;
    }
    Found::Words(Lyrics { source, synced, lines, page: None, by: None })
}

fn untimed(text: &str) -> Vec<Line> {
    text.trim().lines().map(|l| Line { at_ms: 0, text: l.trim().into() }).collect()
}

/// What a service knows. None when it has nothing, wants a key for it, or was asked too often.
fn ask(yt: &InnerTube, url: &str) -> Result<Option<Value>> {
    let (status, body) = yt.http.get_within(PATIENCE, url, &[("User-Agent", AGENT.into())], MAX_ANSWER)?;
    match status {
        200 => serde_json::from_slice(&body).map(Some).map_err(|_| Error::Parse("lyrics")),
        401 | 404 | 429 => Ok(None),
        code => Err(Error::Http(code)),
    }
}

/// Whether something of this length can be the track. An unknown length can be anything.
fn as_long(ms: Option<i64>, t: &Track) -> bool {
    t.duration_s == 0 || ms.is_none_or(|ms| (ms - i64::from(t.duration_s) * 1000).abs() <= SAME_LENGTH_MS)
}

/// Lyrics that people timed to the video itself.
fn unison(yt: &InnerTube, t: &Track) -> Result<Found> {
    if !valid_video_id(&t.video_id) {
        return Ok(Found::Unknown);
    }
    let Some(v) = ask(yt, &format!("{}/lyrics?v={}", yt.origins.unison, t.video_id))? else {
        return Ok(Found::Unknown);
    };
    let v = &v["data"];
    let words = v["lyrics"].as_str().unwrap_or_default();
    let (synced, lines) = match v["format"].as_str() {
        Some("ttml") => (true, ttml::lines(words)),
        Some("lrc") => (true, parse_lrc(words)),
        _ => (false, untimed(words)),
    };
    let mut found = found("Unison", synced, lines);
    if let Found::Words(l) = &mut found {
        l.page = Some(format!("{UNISON}song/{}", t.video_id));
        let by = |k: &str| v["submitter"][k].as_str().map(str::trim).filter(|s| !s.is_empty());
        l.by = by("displayName")
            .zip(by("keyId"))
            .map(|(name, key)| Credit { name: name.into(), url: format!("{UNISON}curator/{}", percent(key)) });
    }
    Ok(found)
}

/// A video of a song has an intro, or scenes in between: takes the song's lyrics and moves them to where
/// YouTube hears the words.
fn video(yt: &InnerTube, t: &Track) -> Result<Found> {
    // Songs come with an album.
    if !t.album.is_empty() {
        return Ok(Found::Unknown);
    }
    let asked = json!({"query": format!("{} {}", t.artist, t.title), "params": Filter::Songs.params()});
    let found = parse::search(&catalog::call(yt, vec![], "search", asked)?);
    let Some(song) = found.into_iter().find_map(|i| if let Item::Track(t) = i { Some(t) } else { None }) else {
        return Ok(Found::Unknown);
    };
    let mut lyrics = None;
    for ask in [apple, qq, lrclib] {
        if let Ok(Found::Words(l)) = ask(yt, &song)
            && l.synced
        {
            lyrics = Some(l);
            break;
        }
    }
    let Some(mut lyrics) = lyrics else { return Ok(Found::Unknown) };
    let player = yt.player(Client::Vision, &t.video_id)?.json;
    let mut tracks = caption_tracks(&player).to_vec();
    // What a machine heard has a time for each word.
    tracks.sort_by_key(|c| c["kind"] != "asr");
    for url in tracks.iter().filter_map(|c| caption_url(c, &yt.origins.www)).take(3) {
        let Ok(captions) = caption(yt, &url) else { continue };
        if let Some(lines) = fit::fit(&lyrics.lines, &fit::heard(&captions)) {
            lyrics.lines = lines;
            return Ok(Found::Words(lyrics));
        }
    }
    let long =
        player.pointer("/videoDetails/lengthSeconds").and_then(Value::as_str).and_then(|s| s.parse::<i64>().ok());
    let same = ttml::same_song(&song.title, &t.title) && long.is_some_and(|s| as_long(Some(s * 1000), &song));
    Ok(if same { Found::Words(lyrics) } else { Found::Unknown })
}

fn better(yt: &InnerTube, t: &Track, path: &str) -> Result<Option<Value>> {
    let mut url = format!("{}{path}?s={}&a={}", yt.origins.better, percent(&t.title), percent(&t.artist));
    if !t.album.is_empty() {
        url += &format!("&al={}", percent(&t.album));
    }
    if t.duration_s > 0 {
        url += &format!("&d={}", t.duration_s);
    }
    ask(yt, &url)
}

/// Apple Music's lyrics.
fn apple(yt: &InnerTube, t: &Track) -> Result<Found> {
    let v = better(yt, t, "/getLyrics")?.unwrap_or_default();
    let sheet = v["ttml"].as_str().unwrap_or_default();
    if !as_long(ttml::length(sheet).map(i64::from), t) {
        return Ok(Found::Unknown);
    }
    Ok(found("Better Lyrics", true, ttml::lines(sheet)))
}

fn qq(yt: &InnerTube, t: &Track) -> Result<Found> {
    let v = better(yt, t, "/qq/getLyrics")?.unwrap_or_default();
    Ok(found("QQ Music, by Better Lyrics", true, ttml::qrc(v["lyrics"].as_str().unwrap_or_default(), &t.title)))
}

/// LRCLIB has many sheets for a song. Those of the track's length vote on when the words begin,
/// for some are another version's; among those that agree, the one with the finest lines is best.
fn lrclib(yt: &InnerTube, t: &Track) -> Result<Found> {
    let song = format!("artist_name={}&track_name={}", percent(&t.artist), percent(&t.title));
    let all = ask(yt, &format!("{}/api/search?{song}", yt.origins.lrclib))?.unwrap_or_default();
    let ms = |r: &Value| r["duration"].as_f64().map_or(0, |s| (s * 1000.0) as i64);
    let mut near = all.as_array().cloned().unwrap_or_default();
    near.retain(|r| as_long(Some(ms(r)), t));
    if near.is_empty() {
        // A search ends after 20 of them.
        let long = if t.duration_s > 0 { format!("&duration={}", t.duration_s) } else { String::new() };
        near.extend(ask(yt, &format!("{}/api/get?{song}{long}", yt.origins.lrclib))?);
    }
    let sung = |l: &Line| !l.text.is_empty();
    let sheets: Vec<Vec<Line>> = near
        .iter()
        .map(|r| parse_lrc(r["syncedLyrics"].as_str().unwrap_or_default()))
        // One that is silent for half of the track was timed to something shorter.
        .filter(|s| s.iter().rfind(|l| sung(l)).is_some_and(|l| l.at_ms >= t.duration_s.saturating_mul(500)))
        .collect();
    let start = |s: &[Line]| s.iter().find(|l| sung(l)).map_or(0, |l| l.at_ms);
    // The first of equals, so the order is turned around.
    let best = sheets.iter().rev().max_by_key(|s| {
        let votes = sheets.iter().filter(|o| start(o).abs_diff(start(s)) <= 1_000).count();
        let words: Vec<_> = s.iter().filter(|l| sung(l)).collect();
        let piled = words.windows(2).any(|w| w[1].at_ms - w[0].at_ms < 300);
        (votes, !piled, words.len())
    });
    if let Some(s) = best {
        return Ok(found("LRCLIB", true, s.clone()));
    }
    let plain = near.iter().filter_map(|r| r["plainLyrics"].as_str()).find(|p| !p.trim().is_empty());
    Ok(match plain {
        Some(p) => found("LRCLIB", false, untimed(p)),
        None if near.iter().any(|r| r["instrumental"] == true) => Found::Instrumental,
        None => Found::Unknown,
    })
}

/// The words YouTube Music itself shows, which come without times.
fn tab(yt: &InnerTube, t: &Track) -> Result<Found> {
    let next = catalog::call(yt, vec![], "next", json!({"videoId": t.video_id}))?;
    let Some(id) = find(&next, &|v| v.as_str().is_some_and(|s| s.starts_with("MPLY"))) else {
        return Ok(Found::Unknown);
    };
    let page = catalog::call(yt, vec![], "browse", json!({"browseId": id}))?;
    let words = find(&page, &|v| v.get("musicDescriptionShelfRenderer").is_some())
        .map_or(String::new(), |v| parse::text(&v["musicDescriptionShelfRenderer"]["description"]));
    Ok(found("YouTube Music", false, untimed(&words)))
}

/// The first value inside of `v` that fits.
fn find<'a>(v: &'a Value, fits: &dyn Fn(&Value) -> bool) -> Option<&'a Value> {
    if fits(v) {
        return Some(v);
    }
    match v {
        Value::Array(a) => a.iter().find_map(|v| find(v, fits)),
        Value::Object(o) => o.values().find_map(|v| find(v, fits)),
        _ => None,
    }
}

fn percent(s: &str) -> String {
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"-._~".contains(&b);
    s.bytes().map(|b| if safe(b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Captions that people wrote.
fn captions(yt: &InnerTube, t: &Track) -> Result<Found> {
    let player = yt.player(Client::Vision, &t.video_id)?.json;
    let Some(url) = written(&player, &yt.origins.www) else { return Ok(Found::Unknown) };
    let v = caption(yt, &url)?;
    let lines = v["events"].as_array().into_iter().flatten().filter_map(|e| {
        let parts = e["segs"].as_array()?.iter().filter_map(|s| s["utf8"].as_str());
        let text = parts.collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
        let at_ms = e["tStartMs"].as_u64()?.try_into().ok()?;
        (!text.is_empty()).then_some(Line { at_ms, text })
    });
    Ok(found("YouTube captions", true, lines.collect()))
}

fn caption(yt: &InnerTube, url: &str) -> Result<Value> {
    let (status, body) = yt.http.get(url, &Client::Vision.headers(), MAX_ANSWER)?;
    if status != 200 {
        return Err(Error::Http(status));
    }
    serde_json::from_slice(&body).map_err(|_| Error::Parse("captions"))
}

fn caption_tracks(player: &Value) -> &[Value] {
    let tracks = player.pointer("/captions/playerCaptionsTracklistRenderer/captionTracks");
    tracks.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn caption_url(track: &Value, www: &str) -> Option<String> {
    let url = track["baseUrl"].as_str()?;
    (is_youtube(url) || url.starts_with(&format!("{www}/"))).then(|| format!("{url}&fmt=json3"))
}

/// The captions people wrote: in the track's main language, or the first there are.
fn written(player: &Value, www: &str) -> Option<String> {
    let tracks = caption_tracks(player);
    let main = player
        .pointer("/captions/playerCaptionsTracklistRenderer/audioTracks/0/defaultCaptionTrackIndex")
        .and_then(Value::as_u64);
    let track = main.and_then(|i| tracks.get(i as usize)).into_iter().chain(tracks).find(|t| t["kind"] != "asr")?;
    caption_url(track, www)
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
    /// Services as `hook` has them, which know nothing by themselves; YouTube with the recorded captions.
    fn serve(hook: impl Fn(&Req) -> Option<Resp> + Send + Sync + 'static) -> (TestServer, InnerTube) {
        let base = std::sync::Arc::new(std::sync::OnceLock::<String>::new());
        let b = base.clone();
        let s = TestServer::start(move |r| {
            if let Some(answer) = hook(r) {
                answer
            } else if r.path.contains("visitor_id") {
                Resp::json(&json!({"responseContext": {"visitorData": "V"}}))
            } else if r.path.contains("/player") {
                Resp::json(&fixture("visionos-player-captions", b.get().unwrap()))
            } else if r.path.contains("/api/timedtext") {
                Resp::json(&fixture("timedtext-json3", ""))
            } else {
                Resp::new(404, "")
            }
        });
        base.set(s.base.clone()).unwrap();
        let yt = InnerTube::new(Http::new(None).unwrap(), Origins::all(&s.base));
        (s, yt)
    }
    /// Answers one path, the start of which is given.
    fn only(path: &'static str, v: Value) -> impl Fn(&Req) -> Option<Resp> {
        move |r| r.path.starts_with(path).then(|| Resp::json(&v))
    }
    fn sheet(duration: Value, lrc: &str) -> Value {
        json!({"duration": duration, "syncedLyrics": lrc, "plainLyrics": "plain"})
    }
    fn found_by(hook: impl Fn(&Req) -> Option<Resp> + Send + Sync + 'static) -> Lyrics {
        fetch(&serve(hook).1, &track()).unwrap().unwrap()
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
    fn unison_knows_the_video_and_who_to_thank() {
        let data = |format: &str, words: &str| json!({"data": {"format": format, "lyrics": words, "submitter": {"displayName": "Ann", "keyId": "a/b"}}});
        let (s, yt) = serve(only("/lyrics?", data("ttml", "<body dur=\"9\"><p begin=\"1\">one</p>")));
        let l = fetch(&yt, &track()).unwrap().unwrap();
        assert_eq!((l.source, l.synced, &l.lines[..]), ("Unison", true, &[line(1000, "one")][..]));
        assert_eq!(l.page.as_deref(), Some("https://unison.betterlyrics.org/song/3IUqoyTxEU8"));
        let by = l.by.unwrap();
        assert_eq!((&*by.name, &*by.url), ("Ann", "https://unison.betterlyrics.org/curator/a%2Fb"));
        let asked = s.seen.lock().unwrap();
        assert_eq!((asked.len(), &*asked[0].path), (1, "/lyrics?v=3IUqoyTxEU8"), "nobody else is asked");
        assert_eq!(asked[0].headers["user-agent"], AGENT);
        assert_eq!(found_by(only("/lyrics?", data("lrc", "[00:02.00]two"))).lines, [line(2000, "two")]);
        assert!(!found_by(only("/lyrics?", data("plain", "one\ntwo"))).synced);
        assert_eq!(found_by(only("/lyrics?", json!({"success": false}))).source, "YouTube captions");
    }

    #[test]
    fn apples_lyrics_are_for_a_recording_as_long() {
        let sung = |dur: &str| only("/getLyrics", json!({"ttml": format!("<body{dur}><p begin=\"1\">one</p></body>")}));
        let (s, yt) = serve(sung(" dur=\"4:03.9\""));
        assert_eq!(fetch(&yt, &track()).unwrap().unwrap().source, "Better Lyrics");
        let path = "/getLyrics?s=Hati-Hati%20%26%20di%20Jalan%3F&a=Tulus&al=Manusia&d=242";
        assert_eq!(s.requests("/getLyrics")[0].path, path);
        assert_eq!(found_by(sung("")).source, "Better Lyrics");
        assert_eq!(found_by(sung(" dur=\"4:04.1\"")).source, "YouTube captions", "another recording");
        let (s, yt) = serve(sung(" dur=\"9:00\""));
        let unknown = Track { duration_s: 0, album: String::new(), ..track() };
        assert_eq!(fetch(&yt, &unknown).unwrap().unwrap().source, "Better Lyrics");
        assert_eq!(s.requests("/getLyrics")[0].path, "/getLyrics?s=Hati-Hati%20%26%20di%20Jalan%3F&a=Tulus");
    }

    #[test]
    fn qqs_lyrics_are_of_the_same_song() {
        let of = |ti: &str| {
            let sheet = format!("LyricContent=\"[ti:{ti}]\n[1000,5]one(1000,5)\"/>");
            only("/qq/getLyrics", json!({"lyrics": sheet}))
        };
        assert_eq!(found_by(of("Hati-Hati & di Jalan?")).source, "QQ Music, by Better Lyrics");
        assert_eq!(found_by(of("Hati-Hati (live)")).source, "YouTube captions");
    }

    #[test]
    fn lrclibs_sheets_vote_on_the_time() {
        let sheets = json!([
            sheet(json!(242), "[00:50.00]a\n[03:00.00]b\n[03:10.00]c\n[03:20.00]d"),
            sheet(json!(243), "[00:10.00]a and b\n[03:00.00]c"),
            sheet(json!(244.0), "[00:10.50]a\n[03:00.00]b\n[03:10.00]c"),
            sheet(json!(242), "[00:10.40]a\n[03:00.00]b\n[03:00.10]c\n[03:20.00]d"),
            sheet(json!(260), "[00:50.00]a\n[03:30.00]b"),
            sheet(json!(null), "[00:50.00]a\n[03:30.00]b"),
        ]);
        let (s, yt) = serve(only("/api/search", sheets));
        let l = fetch(&yt, &track()).unwrap().unwrap();
        assert_eq!((l.source, l.synced, l.lines[0].at_ms, l.lines.len()), ("LRCLIB", true, 10_500, 3));
        let r = &s.requests("/api/search")[0];
        assert_eq!(r.path, "/api/search?artist_name=Tulus&track_name=Hati-Hati%20%26%20di%20Jalan%3F");
        assert_eq!((s.count("/api/get"), s.count("/player")), (0, 0));
    }

    #[test]
    fn a_length_the_search_did_not_show_is_asked_for() {
        let (s, yt) = serve(|r| {
            let far = || Resp::json(&json!([sheet(json!(200), "[02:00.00]far")]));
            let near = || Resp::json(&sheet(json!(242), "[02:30.00]near"));
            let search = r.path.starts_with("/api/search");
            if search { Some(far()) } else { r.path.starts_with("/api/get").then(near) }
        });
        assert_eq!(fetch(&yt, &track()).unwrap().unwrap().lines, [line(150_000, "near")]);
        assert!(s.requests("/api/get")[0].path.ends_with("&duration=242"));
    }

    #[test]
    fn times_of_a_much_shorter_version_are_not_shown() {
        let l = found_by(only("/api/search", json!([sheet(json!(242), "[00:10.00]a\n[02:00.00]b")])));
        assert_eq!((l.synced, l.lines), (false, vec![line(0, "plain")]), "the words are right all the same");
    }

    #[test]
    fn plain_words_and_none_at_all() {
        let l = found_by(only("/api/search", json!([{"duration": 242, "plainLyrics": "one\n\ntwo\n"}])));
        assert!(!l.synced);
        assert_eq!(l.lines.iter().map(|l| &*l.text).collect::<Vec<_>>(), ["one", "", "two"]);
        let (s, yt) = serve(only("/api/search", json!([{"duration": 242, "instrumental": true}])));
        assert_eq!(fetch(&yt, &track()).unwrap(), None);
        assert_eq!(s.count("/player"), 0, "an instrumental has no words to look for");
    }

    #[test]
    fn youtube_musics_own_words_come_last() {
        let (_s, yt) = serve(|r| {
            let shelf =
                json!({"x": [{"musicDescriptionShelfRenderer": {"description": {"runs": [{"text": "one\r\ntwo"}]}}}]});
            let v = match () {
                _ if r.path.contains("/player") => json!({}),
                _ if r.path.contains("/next") => json!({"tabs": [{"id": "x"}, {"browseId": "MPLYt_1"}]}),
                _ if r.path.contains("/browse") && r.json()["browseId"] == "MPLYt_1" => shelf,
                _ => return None,
            };
            Some(Resp::json(&v))
        });
        let l = fetch(&yt, &track()).unwrap().unwrap();
        assert_eq!((l.source, l.synced, l.lines), ("YouTube Music", false, vec![line(0, "one"), line(0, "two")]));
        let nothing = |r: &Req| {
            let youtube = r.path.contains("/player") || r.path.contains("/next");
            youtube.then(|| Resp::json(&json!({})))
        };
        assert_eq!(fetch(&serve(nothing).1, &track()).unwrap(), None);
    }

    #[test]
    fn a_videos_lyrics_are_the_songs_where_they_are_heard() {
        let words = ["one fine", "two more", "three birds", "four winds", "five seas", "six feet"];
        let long = std::sync::Arc::new(std::sync::Mutex::new("60"));
        let (video_long, heard) = (long.clone(), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)));
        let is_heard = heard.clone();
        let (s, yt) = serve(move |r| {
            let row = |i: usize| (10 + i * 5, words[i]);
            if r.path.contains("visitor_id") {
                return None;
            }
            Some(Resp::json(&if r.path.contains("/search?") && r.path.contains("youtubei") {
                assert_eq!(r.json()["query"], "Tulus Hati-Hati & di Jalan?");
                fixture("search-songs", "")
            } else if r.path.starts_with("/getLyrics") {
                let lines = (0..6).map(row).map(|(at, w)| format!("<p begin=\"{at}\">{w}</p>")).collect::<String>();
                json!({"ttml": lines})
            } else if r.path.contains("/player") {
                let url = format!("http://{}/api/timedtext?v=1", r.headers["host"]);
                json!({"videoDetails": {"lengthSeconds": *video_long.lock().unwrap()}, "captions": {"playerCaptionsTracklistRenderer": {"captionTracks": [{"baseUrl": url, "kind": "asr"}]}}})
            } else if r.path.contains("/api/timedtext") && is_heard.load(std::sync::atomic::Ordering::Relaxed) {
                let event = |(at, w): (usize, &str)| json!({"tStartMs": at * 1000 + 11_600, "segs": [{"utf8": w}]});
                json!({"events": (0..6).map(row).map(event).collect::<Vec<_>>()})
            } else {
                return Some(Resp::new(404, ""));
            }))
        });
        let video = Track { album: String::new(), duration_s: 0, ..track() };
        let l = fetch(&yt, &video).unwrap().unwrap();
        assert_eq!((l.source, l.lines.len(), l.lines[0].at_ms), ("Better Lyrics", 6, 21_600));
        assert!(!s.requests("/getLyrics")[0].path.contains("Hati"), "the song that was found is asked for");
        // Unheard, they are right only for a video of the song's name and length.
        heard.store(false, std::sync::atomic::Ordering::Relaxed);
        *long.lock().unwrap() = "9999";
        let (before, _) = (s.count("/getLyrics"), fetch(&yt, &video));
        assert_eq!(s.count("/getLyrics"), before + 2, "it goes on to ask for the video itself");
    }

    #[test]
    fn captions_stand_in() {
        let (s, yt) = serve(|_| None);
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
        assert_eq!(written(&only("asr", "https://www.youtube.com/api/timedtext?v=1"), "x"), None);
        let ok = "https://www.youtube.com/api/timedtext?v=1";
        assert_eq!(written(&only("", ok), "x"), Some(format!("{ok}&fmt=json3")));
        assert_eq!(written(&only("", "https://evil.example/api/timedtext?v=1"), "x"), None);
        assert_eq!(written(&json!({}), "x"), None);
    }

    #[test]
    fn trouble_is_told_apart_from_no_lyrics() {
        for trouble in [401, 429, 500] {
            let silent = move |r: &Req| {
                (!r.path.contains("youtubei") && !r.path.contains("timed")).then(|| Resp::new(trouble, ""))
            };
            assert_eq!(found_by(silent).source, "YouTube captions", "captions help here, too");
        }
        let lost = |r: &Req| r.path.starts_with("/lyrics").then(Resp::hang_up);
        assert_eq!(found_by(lost).source, "YouTube captions");
        let s = TestServer::start(|_| Resp::new(500, ""));
        let yt = InnerTube::new(Http::new(None).unwrap(), Origins::all(&s.base));
        assert!(fetch(&yt, &track()).is_err());
    }
}
