//! Track files. A track streams into a file on disk in chunks and is played from that file, so
//! streaming, seeking, prefetching and offline playback are one thing.

use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom},
    os::windows::fs::FileExt,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use symphonia::core::io::MediaSource;

use crate::{
    error::{Error, Result},
    formats::Container,
    innertube::{unix_now, valid_video_id},
    log,
    model::Track,
    resolver::{Resolved, Resolver, Stream},
    store::{read_json, write_json},
};

pub const CHUNK: u64 = 256 * 1024;
/// How long a download goes on trying without getting a byte.
const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 60 });

struct State {
    have: Vec<bool>,
    missing: usize,
    /// Where the reader is: the download goes on from there.
    wanted: u64,
    stalled: bool,
    failure: Option<String>,
    complete: bool,
}

pub struct TrackFile {
    container: Container,
    size: u64,
    duration_ms: u64,
    file: File,
    /// The unfinished file, deleted with this unless it completed.
    part: PathBuf,
    state: Mutex<State>,
    changed: Condvar,
}

impl Drop for TrackFile {
    fn drop(&mut self) {
        if !self.state.get_mut().is_ok_and(|s| s.complete) {
            let _ = fs::remove_file(&self.part);
        }
    }
}

impl TrackFile {
    fn on_disk(e: &Entry, path: &Path) -> io::Result<TrackFile> {
        let file = File::open(path)?;
        if file.metadata()?.len() != e.size {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let state = State { have: vec![], missing: 0, wanted: 0, stalled: false, failure: None, complete: true };
        Ok(TrackFile {
            container: e.container,
            size: e.size,
            duration_ms: e.duration_ms,
            file,
            part: PathBuf::new(),
            state: Mutex::new(state),
            changed: Condvar::new(),
        })
    }

    fn streaming(s: &Stream, part: PathBuf) -> io::Result<TrackFile> {
        let file = OpenOptions::new().read(true).write(true).create_new(true).open(&part)?;
        file.set_len(s.size)?;
        let n = s.size.div_ceil(CHUNK) as usize;
        let state =
            State { have: vec![false; n], missing: n, wanted: 0, stalled: false, failure: None, complete: false };
        Ok(TrackFile {
            container: s.container,
            size: s.size,
            duration_ms: s.duration_ms,
            file,
            part,
            state: Mutex::new(state),
            changed: Condvar::new(),
        })
    }

    #[cfg(test)]
    pub fn finished(path: &Path, container: Container, duration_ms: u64) -> Arc<TrackFile> {
        let size = fs::metadata(path).unwrap().len();
        let e = Entry { track: Track::default(), size, pinned: false, last_played: 0, container, duration_ms };
        Arc::new(TrackFile::on_disk(&e, path).unwrap())
    }

    /// A stream that never brings a byte.
    #[cfg(test)]
    pub fn stuck(dir: &Path) -> Arc<TrackFile> {
        let path = dir.join("stuck.part");
        fs::write(&path, [0; 10]).unwrap();
        let f = Arc::into_inner(TrackFile::finished(&path, Container::WebM, 0)).unwrap();
        f.update(|s| (s.have, s.missing, s.complete) = (vec![false], 1, false));
        Arc::new(f)
    }

    #[cfg(test)]
    pub fn fail(&self, why: &str) {
        self.update(|s| s.failure = Some(why.into()));
    }

    pub fn container(&self) -> Container {
        self.container
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    /// 0 when unknown.
    pub fn duration_ms(&self) -> u64 {
        self.duration_ms
    }

    pub fn progress(&self) -> f32 {
        let s = self.state.lock().unwrap();
        if s.missing == 0 { 1.0 } else { 1.0 - s.missing as f32 / s.have.len() as f32 }
    }

    pub fn is_complete(&self) -> bool {
        self.state.lock().unwrap().complete
    }

    /// Whether the network keeps the download waiting.
    pub fn stalled(&self) -> bool {
        self.state.lock().unwrap().stalled
    }

    pub fn failure(&self) -> Option<String> {
        self.state.lock().unwrap().failure.clone()
    }

    fn update(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.state.lock().unwrap());
        self.changed.notify_all();
    }

    /// The first missing chunk from the reader on, or else from the start.
    fn next_chunk(&self) -> Option<u64> {
        let s = self.state.lock().unwrap();
        let from = ((s.wanted / CHUNK) as usize).min(s.have.len());
        let missing = |h: &bool| !*h;
        let ahead = s.have[from..].iter().position(missing).map(|i| i + from);
        ahead.or_else(|| s.have.iter().position(missing)).map(|i| i as u64)
    }

    fn read_at(&self, pos: u64, buf: &mut [u8], cancel: &AtomicBool) -> io::Result<usize> {
        if pos >= self.size || buf.is_empty() {
            return Ok(0);
        }
        let mut s = self.state.lock().unwrap();
        s.wanted = pos;
        let chunk = pos / CHUNK;
        loop {
            if cancel.load(Relaxed) {
                // Not `Interrupted`: readers retry that one.
                return Err(io::Error::other("cancelled"));
            }
            if s.missing == 0 || s.have[chunk as usize] {
                break;
            }
            if let Some(why) = &s.failure {
                return Err(io::Error::other(why.clone()));
            }
            s = self.changed.wait_timeout(s, Duration::from_millis(100)).unwrap().0;
        }
        drop(s);
        let end = ((chunk + 1) * CHUNK).min(self.size);
        let n = buf.len().min((end - pos) as usize);
        self.file.seek_read(&mut buf[..n], pos)
    }

    /// Reads the file, waiting for what is not there yet. `cancel` ends a wait.
    pub fn reader(self: &Arc<Self>, cancel: Arc<AtomicBool>) -> TrackReader {
        TrackReader { file: self.clone(), pos: 0, cancel }
    }
}

pub struct TrackReader {
    file: Arc<TrackFile>,
    pos: u64,
    cancel: Arc<AtomicBool>,
}

impl Read for TrackReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.file.read_at(self.pos, buf, &self.cancel)?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for TrackReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let to = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.file.size.checked_add_signed(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
        };
        self.pos = to.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}

impl MediaSource for TrackReader {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.file.size)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub track: Track,
    pub size: u64,
    /// A download: only the user removes it.
    pub pinned: bool,
    pub last_played: u64,
    pub container: Container,
    pub duration_ms: u64,
}

struct Active {
    file: Weak<TrackFile>,
    /// Keeps a download going that nobody plays.
    keep: Option<Arc<TrackFile>>,
    track: Track,
    pinned: bool,
}

#[derive(Default)]
struct Index {
    entries: BTreeMap<String, Entry>,
    active: HashMap<String, Active>,
}

/// More than this in one try was the computer asleep.
const LONGEST_TRY: Duration = Duration::from_secs(20);
/// In the folder the user chose, whose other files are not the app's.
const FOLDER: &str = "Nadavoria cache";

pub struct Cache {
    dir: PathBuf,
    limit: AtomicU64,
    /// Orders plays within a second, and names part files.
    ticks: AtomicU64,
    index: Mutex<Index>,
}

impl Cache {
    pub fn open(dir: &Path, limit: u64) -> Result<Arc<Cache>> {
        fs::create_dir_all(dir)?;
        let raw: BTreeMap<String, serde_json::Value> = read_json(&dir.join("index.json"));
        let mut entries: BTreeMap<String, Entry> = raw
            .into_iter()
            .filter(|(id, _)| valid_video_id(id))
            .filter_map(|(id, v)| Some((id, serde_json::from_value(v).ok()?)))
            .collect();
        let mut found = vec![];
        for f in fs::read_dir(dir)?.flatten() {
            let path = f.path();
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let id = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
            let container = match ext {
                "part" => {
                    let ours = |(id, n): (&str, &str)| valid_video_id(id) && n.parse::<u64>().is_ok();
                    if id.split_once('.').is_some_and(ours) {
                        let _ = fs::remove_file(&path);
                    }
                    continue;
                }
                "webm" => Container::WebM,
                "m4a" => Container::M4a,
                _ => continue,
            };
            if !valid_video_id(&id) {
                continue;
            }
            let size = f.metadata()?.len();
            // A file the index lost may be a download: keep it until the user says otherwise.
            entries.entry(id.clone()).or_insert_with(|| Entry {
                track: Track { video_id: id.clone(), title: id.clone(), ..Track::default() },
                size,
                pinned: true,
                last_played: 0,
                container,
                duration_ms: 0,
            });
            if entries[&id].size == size && entries[&id].container == container {
                found.push(id);
            }
        }
        entries.retain(|id, _| found.contains(id));
        let last = entries.values().map(|e| e.last_played).max().unwrap_or(0);
        let cache = Arc::new(Cache {
            dir: dir.into(),
            limit: AtomicU64::new(limit),
            ticks: AtomicU64::new(last.max(unix_now())),
            index: Mutex::new(Index { entries, active: HashMap::new() }),
        });
        cache.save(&cache.index.lock().unwrap());
        Ok(cache)
    }

    /// In the folder the user chose, or in the usual one with a note when that cannot be had.
    pub fn open_or(chosen: Option<&Path>, usual: &Path, limit: u64) -> Result<(Arc<Cache>, Option<String>)> {
        let Some(folder) = chosen else { return Ok((Cache::open(usual, limit)?, None)) };
        match Cache::open(&folder.join(FOLDER), limit) {
            Ok(c) => Ok((c, None)),
            Err(e) => {
                log::line(&format!("cache folder not opened: {e}"));
                let note = "Your cache folder cannot be opened, so the usual one is used until the next start.";
                Ok((Cache::open(usual, limit)?, Some(note.into())))
            }
        }
    }

    fn save(&self, index: &Index) {
        if let Err(e) = write_json(&self.dir.join("index.json"), &index.entries) {
            log::line(&format!("cache index not written: {e}"));
        }
    }

    fn path(&self, id: &str, c: Container) -> PathBuf {
        self.dir.join(format!("{id}.{}", c.ext()))
    }

    /// Rises with every use, and is about the time in unix seconds.
    fn tick(&self) -> u64 {
        let now = unix_now();
        self.ticks.try_update(Relaxed, Relaxed, |t| Some(now.max(t + 1))).map_or(now, |t| now.max(t + 1))
    }

    /// The file of a track: from disk, one on its way, or a new stream.
    pub fn track(self: &Arc<Self>, t: &Track, r: &Arc<Resolver>) -> Result<Arc<TrackFile>> {
        self.fetch(t, r, false)
    }

    /// Like `track`, and keeps the file until `remove`.
    pub fn download(self: &Arc<Self>, t: &Track, r: &Arc<Resolver>) -> Result<Arc<TrackFile>> {
        self.fetch(t, r, true)
    }

    /// What is there already, marked as used.
    fn existing(&self, index: &mut Index, t: &Track, pin: bool) -> Option<Arc<TrackFile>> {
        let id = &t.video_id;
        index.active.retain(|_, a| a.file.strong_count() > 0);
        let mut file = None;
        if let Some(a) = index.active.get_mut(id)
            && let Some(f) = a.file.upgrade()
            && f.failure().is_none()
        {
            a.pinned |= pin;
            if pin && !f.is_complete() {
                a.keep = Some(f.clone());
            }
            file = Some(f);
        }
        if let Some(e) = index.entries.get_mut(id) {
            let f = file.take().or_else(|| TrackFile::on_disk(e, &self.path(id, e.container)).ok().map(Arc::new));
            if let Some(f) = f {
                e.last_played = self.tick();
                e.pinned |= pin;
                if !t.title.is_empty() {
                    e.track = t.clone();
                }
                let a = Active { file: Arc::downgrade(&f), keep: None, track: t.clone(), pinned: e.pinned };
                index.active.insert(id.clone(), a);
                self.save(index);
                return Some(f);
            }
            index.entries.remove(id);
        }
        file
    }

    fn fetch(self: &Arc<Self>, t: &Track, r: &Arc<Resolver>, pin: bool) -> Result<Arc<TrackFile>> {
        if !valid_video_id(&t.video_id) {
            return Err(Error::Unplayable("This is not a video id".into()));
        }
        if let Some(f) = self.existing(&mut self.index.lock().unwrap(), t, pin) {
            return Ok(f);
        }
        let stream = match r.resolve(&t.video_id)? {
            Resolved::File(s) => s,
            Resolved::Live { .. } => return Err(Error::Unplayable("Live streams cannot be stored".into())),
        };
        let mut index = self.index.lock().unwrap();
        if let Some(f) = self.existing(&mut index, t, pin) {
            return Ok(f); // another thread was faster
        }
        let part = self.dir.join(format!("{}.{}.part", t.video_id, self.tick()));
        let f = Arc::new(TrackFile::streaming(&stream, part)?);
        let a = Active { file: Arc::downgrade(&f), keep: pin.then(|| f.clone()), track: t.clone(), pinned: pin };
        index.active.insert(t.video_id.clone(), a);
        drop(index);
        let (weak, cache, r) = (Arc::downgrade(&f), Arc::downgrade(self), r.clone());
        std::thread::Builder::new()
            .name("download".into())
            .stack_size(256 * 1024)
            .spawn(move || download(weak, cache, r, stream))?;
        Ok(f)
    }

    /// Moves a finished file to its name and into the index.
    fn finish(&self, id: &str, f: &Arc<TrackFile>) -> Result<()> {
        let mut index = self.index.lock().unwrap();
        let ours = index.active.get(id).is_some_and(|a| std::ptr::eq(a.file.as_ptr(), Arc::as_ptr(f)));
        if !ours {
            return Err(Error::Cancelled); // removed while it was on its way
        }
        fs::rename(&f.part, self.path(id, f.container))?;
        if let Some(a) = index.active.get_mut(id) {
            a.keep = None;
            let e = Entry {
                track: a.track.clone(),
                size: f.size,
                pinned: a.pinned,
                last_played: self.tick(),
                container: f.container,
                duration_ms: f.duration_ms,
            };
            index.entries.insert(id.into(), e);
        }
        self.evict(&mut index, self.limit.load(Relaxed));
        self.save(&index);
        f.update(|s| s.complete = true);
        Ok(())
    }

    /// Deletes the least recently used files over `limit`, but no download and nothing in use.
    fn evict(&self, index: &mut Index, limit: u64) {
        let mut used: u64 = index.entries.values().map(|e| e.size).sum();
        let mut old: Vec<(u64, String)> = index
            .entries
            .iter()
            .filter(|(id, e)| !e.pinned && index.active.get(*id).is_none_or(|a| a.file.strong_count() == 0))
            .map(|(id, e)| (e.last_played, id.clone()))
            .collect();
        old.sort();
        for (_, id) in old {
            if used <= limit {
                break;
            }
            let Some(e) = index.entries.remove(&id) else { continue };
            used -= e.size;
            let _ = fs::remove_file(self.path(&id, e.container));
        }
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        if !valid_video_id(id) {
            return Err(Error::Unplayable("This is not a video id".into()));
        }
        let mut index = self.index.lock().unwrap();
        // Dropping an unfinished download takes the lock of its file only.
        let active = index.active.remove(id);
        if let Some(e) = index.entries.remove(id) {
            // A file that is playing goes once it is closed.
            fs::remove_file(self.path(id, e.container))?;
        }
        self.save(&index);
        drop(active);
        Ok(())
    }

    /// Deletes everything but downloads and what plays.
    pub fn clear(&self) -> Result<()> {
        let mut index = self.index.lock().unwrap();
        self.evict(&mut index, 0);
        self.save(&index);
        Ok(())
    }

    /// Newest first.
    pub fn entries(&self) -> Vec<Entry> {
        let mut v: Vec<Entry> = self.index.lock().unwrap().entries.values().cloned().collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.last_played));
        v
    }

    /// Downloads on their way, with how much is there.
    pub fn downloading(&self) -> Vec<(Track, f32)> {
        let index = self.index.lock().unwrap();
        let kept = index.active.values().filter_map(|a| Some((a.track.clone(), a.keep.as_ref()?.progress())));
        kept.collect()
    }

    pub fn has(&self, id: &str) -> bool {
        self.index.lock().unwrap().entries.contains_key(id)
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        let index = self.index.lock().unwrap();
        index.entries.get(id).is_some_and(|e| e.pinned) || index.active.get(id).is_some_and(|a| a.keep.is_some())
    }

    pub fn used(&self) -> u64 {
        self.index.lock().unwrap().entries.values().map(|e| e.size).sum()
    }

    pub fn set_limit(&self, bytes: u64) {
        self.limit.store(bytes, Relaxed);
        let mut index = self.index.lock().unwrap();
        self.evict(&mut index, bytes);
        self.save(&index);
    }
}

/// Fills a file. Holds it weakly between chunks, so that it ends once nobody wants the track.
fn download(file: Weak<TrackFile>, cache: Weak<Cache>, r: Arc<Resolver>, mut stream: Stream) {
    let id = stream.video_id.clone();
    // Spent on trying since the last byte. The clock alone would count the time asleep, too.
    let mut tried = Duration::ZERO;
    let mut wait = Duration::from_millis(500);
    let mut refusals = 0;
    let give_up = |why: String| {
        log::line(&format!("{id}: download stopped: {why}"));
        if let Some(f) = file.upgrade() {
            f.update(|s| s.failure = Some(why));
        }
        if let Some(c) = cache.upgrade()
            && let Some(a) = c.index.lock().unwrap().active.get_mut(&id)
            && std::ptr::eq(a.file.as_ptr(), file.as_ptr())
        {
            a.keep = None;
        }
    };
    loop {
        let Some(f) = file.upgrade() else { return };
        let Some(chunk) = f.next_chunk() else { return };
        drop(f);
        let start = chunk * CHUNK;
        let end = (start + CHUNK).min(stream.size) - 1;
        let asked = Instant::now();
        let mut got = r.range(&stream, start, end).map(Some);
        if matches!(got, Err(Error::Refused(_))) {
            // The URL ran out: another one for the same file, and the same bytes again.
            refusals += 1;
            r.forget(&id);
            got = match r.resolve(&id) {
                _ if refusals > 3 => return give_up("YouTube refused the rest of this track".into()),
                Ok(Resolved::File(s)) if s.itag == stream.itag && s.size == stream.size => {
                    stream = s;
                    Ok(None)
                }
                Ok(_) => return give_up("YouTube changed this track's stream".into()),
                Err(e) => Err(e),
            };
        }
        match got {
            Ok(None) => {}
            Ok(Some(bytes)) => {
                let Some(f) = file.upgrade() else { return };
                let mut at = 0;
                while at < bytes.len() {
                    match f.file.seek_write(&bytes[at..], start + at as u64) {
                        Ok(n) if n > 0 => at += n,
                        _ => return give_up("The cache folder could not be written".into()),
                    }
                }
                f.update(|s| {
                    s.have[chunk as usize] = true;
                    s.missing -= 1;
                    s.stalled = false;
                });
                // While `f` is still held: a file that is all here is kept, wanted or not.
                if f.next_chunk().is_none() {
                    if let Some(c) = cache.upgrade()
                        && let Err(e) = c.finish(&id, &f)
                        && !matches!(e, Error::Cancelled)
                    {
                        log::line(&format!("{id}: not kept: {e}"));
                    }
                    return;
                }
                tried = Duration::ZERO;
                wait = Duration::from_millis(500);
                refusals = 0;
            }
            Err(e) if e.retryable() && tried < PATIENCE => {
                tried += wait + asked.elapsed().min(LONGEST_TRY);
                if let Some(f) = file.upgrade() {
                    f.update(|s| s.stalled = true);
                }
                let until = Instant::now() + wait;
                while Instant::now() < until {
                    if file.strong_count() == 0 {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                wait = (wait * 2).min(Duration::from_secs(5));
            }
            Err(e) => return give_up(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        formats::Quality,
        innertube::InnerTube,
        net::{Http, Origins},
        testserver::{Req, Resp, TestServer, noise, playable, wait_for, youtube},
    };
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    const MB: usize = 1 << 20;

    struct Rig {
        s: TestServer,
        r: Arc<Resolver>,
        c: Arc<Cache>,
        d: tempfile::TempDir,
    }
    fn rig(data: &[u8], hook: impl Fn(&Req) -> Option<Resp> + Send + Sync + 'static) -> Rig {
        let s = youtube(data.to_vec(), hook);
        let yt = InnerTube::new(Http::new(None).unwrap(), Origins::all(&s.base));
        let d = tempfile::tempdir().unwrap();
        Rig {
            r: Arc::new(Resolver::new(Arc::new(yt), Quality::Best)),
            c: Cache::open(d.path(), 1 << 40).unwrap(),
            s,
            d,
        }
    }
    fn t(id: &str) -> Track {
        Track { video_id: id.into(), title: format!("title {id}"), ..Track::default() }
    }
    fn go() -> Arc<AtomicBool> {
        Arc::default()
    }
    fn all(f: &Arc<TrackFile>) -> std::io::Result<Vec<u8>> {
        let mut v = vec![];
        f.reader(go()).read_to_end(&mut v).map(|_| v)
    }
    /// Chunk requests, without the resolver's one-byte checks.
    fn chunks(s: &TestServer) -> Vec<u64> {
        let r = s.requests("/videoplayback");
        r.iter().filter_map(Req::range).filter(|(a, b)| a != b).map(|(a, _)| a / CHUNK).collect()
    }
    fn files(d: &tempfile::TempDir) -> Vec<String> {
        let mut v: Vec<String> =
            std::fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    }

    #[test]
    fn streams_and_becomes_complete() {
        let data = noise(MB + 100);
        let x = rig(&data, |_| None);
        let f = x.c.track(&t("aaaaaaaaaaa"), &x.r).unwrap();
        assert_eq!((f.container(), f.size(), f.duration_ms()), (Container::WebM, data.len() as u64, 12000));
        assert!(all(&f).unwrap() == data);
        wait_for("completion", || f.is_complete());
        assert_eq!(files(&x.d), ["aaaaaaaaaaa.webm", "index.json"]);
        assert_eq!(f.progress(), 1.0);
        let n = x.s.count("/");
        drop(f);
        assert!(all(&x.c.track(&t("aaaaaaaaaaa"), &x.r).unwrap()).unwrap() == data);
        assert_eq!(x.s.count("/"), n);
    }

    #[test]
    fn reader_position_steers_download() {
        let data = noise(5 * MB);
        let x = rig(&data, |r| {
            if r.path.contains("/videoplayback") {
                std::thread::sleep(Duration::from_millis(50));
            }
            None
        });
        let f = x.c.track(&t("aaaaaaaaaaa"), &x.r).unwrap();
        wait_for("a first chunk", || !chunks(&x.s).is_empty());
        let mut rd = f.reader(go());
        rd.seek(SeekFrom::Start(4 * MB as u64)).unwrap();
        let mut b = [0u8; 10];
        rd.read_exact(&mut b).unwrap();
        assert_eq!(b, data[4 * MB..4 * MB + 10]);
        let asked = chunks(&x.s);
        let at = asked.iter().position(|c| *c == 16).unwrap();
        assert!(at <= 3, "{asked:?}");
        wait_for("the holes", || f.is_complete());
        assert!(all(&f).unwrap() == data);
        assert_eq!(chunks(&x.s).len(), 20);
    }

    #[test]
    fn same_track_twice_is_one_download() {
        let x = rig(&noise(MB), |_| None);
        let (a, b) = std::thread::scope(|s| {
            let a = s.spawn(|| x.c.track(&t("aaaaaaaaaaa"), &x.r).unwrap());
            let b = s.spawn(|| x.c.track(&t("aaaaaaaaaaa"), &x.r).unwrap());
            (a.join().unwrap(), b.join().unwrap())
        });
        assert!(Arc::ptr_eq(&a, &b));
        all(&a).unwrap();
        assert_eq!(chunks(&x.s).len(), 4);
    }

    #[test]
    fn refused_mid_file_re_resolves_same_range() {
        let data = noise(MB);
        let refused = AtomicUsize::new(0);
        let x = rig(&data, move |r| {
            let third = r.path.contains("/videoplayback") && r.range().is_some_and(|(a, b)| a == 2 * CHUNK && b > a);
            (third && refused.fetch_add(1, SeqCst) == 0).then(|| Resp::new(403, ""))
        });
        assert!(all(&x.c.track(&t("aaaaaaaaaaa"), &x.r).unwrap()).unwrap() == data);
        assert_eq!(chunks(&x.s), [0, 1, 2, 2, 3]);
        assert_eq!(x.s.count("/player"), 2);
    }

    #[test]
    fn format_change_on_re_resolve_fails_cleanly() {
        let plays = AtomicUsize::new(0);
        let x = rig(&noise(MB), move |r| {
            if r.path.contains("/player") && plays.fetch_add(1, SeqCst) > 0 {
                return Some(Resp::json(&playable(r, MB, 250)));
            }
            let first_url_dies = r.path.contains("itag=251") && r.range().is_some_and(|(a, b)| a >= CHUNK && b > a + 1);
            first_url_dies.then(|| Resp::new(403, ""))
        });
        let f = x.c.track(&t("aaaaaaaaaaa"), &x.r).unwrap();
        assert!(all(&f).is_err());
        assert!(f.failure().is_some());
        drop(f);
        wait_for("the part file to go", || files(&x.d).iter().all(|f| !f.ends_with(".part")));
        assert!(x.c.entries().is_empty());
        // Asked again, it starts over with the new format.
        assert!(all(&x.c.track(&t("aaaaaaaaaaa"), &x.r).unwrap()).is_ok());
    }

    #[test]
    fn network_loss_waits_then_continues() {
        let data = noise(MB);
        let down = Arc::new(AtomicBool::new(false));
        let (d2, n) = (down.clone(), AtomicUsize::new(0));
        let x = rig(&data, move |r| {
            if r.path.contains("/videoplayback") && r.range().is_some_and(|(a, b)| b > a) && n.fetch_add(1, SeqCst) == 1
            {
                d2.store(true, SeqCst);
            }
            d2.load(SeqCst).then(Resp::hang_up)
        });
        let f = x.c.track(&t("aaaaaaaaaaa"), &x.r).unwrap();
        let g = f.clone();
        let h = std::thread::spawn(move || all(&g));
        wait_for("a stall", || f.stalled());
        std::thread::sleep(Duration::from_millis(1200));
        assert!(!h.is_finished());
        down.store(false, SeqCst);
        assert!(h.join().unwrap().unwrap() == data);
        assert!(!f.stalled());
    }

    #[test]
    fn cancel_unblocks_reader_within_200ms() {
        let x = rig(&noise(MB), |r| {
            (r.path.contains("/videoplayback") && r.range().is_some_and(|(a, b)| b > a)).then(Resp::hang_up)
        });
        let f = x.c.track(&t("aaaaaaaaaaa"), &x.r).unwrap();
        let cancel = go();
        let mut rd = f.reader(cancel.clone());
        let h = std::thread::spawn(move || rd.read(&mut [0; 10]).is_err());
        std::thread::sleep(Duration::from_millis(100));
        let at = Instant::now();
        cancel.store(true, SeqCst);
        assert!(h.join().unwrap());
        assert!(at.elapsed() < Duration::from_millis(200));
    }

    #[test]
    fn drop_stops_download_unless_pinned() {
        let slow = |r: &Req| {
            if r.path.contains("/videoplayback") {
                std::thread::sleep(Duration::from_millis(30));
            }
            None
        };
        let x = rig(&noise(4 * MB), slow);
        drop(x.c.track(&t("aaaaaaaaaaa"), &x.r).unwrap());
        assert_eq!(files(&x.d), ["index.json"]);
        std::thread::sleep(Duration::from_millis(200));
        assert!(chunks(&x.s).len() <= 2);
        drop(x.c.download(&t("bbbbbbbbbbb"), &x.r).unwrap());
        wait_for("the download", || x.c.entries().len() == 1);
        assert!(x.c.entries()[0].pinned);
    }

    #[test]
    fn a_playing_track_can_be_pinned_and_unpinned() {
        let x = rig(&noise(MB), |_| None);
        let f = x.c.track(&t("aaaaaaaaaaa"), &x.r).unwrap();
        assert!(Arc::ptr_eq(&f, &x.c.download(&t("aaaaaaaaaaa"), &x.r).unwrap()));
        wait_for("the download", || x.c.entries().len() == 1);
        assert!(x.c.entries()[0].pinned);
        x.c.remove("aaaaaaaaaaa").unwrap();
        assert!(x.c.entries().is_empty());
        assert!(all(&f).is_ok(), "what plays goes on playing");
        assert_eq!(files(&x.d), ["index.json"]);
    }

    #[test]
    fn lru_evicts_oldest_unpinned() {
        let x = rig(&noise(1000), |_| None);
        x.c.set_limit(3000);
        let put = |id: &str| {
            all(&x.c.track(&t(id), &x.r).unwrap()).unwrap();
            wait_for(id, || x.c.entries().iter().any(|e| e.track.video_id == id));
        };
        put("aaaaaaaaaaa");
        put("bbbbbbbbbbb");
        put("ccccccccccc");
        x.c.download(&t("aaaaaaaaaaa"), &x.r).unwrap();
        x.c.track(&t("bbbbbbbbbbb"), &x.r).unwrap(); // played again: now newer than c
        put("ddddddddddd");
        let ids = |c: &Cache| {
            let mut v: Vec<String> = c.entries().iter().map(|e| e.track.video_id[..1].to_string()).collect();
            v.sort();
            v.concat()
        };
        assert_eq!(ids(&x.c), "abd");
        let playing = x.c.track(&t("bbbbbbbbbbb"), &x.r).unwrap();
        x.c.set_limit(0);
        assert_eq!((ids(&x.c).as_str(), x.c.used()), ("ab", 2000));
        drop(playing);
        x.c.clear().unwrap();
        assert_eq!(ids(&x.c), "a");
    }

    #[test]
    fn index_heals() {
        let x = rig(&noise(1000), |_| None);
        for id in ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc"] {
            x.c.download(&t(id), &x.r).unwrap();
        }
        wait_for("downloads", || x.c.entries().len() == 3);
        let p = x.d.path().join("index.json");
        let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        v["aaaaaaaaaaa"] = "nonsense".into();
        std::fs::write(&p, v.to_string()).unwrap();
        std::fs::remove_file(x.d.path().join("bbbbbbbbbbb.webm")).unwrap();
        std::fs::write(x.d.path().join("aaaaaaaaaaa.1.part"), "x").unwrap();
        std::fs::write(x.d.path().join("notes.txt"), "mine").unwrap();
        let c = Cache::open(x.d.path(), 1 << 40).unwrap();
        let mut e: Vec<_> = c.entries().into_iter().map(|e| (e.track.title, e.pinned)).collect();
        e.sort();
        // The broken entry's file is still a download: kept, and never evicted.
        assert_eq!(e, [("aaaaaaaaaaa".into(), true), ("title ccccccccccc".into(), true)]);
        assert_eq!(files(&x.d), ["aaaaaaaaaaa.webm", "ccccccccccc.webm", "index.json", "notes.txt"]);
    }

    #[test]
    fn plays_offline_after_restart() {
        let data = noise(1000);
        let mut x = rig(&data, |_| None);
        x.c.download(&t("aaaaaaaaaaa"), &x.r).unwrap();
        wait_for("download", || x.c.entries().len() == 1);
        x.s = youtube(vec![], |_| Some(Resp::hang_up()));
        let yt = InnerTube::new(Http::new(None).unwrap(), Origins::all(&x.s.base));
        let r = Arc::new(Resolver::new(Arc::new(yt), Quality::Best));
        let c = Cache::open(x.d.path(), 1 << 40).unwrap();
        assert!(all(&c.track(&t("aaaaaaaaaaa"), &r).unwrap()).unwrap() == data);
        assert!(c.track(&t("bbbbbbbbbbb"), &r).is_err());
    }

    #[test]
    fn rejects_bad_ids() {
        let x = rig(&noise(1000), |_| None);
        assert!(x.c.track(&t("../../evil"), &x.r).is_err());
        assert!(x.c.remove("../index").is_err());
        assert_eq!(x.s.count("/"), 0);
    }

    #[test]
    fn a_chosen_folder_keeps_its_own_files() {
        let d = tempfile::tempdir().unwrap();
        let theirs = ["movie.part", "holiday.webm", "01-Intro.m4a", "index.json", "aaaaaaaaaaa.webm"];
        for f in theirs {
            std::fs::write(d.path().join(f), "[1]").unwrap();
        }
        let (c, note) = Cache::open_or(Some(d.path()), Path::new("unused"), 1 << 30).unwrap();
        assert_eq!((c.entries().len(), note), (0, None));
        for f in theirs {
            assert_eq!(std::fs::read(d.path().join(f)).unwrap(), b"[1]", "{f}");
        }
        // Within its own folder, too, only what it made itself goes.
        let own = d.path().join(FOLDER);
        std::fs::write(own.join("movie.part"), "x").unwrap();
        std::fs::write(own.join("aaaaaaaaaaa.17.part"), "x").unwrap();
        Cache::open_or(Some(d.path()), Path::new("unused"), 1 << 30).unwrap();
        assert!(own.join("movie.part").exists() && !own.join("aaaaaaaaaaa.17.part").exists());
    }

    #[test]
    fn a_chosen_folder_that_is_gone_gives_way_to_the_usual_one() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("file"), "x").unwrap();
        let usual = d.path().join("usual");
        let (_, note) = Cache::open_or(Some(&d.path().join("file")), &usual, 1 << 30).unwrap();
        assert!(note.unwrap().contains("cache folder"));
        assert!(usual.join("index.json").exists());
    }
}
