//! Live streams: an HLS playlist of packed AAC, read as one endless file.

use std::{
    io::{Read, Seek, SeekFrom},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel},
    },
    time::{Duration, Instant},
};

use symphonia::core::io::MediaSource;

use crate::{
    error::{Error, Result},
    formats::Quality,
    innertube::InnerTube,
    log,
};

/// Playing starts this many segments from the end, as RFC 8216 asks.
const BEHIND: u64 = 3;
/// Segments held ready: about 30 seconds of YouTube's.
const READY: usize = 6;
/// Without a new segment for this long the stream is over.
const STALE: Duration = Duration::from_secs(30);
const MAX_LIST: u64 = 4 << 20;
const MAX_SEGMENT: u64 = 8 << 20;
const TICK: Duration = Duration::from_millis(100);

/// `uri` as `base`, the address of the playlist that holds it, means it.
fn join(base: &str, uri: &str) -> String {
    if uri.contains("://") {
        return uri.into();
    }
    let base = base.split(['?', '#']).next().unwrap_or(base);
    let host_end = base.find("://").map_or(0, |i| base[i + 3..].find('/').map_or(base.len(), |j| i + 3 + j));
    match uri.strip_prefix('/') {
        Some(rest) => format!("{}/{rest}", &base[..host_end]),
        None => format!("{}/{uri}", &base[..base.rfind('/').unwrap_or(0).max(host_end)]),
    }
}

/// An attribute of a playlist's tag, without its quotes.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag.split_once(':')?.1;
    loop {
        let (key, value) = rest.split_once('=')?;
        let (value, after) = match value.strip_prefix('"') {
            Some(v) => v.split_once('"')?,
            None => value.split_at(value.find(',').unwrap_or(value.len())),
        };
        if key.trim() == name {
            return Some(value);
        }
        rest = after.strip_prefix(',')?;
    }
}

/// The address of the audio playlist that fits: 234 is AAC-LC at 44.1 kHz. 233 is HE-AAC, of which
/// the decoder plays only the core, so data saver sounds duller, at 22 kHz.
fn rendition(master: &str, base: &str, q: Quality) -> Result<String> {
    let audio = || {
        master
            .lines()
            .filter(|l| l.starts_with("#EXT-X-MEDIA:") && attribute(l, "TYPE") == Some("AUDIO"))
            .filter_map(|l| Some((attribute(l, "URI")?, attribute(l, "GROUP-ID").unwrap_or(""))))
    };
    let order = if q == Quality::Best { ["234", "233"] } else { ["233", "234"] };
    order
        .iter()
        .find_map(|n| audio().find(|(uri, group)| uri.contains(&format!("/itag/{n}/")) || group == n))
        .map(|(uri, _)| join(base, uri))
        .ok_or_else(|| Error::Unplayable("This live stream has no audio this app can play".into()))
}

#[derive(Debug, PartialEq)]
struct Playlist {
    target: f64,
    /// The number of the first segment.
    first: u64,
    segments: Vec<String>,
    ended: bool,
}

fn playlist(text: &str, base: &str) -> Result<Playlist> {
    if !text.trim_start().starts_with("#EXT") {
        return Err(Error::Parse("live playlist"));
    }
    let mut p = Playlist { target: 5.0, first: 0, segments: vec![], ended: false };
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(v) = line.strip_prefix("#EXT-X-TARGETDURATION:") {
            p.target = v.parse().unwrap_or(p.target).clamp(1.0, 30.0);
        } else if let Some(v) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            p.first = v.parse().map_err(|_| Error::Parse("live playlist"))?;
        } else if line.starts_with("#EXT-X-KEY:") && attribute(line, "METHOD") != Some("NONE") {
            return Err(Error::Unplayable("This live stream is encrypted".into()));
        } else if line == "#EXT-X-ENDLIST" {
            p.ended = true;
        } else if !line.starts_with('#') {
            p.segments.push(join(base, line));
        }
    }
    Ok(p)
}

/// Each segment begins with an ID3 tag that tells its time.
fn without_id3(segment: &[u8]) -> &[u8] {
    if segment.len() < 10 || !segment.starts_with(b"ID3") {
        return segment;
    }
    let size = segment[6..10].iter().fold(0, |n, b| n << 7 | (b & 0x7f) as usize);
    segment.get(10 + size..).unwrap_or(&[])
}

/// A live stream. Every reader begins near the live edge.
pub struct Live {
    yt: Arc<InnerTube>,
    url: String,
    failure: Mutex<Option<String>>,
}

impl Live {
    pub fn open(yt: Arc<InnerTube>, manifest: &str, q: Quality) -> Result<Live> {
        let master = yt.http.follow(manifest, MAX_LIST)?;
        let url = rendition(&String::from_utf8_lossy(&master), manifest, q)?;
        let live = Live { yt, url, failure: Mutex::default() };
        live.look()?; // so that one that never plays is known now
        Ok(live)
    }

    fn look(&self) -> Result<Playlist> {
        let text = self.yt.http.follow(&self.url, MAX_LIST)?;
        playlist(&String::from_utf8_lossy(&text), &self.url)
    }

    /// Why the last reader ended early.
    pub fn failure(&self) -> Option<String> {
        self.failure.lock().unwrap().clone()
    }

    pub fn reader(self: &Arc<Self>, cancel: Arc<AtomicBool>) -> Box<dyn MediaSource> {
        *self.failure.lock().unwrap() = None;
        let (tx, rx) = sync_channel(READY);
        let (me, wanted) = (self.clone(), Arc::new(()));
        let still = Arc::downgrade(&wanted);
        let feed = move || {
            if let Err(e) = me.feed(&tx, &still) {
                *me.failure.lock().unwrap() = Some(e.to_string());
            }
        };
        if let Err(e) = std::thread::Builder::new().name("live".into()).stack_size(256 * 1024).spawn(feed) {
            *self.failure.lock().unwrap() = Some(e.to_string());
        }
        Box::new(Reader { live: self.clone(), rx: Mutex::new(rx), cancel, now: vec![], at: 0, _wanted: wanted })
    }

    /// Sends segments until the stream ends or nobody reads.
    fn feed(&self, tx: &SyncSender<Vec<u8>>, wanted: &Weak<()>) -> Result<()> {
        let mut next = None;
        let mut news = Instant::now();
        while wanted.strong_count() > 0 {
            let asked = Instant::now();
            let p = match self.look() {
                Ok(p) => p,
                Err(e) if e.retryable() && news.elapsed() < STALE => {
                    std::thread::sleep(Duration::from_secs(1));
                    continue;
                }
                Err(e) => return Err(e),
            };
            let end = p.first + p.segments.len() as u64;
            let from = next.unwrap_or(end.saturating_sub(BEHIND)).max(p.first);
            for n in from..end {
                let url = &p.segments[(n - p.first) as usize];
                let got = self.yt.http.follow(url, MAX_SEGMENT);
                match got.or_else(|_| self.yt.http.follow(url, MAX_SEGMENT)) {
                    Ok(s) => {
                        news = Instant::now();
                        if tx.send(without_id3(&s).to_vec()).is_err() {
                            return Ok(());
                        }
                    }
                    Err(e) => log::line(&format!("live: segment left out: {e}")),
                }
                next = Some(n + 1);
            }
            if p.ended {
                return Ok(());
            }
            if news.elapsed() > STALE {
                return Err(Error::Refused("The live stream stopped".into()));
            }
            while asked.elapsed().as_secs_f64() < p.target && wanted.strong_count() > 0 {
                std::thread::sleep(TICK);
            }
        }
        Ok(())
    }
}

struct Reader {
    live: Arc<Live>,
    rx: Mutex<Receiver<Vec<u8>>>,
    cancel: Arc<AtomicBool>,
    now: Vec<u8>,
    at: usize,
    /// Gone with the reader, which ends the thread that feeds it.
    _wanted: Arc<()>,
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        while self.at == self.now.len() {
            if self.cancel.load(Relaxed) {
                return Err(std::io::Error::other("cancelled"));
            }
            match self.rx.get_mut().unwrap().recv_timeout(TICK) {
                Ok(s) => (self.now, self.at) = (s, 0),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return self.live.failure().map_or(Ok(0), |why| Err(std::io::Error::other(why)));
                }
            }
        }
        let n = buf.len().min(self.now.len() - self.at);
        buf[..n].copy_from_slice(&self.now[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

impl Seek for Reader {
    fn seek(&mut self, _: SeekFrom) -> std::io::Result<u64> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

impl MediaSource for Reader {
    fn is_seekable(&self) -> bool {
        false
    }
    fn byte_len(&self) -> Option<u64> {
        None
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{
        net::{Http, Origins},
        testserver::{Req, Resp, TestServer},
    };
    use std::{
        io::Read,
        sync::atomic::{AtomicUsize, Ordering::Relaxed},
        time::{Duration, Instant},
    };

    const MASTER: &str = "#EXTM3U\n\
        #EXT-X-MEDIA:URI=\"/hls/itag/233/index.m3u8\",TYPE=AUDIO,GROUP-ID=\"233\",NAME=\"Default\"\n\
        #EXT-X-MEDIA:URI=\"/hls/itag/234/index.m3u8\",TYPE=AUDIO,GROUP-ID=\"234\",NAME=\"Default\"\n\
        #EXT-X-STREAM-INF:BANDWIDTH=507418,AUDIO=\"234\"\nhttps://x/itag/93/index.m3u8\n";

    fn media(first: usize, n: usize, end: &str) -> String {
        let segments: String = (first..first + n).map(|i| format!("#EXTINF:1.0,\nseg/{i}\n")).collect();
        format!("#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:{first}\n{segments}{end}")
    }

    /// `list` gives the n-th answer for the media playlist, `segment` a segment's bytes.
    pub fn serve(
        list: impl Fn(usize) -> String + Send + Sync + 'static,
        segment: impl Fn(usize) -> Resp + Send + Sync + 'static,
    ) -> TestServer {
        let n = AtomicUsize::new(0);
        TestServer::start(move |r: &Req| match r.path.rsplit('/').next().unwrap() {
            "master.m3u8" => Resp::new(200, MASTER),
            "index.m3u8" => Resp::new(200, list(n.fetch_add(1, Relaxed))),
            // YouTube sends each segment on to another server.
            i if r.path.contains("/seg/") => {
                let mut m = Resp::new(302, "");
                m.headers.push(("Location".into(), format!("/there/{i}")));
                m
            }
            i => segment(i.parse().unwrap()),
        })
    }
    fn open(s: &TestServer) -> Result<Arc<Live>> {
        let yt = InnerTube::new(Http::new(None).unwrap(), Origins::all(&s.base));
        Live::open(Arc::new(yt), &format!("{}/hls/master.m3u8", s.base), Quality::Best).map(Arc::new)
    }
    fn tagged(i: usize) -> Resp {
        Resp::new(200, [b"ID3\x03\0\0\0\0\0\x02xx".as_slice(), format!("<{i}>").as_bytes()].concat())
    }

    #[test]
    fn picks_the_rendition() {
        let at = |m: &str, q| rendition(m, "https://h/a/master.m3u8?x=1", q);
        assert_eq!(at(MASTER, Quality::Best).unwrap(), "https://h/hls/itag/234/index.m3u8");
        assert_eq!(at(MASTER, Quality::DataSaver).unwrap(), "https://h/hls/itag/233/index.m3u8");
        // By its group alone, and the other one when the wanted is missing.
        let odd = "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"234\",NAME=\"a,b\",URI=\"p/x.m3u8\"\n";
        assert_eq!(at(odd, Quality::DataSaver).unwrap(), "https://h/a/p/x.m3u8");
        assert!(matches!(at("#EXTM3U\n", Quality::Best), Err(Error::Unplayable(_))));
    }

    #[test]
    fn reads_a_media_playlist() {
        let p = playlist(&media(41, 2, "#EXT-X-ENDLIST\n"), "https://h/a/b/index.m3u8").unwrap();
        let segments = vec!["https://h/a/b/seg/41".to_string(), "https://h/a/b/seg/42".to_string()];
        assert_eq!(p, Playlist { target: 1.0, first: 41, segments, ended: true });
        let locked = "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"https://h/secret\"\n#EXTINF:1,\nx\n";
        match playlist(locked, "https://h/i") {
            Err(Error::Unplayable(why)) => assert!(!why.contains("http"), "{why}"),
            _ => panic!("an encrypted stream was taken"),
        }
        assert!(playlist("#EXT-X-KEY:METHOD=NONE\n#EXT-X-TARGETDURATION:5\n", "https://h/i").is_ok());
        assert!(playlist("<html>", "https://h/i").is_err());
    }

    #[test]
    fn skips_the_tag_before_the_sound() {
        assert_eq!(without_id3(b"ID3\x03\0\0\0\0\0\x02xxSOUND"), b"SOUND");
        assert_eq!(without_id3(b"SOUND"), b"SOUND");
        assert_eq!(without_id3(b"ID3\x03\0\0\x7f\x7f\x7f\x7fxx"), b"");
        assert_eq!(without_id3(b"ID3"), b"ID3");
    }

    #[test]
    fn plays_from_near_the_edge_each_segment_once() {
        // Opening looks at the first list; the window moves on by one with each later look.
        let s = serve(|n| media(n + 10, 6, if n == 4 { "#EXT-X-ENDLIST\n" } else { "" }), tagged);
        let live = open(&s).unwrap();
        let at = Instant::now();
        let mut all = String::new();
        live.reader(Arc::default()).read_to_string(&mut all).unwrap();
        // Three from the end of the second list, 11..=16, up to the end of the fifth.
        assert_eq!(all, "<14><15><16><17><18><19>");
        assert_eq!((s.count("/there/"), s.count("index.m3u8")), (6, 5));
        assert!(at.elapsed() > Duration::from_millis(2500), "reloaded in a hurry: {:?}", at.elapsed());
        assert!(s.requests("/seg/").iter().all(|r| r.headers.contains_key("range")));
    }

    #[test]
    fn a_reader_stops_when_cancelled_or_refused() {
        let s = serve(|_| media(1, 1, ""), |_| Resp::new(200, "abc"));
        let (live, cancel) = (open(&s).unwrap(), Arc::new(AtomicBool::new(false)));
        let mut r = live.reader(cancel.clone());
        let mut b = [0; 3];
        r.read_exact(&mut b).unwrap();
        cancel.store(true, Relaxed);
        assert!(r.read(&mut b).is_err());
        assert_eq!(live.failure(), None);
        assert!(!r.is_seekable());

        let s = serve(|n| if n == 0 { media(1, 1, "") } else { "gone https://h/secret".into() }, tagged);
        let live = open(&s).unwrap();
        assert!(live.reader(Arc::default()).read(&mut b).is_err());
        assert!(!live.failure().unwrap().contains("http"));
    }
}
