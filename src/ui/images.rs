//! Cover images: fetched when a row in sight asks for one, cut to the drawn size, and kept in a
//! small cache.
// shortcut: covers are fetched again after a restart, but for those of downloaded songs; add a disk cache if
// that annoys.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
};

use image::{ImageReader, imageops};
use slint::{Rgb8Pixel, SharedPixelBuffer};

use crate::{
    net::{Http, host},
    tone::{self, Tone},
    update::{FILES, sha256},
};

const MAX_IMAGES: usize = 120;
/// Of a theme's picture; ours have less than 200 KB.
const MAX_PICTURE: u64 = 1 << 20;
const MAX_BYTES: usize = 8 << 20;
/// Waiting requests; rows that were scrolled past are dropped first.
const MAX_WAITING: usize = 60;
const WORKERS: usize = 4;
/// The side of a cover that stays with a downloaded song: enough for the notification, too.
const KEPT: u32 = 544;
const MAX_COVER: u64 = 4 << 20;

/// The address and the side in pixels.
type Key = (String, u32);
pub type Pixels = SharedPixelBuffer<Rgb8Pixel>;

struct Lru<V> {
    map: HashMap<Key, (u64, usize, V)>,
    clock: u64,
    bytes: usize,
    asked: bool,
    /// When the last arrivals came that had something asked for before them.
    rounds: [u64; 3],
}

impl<V> Default for Lru<V> {
    fn default() -> Lru<V> {
        Lru { map: HashMap::new(), clock: 0, bytes: 0, asked: false, rounds: [0; 3] }
    }
}

impl<V> Lru<V> {
    fn len(&self) -> usize {
        self.map.len()
    }

    fn get(&mut self, k: &Key) -> Option<&V> {
        self.clock += 1;
        self.asked = true;
        let e = self.map.get_mut(k)?;
        e.0 = self.clock;
        Some(&e.2)
    }

    /// Makes room, but never with what was asked for of late: each arrival has all in sight asked for again,
    /// so on a sharp screen, where they are more than the limit, they would push each other out forever.
    fn put(&mut self, k: Key, v: V, bytes: usize) {
        self.clock += 1;
        if std::mem::take(&mut self.asked) {
            self.rounds = [self.rounds[1], self.rounds[2], self.clock];
        }
        self.bytes += bytes;
        if let Some(old) = self.map.insert(k, (self.clock, bytes, v)) {
            self.bytes -= old.1;
        }
        while self.len() > MAX_IMAGES || self.bytes > MAX_BYTES {
            let oldest = self.map.iter().min_by_key(|(_, e)| e.0).filter(|(_, e)| e.0 < self.rounds[0]);
            let Some(k) = oldest.map(|(k, _)| k.clone()) else { return };
            self.bytes -= self.map.remove(&k).map_or(0, |e| e.1);
        }
    }
}

type Waiting = Arc<(Mutex<Vec<Key>>, Condvar)>;

/// Lives on the window's thread.
pub struct Images {
    /// `None` for what could not be had.
    ready: Lru<Option<(slint::Image, Tone)>>,
    asked: HashSet<Key>,
    waiting: Waiting,
}

impl Images {
    /// `done` is called on a worker's thread, and has to bring its arguments to `arrived`.
    /// `covers` is the folder of those that stay.
    pub fn new(
        http: Arc<Http>,
        covers: PathBuf,
        done: impl Fn(Key, Option<(Pixels, Tone)>) + Send + Sync + 'static,
    ) -> Images {
        let waiting: Waiting = Arc::default();
        let shared = Arc::new((http, covers, done));
        for _ in 0..WORKERS {
            let (waiting, shared) = (waiting.clone(), shared.clone());
            let work = move || loop {
                let mut w = waiting.0.lock().unwrap();
                let key = loop {
                    // The newest first: that is what is in sight now.
                    match w.pop() {
                        Some(k) => break k,
                        None => w = waiting.1.wait(w).unwrap(),
                    }
                };
                drop(w);
                // GitHub sends on to another server.
                let bytes = if key.0.starts_with(FILES) {
                    picture(&shared.0, &key.0)
                } else {
                    cover(&shared.0, &shared.1, &key.0, key.1)
                };
                let pixels = bytes.and_then(|b| decode(&b, key.1));
                let pixels = pixels.map(|p| {
                    let tone = tone::of(p.as_bytes());
                    (p, tone)
                });
                (shared.2)(key, pixels);
            };
            let _ = std::thread::Builder::new().name("covers".into()).stack_size(512 * 1024).spawn(work);
        }
        Images { ready: Lru::default(), asked: HashSet::new(), waiting }
    }

    /// The image when it is there; otherwise an empty one, and it is fetched.
    pub fn get(&mut self, url: &str, px: u32) -> slint::Image {
        if !url.starts_with("https://") {
            return slint::Image::default();
        }
        let key = (url.to_string(), px);
        if let Some(i) = self.ready.get(&key) {
            return i.as_ref().map(|i| i.0.clone()).unwrap_or_default();
        }
        if self.asked.insert(key.clone()) {
            let mut w = self.waiting.0.lock().unwrap();
            w.push(key);
            if w.len() > MAX_WAITING {
                self.asked.remove(&w.remove(0));
            }
            self.waiting.1.notify_one();
        }
        slint::Image::default()
    }

    /// Asks anew for what could not be had.
    pub fn again(&mut self) {
        self.ready.map.retain(|_, e| e.2.is_some());
    }

    pub fn arrived(&mut self, key: Key, pixels: Option<(Pixels, Tone)>) {
        self.asked.remove(&key);
        let bytes = pixels.as_ref().map_or(0, |(p, _)| p.as_bytes().len());
        self.ready.put(key, pixels.map(|(p, t)| (slint::Image::from_rgb8(p), t)), bytes);
    }

    /// A small size of a cover that is here, and its side.
    pub fn pixels(&self, url: &str) -> Option<(Pixels, usize)> {
        let sizes = self.ready.map.iter().filter(|(k, _)| k.0 == url && k.1 >= 32);
        let (k, e) = sizes.filter(|(_, e)| e.2.is_some()).min_by_key(|(k, _)| k.1)?;
        Some((e.2.as_ref()?.0.to_rgb8()?, k.1 as usize))
    }

    /// The colour of a cover: `None` while no size of it has come, `Some(None)` when none will.
    pub fn tone(&self, url: &str) -> Option<Option<Tone>> {
        if !url.starts_with("https://") {
            return Some(None);
        }
        // The largest size: a very small one has all colours mixed to grey.
        let sizes = self.ready.map.iter().filter(|(k, _)| k.0 == url);
        sizes.map(|(k, e)| e.2.as_ref().map(|i| (k.1, i.1))).max_by_key(|i| i.map(|i| i.0)).map(|i| i.map(|i| i.1))
    }
}

fn fetch(http: &Http, url: &str, px: u32) -> Option<Vec<u8>> {
    http.get(&sized(url, px), &[], MAX_COVER).ok().filter(|(code, _)| *code == 200).map(|(_, b)| b)
}

/// The kept one when it is large enough, or when there is no other.
fn cover(http: &Http, covers: &Path, url: &str, px: u32) -> Option<Vec<u8>> {
    let kept = || fs::read(covers.join(name(url)?)).ok();
    if px <= KEPT { kept().or_else(|| fetch(http, url, px)) } else { fetch(http, url, px).or_else(kept) }
}

/// The colour of a cover, from a small size of it.
pub fn colour(http: &Http, covers: &Path, url: &str) -> Option<Tone> {
    const SMALL: u32 = 64;
    let bytes = cover(http, covers, Some(url).filter(|u| u.starts_with("https://"))?, SMALL)?;
    Some(tone::of(decode(&bytes, SMALL)?.as_bytes()))
}

/// A cover for whoever can wait for it.
pub fn square(http: &Http, covers: &Path, url: &str, px: u32) -> Option<Pixels> {
    decode(&cover(http, covers, Some(url).filter(|u| u.starts_with("https://"))?, px)?, px)
}

fn name(url: &str) -> Option<String> {
    Some(sha256(sized(url, KEPT).as_bytes()).ok()? + ".jpg")
}

/// Fetches the cover of a downloaded song, to be there without a network.
pub fn keep(http: &Http, covers: &Path, url: &str) {
    let Some(to) = name(url).map(|n| covers.join(n)).filter(|p| url.starts_with("http") && !p.exists()) else { return };
    let Some(bytes) = fetch(http, url, KEPT).filter(|b| b.starts_with(&[0xff, 0xd8])) else { return };
    let part = to.with_extension("part");
    let _ = fs::create_dir_all(covers).and_then(|()| fs::write(&part, bytes)).and_then(|()| fs::rename(&part, &to));
}

/// Removes the covers of songs that are not downloaded any more.
pub fn sweep<'a>(covers: &Path, wanted: impl Iterator<Item = &'a str>) {
    let Ok(all) = fs::read_dir(covers) else { return };
    let wanted: HashSet<String> = wanted.filter_map(name).collect();
    for f in all.flatten() {
        if f.file_name().to_str().is_some_and(|n| !wanted.contains(n)) {
            let _ = fs::remove_file(f.path());
        }
    }
}

/// The picture of a theme that can be had.
fn picture(http: &Http, url: &str) -> Option<Vec<u8>> {
    http.download(url, MAX_PICTURE, |_| ()).ok()
}

/// Google's servers cut a cover to the asked size.
pub fn sized(url: &str, px: u32) -> String {
    match url.rsplit_once('=') {
        Some((base, _)) if host(url).ends_with(".googleusercontent.com") => format!("{base}=w{px}-h{px}-l90-rj"),
        // Spotify's covers of songs have a number for each size: 300 and 640 pixels.
        _ if px > 300 => url.replace("/image/ab67616d00001e02", "/image/ab67616d0000b273"),
        _ => url.into(),
    }
}

/// A JPEG's middle square, `px` wide. Other formats give nothing.
fn decode(bytes: &[u8], px: u32) -> Option<Pixels> {
    let mut r = ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(4000), Some(4000));
    r.limits(limits);
    let img = r.decode().ok()?.into_rgb8();
    let side = img.width().min(img.height());
    let (x, y) = ((img.width() - side) / 2, (img.height() - side) / 2);
    let square = imageops::crop_imm(&img, x, y, side, side);
    let out = imageops::resize(&*square, px, px, imageops::FilterType::Triangle);
    Some(Pixels::clone_from_slice(out.as_raw(), px, px))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testserver::{Resp, TestServer};

    #[test]
    fn the_cache_is_bounded() {
        let mut c = Lru::default();
        for i in 0..200 {
            c.put((format!("u{i}"), 36), i, 10);
            c.get(&("u0".to_string(), 36));
        }
        assert_eq!(c.len(), MAX_IMAGES);
        assert!(c.get(&("u0".to_string(), 36)).is_some() && c.get(&("u1".to_string(), 36)).is_none());
        for i in 0..5 {
            c.put((format!("big{i}"), 36), i, MAX_BYTES / 2);
            c.get(&(format!("big{i}"), 36));
        }
        assert!(c.len() <= 3 && c.get(&("big4".to_string(), 36)).is_some());
    }

    #[test]
    fn what_is_in_sight_stays_though_it_is_more_than_the_limit() {
        let mut c = Lru::default();
        let sight = |n: std::ops::Range<u32>| n.map(|i| (format!("u{i}"), 512)).collect::<Vec<_>>();
        let first = sight(0..6);
        // As the window does: each arrival has all in sight asked for again.
        for k in &first {
            c.put(k.clone(), (), MAX_BYTES / 4);
            first.iter().for_each(|k| _ = c.get(k));
        }
        assert!(first.iter().all(|k| c.get(k).is_some()), "none makes room for another, or they take turns forever");
        // Several may arrive before the window asks again.
        let next = sight(6..12);
        next.iter().for_each(|k| c.put(k.clone(), (), MAX_BYTES / 4));
        assert!(next.iter().all(|k| c.get(k).is_some()));
        for k in &next[..3] {
            c.put(k.clone(), (), MAX_BYTES / 4);
            next.iter().for_each(|k| _ = c.get(k));
        }
        assert!(first.iter().all(|k| c.get(k).is_none()), "what went out of sight does");
    }

    #[test]
    fn covers_are_cut_square_and_to_size() {
        let mut jpeg = vec![];
        let img = image::RgbImage::from_fn(64, 36, |x, _| image::Rgb([if x < 14 { 255 } else { 0 }, 9, 9]));
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg).encode_image(&img).unwrap();
        let p = decode(&jpeg, 20).unwrap();
        assert_eq!((p.width(), p.height()), (20, 20));
        assert!(p.as_slice()[200].r < 60, "the sides are cut off");
    }

    #[test]
    fn a_cover_tells_its_colour_once_it_is_there() {
        let mut i = Images::new(Arc::new(Http::new(None).unwrap()), PathBuf::new(), |_, _| {});
        let red = Pixels::clone_from_slice(&[200, 20, 20].repeat(4), 2, 2);
        let tone = tone::of(red.as_bytes());
        assert_eq!(i.tone("https://a/x"), None);
        i.arrived(("https://a/x".into(), 48), None);
        assert_eq!(i.tone("https://a/x"), Some(None));
        i.arrived(("https://a/x".into(), 2), Some((red, tone)));
        assert_eq!(i.tone("https://a/x"), Some(Some(tone)));
        for px in [1, 3, 5, 7, 400, 9] {
            let of = Tone { hue: 0.0, strength: px as f32 / 1000.0 };
            i.arrived(("https://a/x".into(), px), Some((Pixels::new(1, 1), of)));
        }
        assert_eq!(i.tone("https://a/x").flatten().unwrap().strength, 0.4, "the largest size knows best");
        assert_eq!(i.tone(""), Some(None), "a track without a cover");
    }

    #[test]
    fn a_themes_picture_may_lie_elsewhere_and_is_small() {
        let most = MAX_PICTURE as usize;
        let store =
            TestServer::start(move |r| Resp::new(200, vec![7; if r.path == "/fits" { most } else { most + 1 }]));
        let to = store.base.clone();
        let s = TestServer::start(move |r| {
            let mut sent = Resp::new(302, "");
            sent.headers.push(("Location".into(), format!("{to}{}", r.path)));
            sent
        });
        let get = |path: &str| picture(&Http::new(None).unwrap(), &format!("{}{path}", s.base)).map(|p| p.len());
        assert_eq!((get("/fits"), get("/large")), (Some(most), None));
        assert_eq!((store.count("/fits"), store.count("/large")), (1, 1));
    }

    #[test]
    fn a_kept_cover_is_there_without_a_network_until_it_is_swept() {
        let (http, d) = (Http::new(None).unwrap(), tempfile::tempdir().unwrap());
        let jpeg = [0xff, 0xd8, 1];
        let s = TestServer::start(move |r| {
            Resp::new(200, if r.path == "/page" { b"<html".to_vec() } else { jpeg.to_vec() })
        });
        let (a, b) = (format!("{}/a", s.base), format!("{}/b", s.base));
        for url in [&*a, &*b, &format!("{}/page", s.base), ""] {
            keep(&http, d.path(), url);
        }
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 2, "only pictures stay");
        assert_eq!(cover(&http, d.path(), &a, 48).as_deref(), Some(&jpeg[..]));
        assert_eq!(s.count("/a"), 1, "a small one is not asked for");
        drop(s);
        assert!(cover(&http, d.path(), &b, KEPT * 2).is_some(), "better a soft one than none");
        sweep(d.path(), [&*b].into_iter());
        assert!(cover(&http, d.path(), &a, 48).is_none() && cover(&http, d.path(), &b, 48).is_some());
    }

    #[test]
    fn what_could_not_be_had_is_asked_for_again() {
        let mut i = Images::new(Arc::new(Http::new(None).unwrap()), PathBuf::new(), |_, _| {});
        i.arrived(("https://a/x".into(), 48), None);
        i.again();
        assert_eq!(i.tone("https://a/x"), None);
    }

    #[test]
    fn what_is_no_jpeg_gives_none() {
        assert!(decode(b"RIFFxxxxWEBP", 20).is_none());
        assert!(decode(b"", 20).is_none());
    }

    #[test]
    fn asks_google_for_the_drawn_size() {
        assert_eq!(
            sized("https://yt3.googleusercontent.com/a=s576-c", 54),
            "https://yt3.googleusercontent.com/a=w54-h54-l90-rj"
        );
        assert_eq!(
            sized("https://lh3.googleusercontent.com/a=w226-h226-l90-rj", 240),
            "https://lh3.googleusercontent.com/a=w240-h240-l90-rj"
        );
        assert_eq!(
            sized("https://i.ytimg.com/vi/x/hqdefault.jpg?a=b", 54),
            "https://i.ytimg.com/vi/x/hqdefault.jpg?a=b"
        );
    }
}
