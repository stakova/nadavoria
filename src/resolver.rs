//! From a video id to a stream that was checked to play through.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

use serde_json::Value;

#[cfg(test)]
use crate::net::{Http, Origins};
use crate::{
    error::{Error, Result},
    fallback::{self, Rest, YtDlp},
    formats::{Container, Picked, Quality, pick_audio},
    innertube::{Client, InnerTube, valid_video_id},
    live::Live,
    log,
    net::{host, query},
};

/// A stream is asked for again this long before YouTube stops serving it.
const EXPIRY_MARGIN: u64 = 30 * 60;
const TOTAL_TIME: Duration = Duration::from_secs(90);
/// In this order. About 3 of 10 visitors get only the start of a file (measured 2026-12-24, when no iOS
/// answer got more), so the first client is asked with several.
const ASKED: [Client; 6] =
    [Client::Vision, Client::Ios, Client::Vision, Client::Vision, Client::Vision, Client::Vision];
const QUICK_TIME: Duration = Duration::from_secs(30);
const CUT_OFF: &str = "YouTube does not serve all of this track";
const NO_AUDIO: &str = "YouTube listed no audio this app can play";

/// Whether a refusal, after all tries, is about the track and not about who asks.
fn at_fault(why: &str) -> bool {
    why == NO_AUDIO || why == CUT_OFF
}

#[derive(Clone)]
pub struct Stream {
    pub video_id: String,
    /// The same file on each server that holds it. Never log these: they carry the user's IP.
    pub urls: Vec<String>,
    pub itag: u32,
    pub container: Container,
    pub bitrate: u32,
    pub size: u64,
    pub duration_ms: u64,
    pub expires_at: u64,
    pub client: &'static str,
}

pub enum Resolved {
    File(Stream),
    Live { manifest: String },
}

pub struct Resolver {
    pub yt: Arc<InnerTube>,
    quality: Mutex<Quality>,
    streams: Mutex<HashMap<String, Stream>>,
    /// Asked for what the player API refuses. Set as soon as there is one.
    pub ytdlp: OnceLock<YtDlp>,
    rest: Mutex<Rest>,
}

impl Resolver {
    pub fn new(yt: Arc<InnerTube>, quality: Quality) -> Resolver {
        Resolver {
            yt,
            quality: Mutex::new(quality),
            streams: Mutex::default(),
            ytdlp: OnceLock::new(),
            rest: Mutex::default(),
        }
    }

    pub fn set_quality(&self, q: Quality) {
        *self.quality.lock().unwrap() = q;
        self.streams.lock().unwrap().clear();
    }

    /// The live stream behind a manifest that `resolve` gave.
    pub fn live(&self, manifest: &str) -> Result<Live> {
        Live::open(self.yt.clone(), manifest, *self.quality.lock().unwrap())
    }

    pub fn forget(&self, video_id: &str) {
        self.streams.lock().unwrap().remove(video_id);
    }

    pub fn resolve(&self, video_id: &str) -> Result<Resolved> {
        if !valid_video_id(video_id) {
            return Err(Error::Unplayable("This is not a video id".into()));
        }
        let now = self.yt.now();
        {
            let mut streams = self.streams.lock().unwrap();
            streams.retain(|_, s| s.expires_at > now + EXPIRY_MARGIN);
            if let Some(s) = streams.get(video_id) {
                return Ok(Resolved::File(s.clone()));
            }
        }
        let quality = *self.quality.lock().unwrap();
        let resolved = self.find(video_id, quality).map_err(|e| match e {
            Error::Refused(why) if at_fault(&why) => Error::Unplayable(why),
            e => e,
        })?;
        if let Resolved::File(s) = &resolved {
            log::line(&format!(
                "{video_id}: {} itag {} at {} bit/s from {}, until {}",
                s.client,
                s.itag,
                s.bitrate,
                host(&s.urls[0]),
                s.expires_at
            ));
            self.streams.lock().unwrap().insert(video_id.into(), s.clone());
        }
        Ok(resolved)
    }

    /// Asks YouTube, and yt-dlp for what YouTube refuses.
    fn find(&self, video_id: &str, quality: Quality) -> Result<Resolved> {
        let start = Instant::now();
        let Some(ytdlp) = self.ytdlp.get() else { return self.direct(video_id, quality) };
        let mut why = Error::Refused("YouTube refused to send this track; try again in a while".into());
        if !self.rest.lock().unwrap().resting(self.yt.now()) {
            match self.direct(video_id, quality) {
                Ok(r) => {
                    self.rest.lock().unwrap().succeeded();
                    return Ok(r);
                }
                Err(e @ Error::Unplayable(_)) => return Err(e),
                Err(e) => why = e,
            }
            if matches!(&why, Error::Refused(w) if !at_fault(w)) {
                self.rest.lock().unwrap().refused(self.yt.now());
            }
        }
        log::line(&format!("{video_id}: {why}; asking yt-dlp"));
        let no_audio = matches!(&why, Error::Refused(w) if w == NO_AUDIO);
        // Without a network the full run would only take longer to find nothing.
        let runs: &[bool] = match why {
            _ if no_audio => &[false],
            Error::Net(_) => &[true],
            _ => &[true, false],
        };
        for &quick in runs {
            let left = TOTAL_TIME.saturating_sub(start.elapsed());
            let budget = if quick { left.min(QUICK_TIME) } else { left };
            match self.rescue(ytdlp, video_id, quality, quick, budget) {
                Ok(s) => return Ok(Resolved::File(s)),
                Err(e) => log::line(&format!("{video_id}: yt-dlp, quick {quick}: {e}")),
            }
        }
        Err(why)
    }

    fn rescue(&self, ytdlp: &YtDlp, id: &str, q: Quality, quick: bool, budget: Duration) -> Result<Stream> {
        let (picked, available_at) = fallback::read(&(ytdlp.run)(&ytdlp.args(id, q, quick), budget)?)?;
        std::thread::sleep(fallback::wait(available_at, self.yt.now()));
        self.checked(id, "yt-dlp", picked)
    }

    /// YouTube's player API, with a new visitor whenever one is not trusted.
    fn direct(&self, video_id: &str, quality: Quality) -> Result<Resolved> {
        let start = Instant::now();
        let mut last = Error::Refused("YouTube gave no stream".into());
        let mut unplayable = 0;
        for client in ASKED {
            if start.elapsed() > TOTAL_TIME {
                break;
            }
            match self.ask(client, video_id, quality) {
                Ok(r) => return Ok(r),
                Err(e) => {
                    unplayable = if matches!(e, Error::Unplayable(_)) { unplayable + 1 } else { 0 };
                    last = e;
                    if unplayable == 2 {
                        break;
                    }
                }
            }
        }
        Err(last)
    }

    fn ask(&self, client: Client, video_id: &str, quality: Quality) -> Result<Resolved> {
        let answer = self.yt.player(client, video_id)?;
        let text = |p: &str| answer.json.pointer(p).and_then(Value::as_str).unwrap_or("");
        let (status, reason) = (text("/playabilityStatus/status"), text("/playabilityStatus/reason"));
        if status != "OK" {
            if status == "LOGIN_REQUIRED" && reason.contains("not a bot") {
                self.yt.drop_visitor(&answer.visitor);
                return Err(Error::Refused(reason.into()));
            }
            let why = if reason.is_empty() { "This video is not available" } else { reason };
            return Err(Error::Unplayable(why.into()));
        }
        if answer.json.pointer("/videoDetails/isLive") == Some(&Value::Bool(true)) {
            return match text("/streamingData/hlsManifestUrl") {
                "" => Err(Error::Unplayable("This live stream has no audio yet".into())),
                m => Ok(Resolved::Live { manifest: m.into() }),
            };
        }
        let picked = pick_audio(&answer.json, quality).ok_or_else(|| Error::Refused(NO_AUDIO.into()))?;
        let stream = self.checked(video_id, client.name(), picked);
        if matches!(stream, Err(Error::Refused(_))) {
            self.yt.drop_visitor(&answer.visitor);
        }
        stream.map(Resolved::File)
    }

    /// Some visitors get only the first minute of a file: ask for its last byte before trusting it.
    fn checked(&self, video_id: &str, client: &'static str, p: Picked) -> Result<Stream> {
        let urls = mirrors(&p.url);
        let at = p.size.map_or(0, |s| s.saturating_sub(1));
        let mut size = p.size;
        for at in std::iter::once(Some(at)).chain([None]) {
            // Without a known size the first byte tells it, and then the last one is checked.
            let Some(at) = at.or_else(|| p.size.is_none().then(|| size.unwrap_or(1) - 1)) else { break };
            let r = self.yt.http.get_range(&urls, at, at)?;
            if r.status != 206 {
                return Err(Error::Refused(CUT_OFF.into()));
            }
            size = size.or(r.total);
        }
        let size = size.filter(|s| *s > 0).ok_or(Error::Parse("no stream size"))?;
        let expires_at =
            query(&p.url, "expire").and_then(|e| e.parse().ok()).unwrap_or_else(|| self.yt.now() + 6 * 3600);
        Ok(Stream {
            video_id: video_id.into(),
            urls,
            itag: p.itag,
            container: p.container,
            bitrate: p.bitrate,
            size,
            duration_ms: p.duration_ms,
            expires_at,
            client,
        })
    }

    pub fn range(&self, s: &Stream, start: u64, end_incl: u64) -> Result<Vec<u8>> {
        let r = self.yt.http.get_range(&s.urls, start, end_incl)?;
        match r.status {
            206 if r.body.len() as u64 == end_incl - start + 1 => Ok(r.body),
            206 => Err(Error::Net("the media server sent too few bytes".into())),
            401 | 403 | 404 | 410 | 416 => Err(Error::Refused(format!("HTTP {} from the media server", r.status))),
            code => Err(Error::Http(code)),
        }
    }
}

/// Every mirror of a stream: the URL as given first, then the alternates named by its host list.
/// The `mn` parameter holds the host names, numbered by `mvi` for the first and `fvip` for the rest.
pub fn mirrors(url: &str) -> Vec<String> {
    let mut urls = vec![url.to_string()];
    let here = host(url);
    if !here.ends_with(".googlevideo.com") {
        return urls;
    }
    let names = query(url, "mn").unwrap_or("").replace("%2C", ",").replace("%2c", ",");
    for (i, name) in names.split(',').enumerate() {
        let n = query(url, if i == 0 { "mvi" } else { "fvip" }).unwrap_or("");
        let valid = !n.is_empty()
            && n.bytes().all(|b| b.is_ascii_digit())
            && !name.is_empty()
            && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        let there = format!("rr{n}---{name}.googlevideo.com");
        if !valid || urls.iter().any(|u| host(u) == there) {
            continue;
        }
        let (base, q) =
            url.replacen(here, &there, 1).split_once('?').map(|(a, b)| (a.to_string(), b.to_string())).unwrap();
        let mut q: Vec<&str> = q.split('&').filter(|p| !p.starts_with("fallback_count=")).collect();
        let count = format!("fallback_count={i}");
        if i > 0 {
            q.push(&count);
        }
        urls.push(format!("{base}?{}", q.join("&")));
    }
    urls
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testserver::{Req, Resp, TestServer, fixture};
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};

    const ID: &str = "3IUqoyTxEU8";

    /// `player` gives the answer to the n-th player call; `media` whether a range is served.
    fn serve(
        player: impl Fn(usize, &Req, &str) -> Resp + Send + Sync + 'static,
        media: impl Fn(&Req) -> bool + Send + Sync + 'static,
    ) -> TestServer {
        let (visits, plays) = (AtomicUsize::new(0), AtomicUsize::new(0));
        TestServer::start(move |r| {
            let base = format!("http://{}", r.headers["host"]);
            if r.path.contains("visitor_id") {
                let id = ["A", "B", "C", "D", "E"][visits.fetch_add(1, SeqCst) % 5];
                Resp::json(&json!({"responseContext": {"visitorData": id}}))
            } else if r.path.contains("/player") {
                let visitor = r.headers["x-goog-visitor-id"].clone();
                let mut resp = player(plays.fetch_add(1, SeqCst), r, &base);
                // Media URLs tell which visitor they were made for.
                let text = String::from_utf8(resp.body).unwrap().replace("c=VISIONOS", &format!("c={visitor}"));
                resp.body = text.into_bytes();
                resp
            } else if media(r) {
                let (a, _) = r.range().unwrap();
                let mut m = Resp::new(206, "x");
                m.headers.push(("Content-Range".into(), format!("bytes {a}-{a}/2000000")));
                m
            } else {
                Resp::new(403, "")
            }
        })
    }

    fn ok(base: &str) -> Resp {
        Resp::json(&fixture("visionos-player", base))
    }

    fn resolver(s: &TestServer) -> Resolver {
        let yt = InnerTube::new(Http::new(None).unwrap(), Origins::all(&s.base));
        Resolver::new(Arc::new(yt), Quality::Best)
    }

    fn file(r: Result<Resolved>) -> Stream {
        match r.unwrap() {
            Resolved::File(s) => s,
            Resolved::Live { .. } => panic!("live"),
        }
    }

    #[test]
    fn resolves_and_checks_the_last_byte() {
        let s = serve(|_, _, b| ok(b), |_| true);
        let st = file(resolver(&s).resolve(ID));
        assert_eq!((st.itag, st.size, st.client, st.expires_at), (251, 2000000, "VISIONOS", 4_000_000_000));
        assert_eq!(s.requests("/videoplayback")[0].range(), Some((1999999, 1999999)));
    }

    #[test]
    fn last_byte_refused_gets_new_visitor() {
        let s = serve(|_, _, b| ok(b), |r| !r.path.contains("c=A&"));
        assert_eq!(file(resolver(&s).resolve(ID)).itag, 251);
        assert_eq!(s.count("visitor_id"), 2);
    }

    #[test]
    fn several_bad_visitors_in_a_row_are_no_reason_to_give_up() {
        let s = serve(|_, _, b| ok(b), |r| r.path.contains("c=E&"));
        assert_eq!(file(resolver(&s).resolve(ID)).client, "VISIONOS");
        assert_eq!(s.count("visitor_id"), 5);
    }

    #[test]
    fn bot_check_retries_once_with_new_visitor() {
        let s = serve(
            |n, _, b| if n == 0 { Resp::json(&fixture("visionos-player-bot-check", b)) } else { ok(b) },
            |_| true,
        );
        file(resolver(&s).resolve(ID));
        assert_eq!((s.count("visitor_id"), s.count("/player")), (2, 2));
    }

    #[test]
    fn falls_back_to_ios() {
        let s = serve(
            |_, r, b| if r.headers["x-youtube-client-name"] == "101" { Resp::new(500, "") } else { ok(b) },
            |_| true,
        );
        assert_eq!(file(resolver(&s).resolve(ID)).client, "IOS");
    }

    #[test]
    fn age_gate_reports_reason() {
        let s = serve(|_, _, b| Resp::json(&fixture("visionos-player-age", b)), |_| true);
        match resolver(&s).resolve(ID) {
            Err(Error::Unplayable(why)) => assert_eq!(why, "Sign in to confirm your age"),
            other => panic!("{:?}", other.err()),
        }
        assert_eq!((s.count("/player"), s.count("visitor_id")), (2, 1));
    }

    #[test]
    fn cached_until_30_min_before_expiry() {
        let s = serve(|_, _, b| ok(b), |_| true);
        let now = Arc::new(AtomicU64::new(4_000_000_000 - 1801));
        let mut yt = InnerTube::new(Http::new(None).unwrap(), Origins::all(&s.base));
        let c = now.clone();
        yt.clock = Box::new(move || c.load(SeqCst));
        let r = Resolver::new(Arc::new(yt), Quality::Best);
        file(r.resolve(ID));
        file(r.resolve(ID));
        assert_eq!(s.count("/player"), 1);
        now.store(4_000_000_000 - 1799, SeqCst);
        file(r.resolve(ID));
        assert_eq!(s.count("/player"), 2);
        r.forget(ID);
        file(r.resolve(ID));
        assert_eq!(s.count("/player"), 3);
    }

    #[test]
    fn live_answer_is_live() {
        let s = serve(|_, _, b| Resp::json(&fixture("visionos-player-live", b)), |_| true);
        assert!(matches!(resolver(&s).resolve(ID), Ok(Resolved::Live { manifest }) if manifest.starts_with("http")));
    }

    #[test]
    fn size_is_asked_for_when_missing() {
        let s = serve(
            |_, _, b| {
                let mut v = fixture("visionos-player", b);
                for f in v["streamingData"]["adaptiveFormats"].as_array_mut().unwrap() {
                    f.as_object_mut().unwrap().remove("contentLength");
                }
                Resp::json(&v)
            },
            |_| true,
        );
        assert_eq!(file(resolver(&s).resolve(ID)).size, 2000000);
    }

    #[test]
    fn a_bad_id_asks_nothing() {
        let s = serve(|_, _, b| ok(b), |_| true);
        assert!(resolver(&s).resolve("../../x").is_err());
        assert_eq!(s.count("/"), 0);
    }

    #[test]
    fn refused_range_is_refused() {
        let s = serve(|_, _, b| ok(b), |r| r.range() == Some((1999999, 1999999)));
        let r = resolver(&s);
        let st = file(r.resolve(ID));
        assert!(matches!(r.range(&st, 0, 9), Err(Error::Refused(_))));
    }

    /// A yt-dlp that finds the test server's file, and what it was run with.
    fn rescue(r: &mut Resolver, base: &str, fails: &'static str) -> Arc<Mutex<Vec<String>>> {
        let (runs, base) = (Arc::new(Mutex::new(vec![])), base.to_string());
        let seen = runs.clone();
        r.ytdlp = OnceLock::from(YtDlp::fake(move |args, budget| {
            assert!(budget <= TOTAL_TIME);
            let kind = if args.iter().any(|a| a.contains("visionos")) { "quick" } else { "full" };
            seen.lock().unwrap().push(kind.to_string());
            if fails.contains(kind) {
                return Err(Error::Refused("yt-dlp found nothing at https://x/y".into()));
            }
            let url = format!("{base}/videoplayback?expire=4000000000&itag=251");
            Ok(json!({"url": url, "ext": "webm", "acodec": "opus", "format_id": "251", "filesize": 2000000})
                .to_string()
                .into_bytes())
        }));
        runs
    }

    #[test]
    fn yt_dlp_helps_when_youtube_refuses() {
        let s = serve(|_, _, _| Resp::new(500, ""), |_| true);
        let mut r = resolver(&s);
        let runs = rescue(&mut r, &s.base, "");
        let st = file(r.resolve(ID));
        assert_eq!((st.client, st.itag, st.size, st.expires_at), ("yt-dlp", 251, 2000000, 4_000_000_000));
        assert_eq!(s.requests("/videoplayback")[0].range(), Some((1999999, 1999999)));
        file(r.resolve(ID));
        assert_eq!(*runs.lock().unwrap(), ["quick"]);

        let runs = rescue(&mut r, &s.base, "quick");
        r.forget(ID);
        file(r.resolve(ID));
        assert_eq!(*runs.lock().unwrap(), ["quick", "full"]);
    }

    #[test]
    fn a_video_without_streams_skips_the_quick_run() {
        let s = serve(
            |_, _, b| {
                let mut v = fixture("visionos-player", b);
                v["streamingData"]["adaptiveFormats"] = json!([]);
                Resp::json(&v)
            },
            |_| true,
        );
        let mut r = resolver(&s);
        let runs = rescue(&mut r, &s.base, "");
        file(r.resolve(ID));
        assert_eq!(*runs.lock().unwrap(), ["full"]);
    }

    #[test]
    fn yt_dlp_is_not_asked_about_an_age_gate() {
        let s = serve(|_, _, b| Resp::json(&fixture("visionos-player-age", b)), |_| true);
        let mut r = resolver(&s);
        let runs = rescue(&mut r, &s.base, "");
        assert!(matches!(r.resolve(ID), Err(Error::Unplayable(_))));
        assert!(runs.lock().unwrap().is_empty());
    }

    #[test]
    fn the_last_error_is_the_players() {
        let s = serve(|_, _, b| ok(b), |_| false);
        let mut r = resolver(&s);
        let runs = rescue(&mut r, &s.base, "quick full");
        let why = r.resolve(ID).err().unwrap().to_string();
        assert_eq!(why, CUT_OFF);
        assert_eq!(runs.lock().unwrap().len(), 2);
    }

    #[test]
    fn the_player_api_rests_only_with_yt_dlp() {
        let s = serve(|_, _, b| Resp::json(&fixture("visionos-player-bot-check", b)), |_| true);
        let mut r = resolver(&s);
        for _ in 0..4 {
            assert!(r.resolve(ID).is_err());
        }
        assert_eq!(s.count("/player"), 24);
        rescue(&mut r, &s.base, "");
        for _ in 0..4 {
            file(r.resolve(ID));
            r.forget(ID);
        }
        assert_eq!(s.count("/player"), 24 + 18);
    }

    #[test]
    fn a_track_cut_off_for_every_visitor_is_at_fault_itself() {
        let s = serve(|_, _, b| ok(b), |_| false);
        assert!(matches!(resolver(&s).resolve(ID), Err(Error::Unplayable(w)) if w == CUT_OFF));
        // It says nothing about the player API, which therefore does not rest.
        let mut r = resolver(&s);
        rescue(&mut r, &s.base, "quick full");
        for _ in 0..4 {
            assert!(matches!(r.resolve(ID), Err(Error::Unplayable(_))));
        }
        assert_eq!(s.count("/player"), 5 * 6);
    }

    #[test]
    fn mirrors_from_mn() {
        let u = "https://rr3---sn-a.googlevideo.com/videoplayback?mn=sn-a%2Csn-b&mvi=3&fvip=5&itag=251";
        let m = mirrors(u);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0], u);
        assert!(m[1].starts_with("https://rr5---sn-b.googlevideo.com/videoplayback?"), "{}", m[1]);
        assert!(m[1].contains("&itag=251") && m[1].ends_with("&fallback_count=1"));
        assert_eq!(mirrors("https://example.com/a?mn=x,y").len(), 1);
        assert_eq!(mirrors("https://rr1---a.googlevideo.com/v?mn=evil.com/,x&fvip=1&mvi=1").len(), 2);
    }
}
