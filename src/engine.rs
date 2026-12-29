//! Playback. The engine thread owns the output and takes commands; a decode thread per track fills
//! a ring. The sound card's callback applies the equalizer and volume as it empties the ring.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

use crate::{
    cache::TrackFile,
    decode::Decoder,
    equalizer::{Filter, Gains},
    error::{Error, Result},
    formats::Container,
    live::Live,
    log,
};

/// Sound held ready, in milliseconds.
const RING_MS: usize = 400;
const TICK: Duration = Duration::from_millis(50);
const REPORT_EVERY: Duration = Duration::from_millis(250);
/// Silence longer than this shows as buffering.
const PATIENCE: Duration = Duration::from_millis(400);
const DEVICE_RETRY: Duration = Duration::from_secs(1);

/// What the engine and the sound card's callback share.
#[derive(Default)]
pub struct Shared {
    volume: AtomicU32,
    // All six gains change together on a preset switch.
    bands: AtomicU64,
    /// Frames heard.
    played: AtomicU64,
    failed: AtomicBool,
}

impl Shared {
    fn gains(&self) -> Gains {
        let bytes = self.bands.load(Relaxed).to_ne_bytes();
        std::array::from_fn(|i| bytes[i] as i8)
    }
}

pub trait Output {
    fn failed(&self) -> bool;
    fn play(&self);
    fn pause(&self);
}

pub type OutputFactory = Box<dyn Fn(u32, rtrb::Consumer<f32>, Arc<Shared>) -> Result<Box<dyn Output>> + Send>;

type Next = Option<(u64, Arc<TrackFile>)>;

#[derive(Clone)]
pub enum Sound {
    File(Arc<TrackFile>),
    Live(Arc<Live>),
}

impl Sound {
    /// 0 when it has no end.
    fn duration(&self) -> Duration {
        match self {
            Sound::File(f) => Duration::from_millis(f.duration_ms()),
            Sound::Live(_) => Duration::ZERO,
        }
    }

    fn failure(&self) -> Option<String> {
        match self {
            Sound::File(f) => f.failure(),
            Sound::Live(l) => l.failure(),
        }
    }

    fn open(&self, cancel: &Arc<AtomicBool>) -> Result<Decoder> {
        let cancel = cancel.clone();
        match self.clone() {
            Sound::File(f) => {
                let container = f.container();
                Decoder::open(Box::new(move || Box::new(f.reader(cancel.clone()))), container)
            }
            Sound::Live(l) => Decoder::open(Box::new(move || l.reader(cancel.clone())), Container::Aac),
        }
    }
}

/// `generation` is the caller's number for one play of one track.
pub enum Cmd {
    Load {
        generation: u64,
        track: Sound,
        at: Duration,
        play: bool,
    },
    /// What follows the loaded track without a gap.
    Next(Next),
    Play,
    Pause,
    Seek(Duration),
    Volume(f32),
    Equalizer(Gains),
    Stop,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Event {
    /// The track is heard, or ready when it was loaded paused.
    Started {
        generation: u64,
        duration: Duration,
    },
    Position {
        generation: u64,
        at: Duration,
    },
    Buffering(bool),
    /// The end was heard, and nothing followed.
    Ended {
        generation: u64,
    },
    /// `for_good`: the track itself is at fault, so trying again is of no use.
    Failed {
        generation: u64,
        why: String,
        for_good: bool,
    },
}

/// Fills `out` from the ring, and with silence what is missing. Runs in the callback: it neither
/// locks nor allocates.
fn fill(ring: &mut rtrb::Consumer<f32>, shared: &Shared, filter: &mut Filter, out: &mut [f32]) {
    let (got, missing) = ring.pop_partial_slice(out);
    filter.process(shared.gains(), got);
    let volume = f32::from_bits(shared.volume.load(Relaxed));
    got.iter_mut().for_each(|s| *s *= volume);
    missing.fill(0.0);
    shared.played.fetch_add(got.len() as u64 / 2, Relaxed);
}

enum Msg {
    Cmd(Cmd),
    /// The decode thread of session `.0` has opened its track.
    Ready(u64, u32, rtrb::Consumer<f32>, Duration),
    /// It could not go on with the track of this generation.
    Failed(u64, u64, String, bool),
    Quit,
}

pub struct Engine {
    to: Sender<Msg>,
}

impl Engine {
    pub fn spawn(factory: OutputFactory, on: Box<dyn Fn(Event) + Send>) -> Engine {
        let (to, from) = channel();
        let own = to.clone();
        let shared = Arc::new(Shared::default());
        shared.volume.store(1f32.to_bits(), Relaxed);
        let run = move || {
            State { factory, on, to: own, shared, session: None, next: None, playing: false, buffering: false, ids: 0 }
                .run(from)
        };
        std::thread::Builder::new().name("engine".into()).spawn(run).expect("a thread");
        Engine { to }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.to.send(Msg::Cmd(c));
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.to.send(Msg::Quit);
    }
}

/// What a decode thread and the engine tell each other.
#[derive(Default)]
struct Line {
    next: Next,
    /// Tracks the decoder went on to, with the frame each begins at.
    follows: VecDeque<(u64, u64, Arc<TrackFile>)>,
    written: u64,
    /// All of the track is in the ring.
    done: bool,
}

struct Session {
    id: u64,
    generation: u64,
    track: Sound,
    /// The time and frame that the position counts from.
    base: Duration,
    base_frame: u64,
    rate: u32,
    line: Arc<(Mutex<Line>, Condvar)>,
    cancel: Arc<AtomicBool>,
    ring: Option<rtrb::Consumer<f32>>,
    output: Option<Box<dyn Output>>,
    announced: bool,
    retry_at: Option<Instant>,
    heard: u64,
    heard_at: Instant,
    reported_at: Instant,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cancel.store(true, Relaxed);
        self.line.1.notify_all();
    }
}

struct State {
    factory: OutputFactory,
    on: Box<dyn Fn(Event) + Send>,
    to: Sender<Msg>,
    shared: Arc<Shared>,
    session: Option<Session>,
    next: Next,
    playing: bool,
    buffering: bool,
    ids: u64,
}

impl State {
    fn run(mut self, from: Receiver<Msg>) {
        loop {
            let busy = self.playing && self.session.is_some();
            let msg =
                if busy { from.recv_timeout(TICK) } else { from.recv().map_err(|_| RecvTimeoutError::Disconnected) };
            match msg {
                Ok(Msg::Cmd(c)) => self.command(c),
                Ok(Msg::Ready(id, rate, ring, at)) => self.ready(id, rate, ring, at),
                Ok(Msg::Failed(id, generation, why, for_good)) => {
                    if self.session.as_ref().is_some_and(|s| s.id == id) {
                        self.session = None;
                        self.buffer(false);
                        (self.on)(Event::Failed { generation, why, for_good });
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => return,
            }
            if self.playing {
                self.tick();
            }
        }
    }

    fn command(&mut self, c: Cmd) {
        match c {
            Cmd::Load { generation, track, at, play } => {
                self.next = None;
                self.playing = play;
                self.start(generation, track, at, false);
            }
            Cmd::Next(next) => {
                self.next = next.clone();
                if let Some(s) = &self.session {
                    s.line.0.lock().unwrap().next = next;
                    s.line.1.notify_all();
                }
            }
            Cmd::Play => {
                self.playing = true;
                if let Some(s) = &mut self.session {
                    s.heard_at = Instant::now();
                    if let Some(o) = &s.output {
                        o.play();
                    }
                }
            }
            Cmd::Pause => {
                self.playing = false;
                self.buffer(false);
                if let Some(o) = self.session.as_ref().and_then(|s| s.output.as_ref()) {
                    o.pause();
                }
                self.report();
            }
            Cmd::Seek(at) => {
                if let Some(s) = &self.session {
                    let (generation, track, announced) = (s.generation, s.track.clone(), s.announced);
                    self.start(generation, track, at, announced);
                }
            }
            // Loudness is heard about as the square of the amplitude's scale.
            Cmd::Volume(v) => self.shared.volume.store((v * v).clamp(0.0, 1.0).to_bits(), Relaxed),
            Cmd::Equalizer(gains) => {
                let mut bytes = [0; 8];
                bytes[..6].copy_from_slice(&gains.map(|db| db as u8));
                self.shared.bands.store(u64::from_ne_bytes(bytes), Relaxed);
            }
            Cmd::Stop => {
                (self.session, self.next, self.playing) = (None, None, false);
                self.buffer(false);
            }
        }
    }

    fn buffer(&mut self, on: bool) {
        if self.buffering != on {
            self.buffering = on;
            (self.on)(Event::Buffering(on));
        }
    }

    /// Replaces the session by one that plays `track` from `at`.
    fn start(&mut self, generation: u64, track: Sound, at: Duration, announced: bool) {
        self.session = None;
        // A new one: the old output's callback may still count for a moment.
        let volume = self.shared.volume.load(Relaxed);
        let bands = self.shared.bands.load(Relaxed);
        self.shared = Arc::new(Shared { volume: volume.into(), bands: bands.into(), ..Shared::default() });
        self.ids += 1;
        let now = Instant::now();
        let line = Arc::new((Mutex::new(Line { next: self.next.clone(), ..Line::default() }), Condvar::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let work = Work {
            id: self.ids,
            generation,
            track: track.clone(),
            line: line.clone(),
            cancel: cancel.clone(),
            to: self.to.clone(),
        };
        let spawned = std::thread::Builder::new().name("decode".into()).spawn(move || work.run(at));
        self.session = Some(Session {
            id: self.ids,
            generation,
            track,
            base: at,
            base_frame: 0,
            rate: 48000,
            line,
            cancel,
            ring: None,
            output: None,
            announced,
            retry_at: None,
            heard: 0,
            heard_at: now,
            reported_at: now,
        });
        if let Err(e) = spawned {
            let _ = self.to.send(Msg::Failed(self.ids, generation, e.to_string(), false));
        }
    }

    fn ready(&mut self, id: u64, rate: u32, ring: rtrb::Consumer<f32>, at: Duration) {
        let Some(s) = self.session.as_mut().filter(|s| s.id == id) else { return };
        (s.rate, s.ring, s.base) = (rate, Some(ring), at);
        if !s.announced {
            s.announced = true;
            let duration = s.track.duration();
            (self.on)(Event::Started { generation: s.generation, duration });
        }
        self.report();
    }

    fn position(&self) -> Option<(u64, Duration)> {
        let s = self.session.as_ref()?;
        let frames = self.shared.played.load(Relaxed).saturating_sub(s.base_frame);
        Some((s.generation, s.base + Duration::from_secs_f64(frames as f64 / s.rate as f64)))
    }

    fn report(&mut self) {
        if let Some((generation, at)) = self.position()
            && let Some(s) = self.session.as_mut().filter(|s| s.announced)
        {
            s.reported_at = Instant::now();
            (self.on)(Event::Position { generation, at });
        }
    }

    /// Looks after the output while playing.
    fn tick(&mut self) {
        let Some(s) = &mut self.session else { return };
        if s.retry_at.is_some_and(|t| t <= Instant::now()) || s.output.as_ref().is_some_and(|o| o.failed()) {
            // The ring went with the output, so the decoder starts over where the sound stopped.
            let track = s.track.clone();
            let announced = s.announced;
            if let Some((generation, at)) = self.position() {
                log::line("sound output reopened");
                self.start(generation, track, at, announced);
            }
            return;
        }
        if let Some(ring) = s.ring.take() {
            match (self.factory)(s.rate, ring, self.shared.clone()) {
                Ok(o) => {
                    o.play();
                    s.output = Some(o);
                }
                Err(e) => {
                    log::line(&format!("no sound output: {e}"));
                    s.retry_at = Some(Instant::now() + DEVICE_RETRY);
                    self.buffer(true);
                    return;
                }
            }
        }

        let played = self.shared.played.load(Relaxed);
        let mut line = s.line.0.lock().unwrap();
        while line.follows.front().is_some_and(|f| f.0 <= played) {
            let (frame, generation, track) = line.follows.pop_front().expect("just seen");
            if self.next.as_ref().is_some_and(|n| n.0 == generation) {
                self.next = None;
            }
            let duration = Duration::from_millis(track.duration_ms());
            (s.generation, s.track, s.base, s.base_frame) = (generation, Sound::File(track), Duration::ZERO, frame);
            (self.on)(Event::Started { generation, duration });
        }
        let finished = line.done && played >= line.written;
        drop(line);
        if finished {
            self.report();
            let generation = self.session.take().map_or(0, |s| s.generation);
            self.buffer(false);
            match self.next.take() {
                // Of another rate, or not there in time.
                Some((generation, track)) => self.start(generation, Sound::File(track), Duration::ZERO, false),
                None => (self.on)(Event::Ended { generation }),
            }
            return;
        }

        if played > s.heard {
            (s.heard, s.heard_at) = (played, Instant::now());
            let due = s.reported_at.elapsed() >= REPORT_EVERY;
            self.buffer(false);
            if due {
                self.report();
            }
        } else if s.heard_at.elapsed() > PATIENCE {
            self.buffer(true);
        }
    }
}

/// A decode thread's job.
struct Work {
    id: u64,
    generation: u64,
    track: Sound,
    line: Arc<(Mutex<Line>, Condvar)>,
    cancel: Arc<AtomicBool>,
    to: Sender<Msg>,
}

impl Work {
    fn run(mut self, at: Duration) {
        if let Err(e) = self.play(at)
            && !self.cancel.load(Relaxed)
        {
            // The download knows better than the reader why bytes are missing.
            let lost = self.track.failure();
            let for_good = lost.is_none() && matches!(e, Error::Unplayable(_));
            let why = lost.unwrap_or_else(|| e.to_string());
            let _ = self.to.send(Msg::Failed(self.id, self.generation, why, for_good));
        }
    }

    fn play(&mut self, at: Duration) -> Result<()> {
        let mut decoder = self.track.open(&self.cancel)?;
        // A live stream goes on from its edge.
        let at = if at.is_zero() || matches!(self.track, Sound::Live(_)) { at } else { decoder.seek(at)? };
        let rate = decoder.rate();
        let (mut ring, consumer) = rtrb::RingBuffer::new(rate as usize * RING_MS / 1000 * 2);
        let _ = self.to.send(Msg::Ready(self.id, rate, consumer, at));
        let mut buf = vec![];
        loop {
            while decoder.next(&mut buf)? {
                self.push(&mut ring, &buf)?;
                self.line.0.lock().unwrap().written += buf.len() as u64 / 2;
            }
            if let Some(why) = self.track.failure() {
                return Err(Error::Refused(why));
            }
            decoder = self.follow(rate)?;
        }
    }

    fn push(&self, ring: &mut rtrb::Producer<f32>, mut data: &[f32]) -> Result<()> {
        let mut nap = 20;
        loop {
            let before = data.len();
            data = ring.push_partial_slice(data).1;
            if data.is_empty() {
                return Ok(());
            }
            if self.cancel.load(Relaxed) {
                return Err(Error::Cancelled);
            }
            // Longer naps while nothing is taken, as when paused; still well within the ring.
            nap = if data.len() < before { 20 } else { (nap * 2).min(RING_MS as u64 / 2) };
            std::thread::sleep(Duration::from_millis(nap));
        }
    }

    /// Waits at the end of a track for one to go on with, opened. The engine takes over when the
    /// next track cannot follow in the same ring.
    fn follow(&mut self, rate: u32) -> Result<Decoder> {
        let line = self.line.clone();
        let mut l = line.0.lock().unwrap();
        l.done = true;
        let mut tried = None;
        loop {
            if self.cancel.load(Relaxed) {
                return Err(Error::Cancelled);
            }
            let Some((generation, track)) = l.next.clone().filter(|n| Some(n.0) != tried) else {
                l = line.1.wait_timeout(l, Duration::from_millis(500)).unwrap().0;
                continue;
            };
            tried = Some(generation);
            drop(l);
            let track = Sound::File(track);
            let opened = track.open(&self.cancel);
            l = line.0.lock().unwrap();
            if l.next.as_ref().is_some_and(|n| n.0 == generation)
                && let Ok(d) = opened
                && d.rate() == rate
            {
                l.next = None;
                l.done = false;
                let frame = l.written;
                if let Sound::File(f) = &track {
                    l.follows.push_back((frame, generation, f.clone()));
                }
                (self.generation, self.track) = (generation, track);
                return Ok(d);
            }
        }
    }
}

/// The default sound card, whichever that is at the time.
pub fn cpal_output() -> OutputFactory {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    struct Card {
        stream: cpal::Stream,
        shared: Arc<Shared>,
        device: Option<cpal::DeviceId>,
        looked: std::cell::Cell<Instant>,
    }
    impl Output for Card {
        fn failed(&self) -> bool {
            if self.shared.failed.load(Relaxed) {
                return true;
            }
            if self.looked.get().elapsed() < DEVICE_RETRY {
                return false;
            }
            self.looked.set(Instant::now());
            let now = cpal::default_host().default_output_device().and_then(|d| d.id().ok());
            now.is_some() && now != self.device
        }
        fn play(&self) {
            if self.stream.play().is_err() {
                self.shared.failed.store(true, Relaxed);
            }
        }
        fn pause(&self) {
            let _ = self.stream.pause();
        }
    }

    Box::new(|rate, mut ring, shared| {
        let device = cpal::default_host().default_output_device().ok_or(Error::Refused("No sound device".into()))?;
        let config = cpal::StreamConfig { channels: 2, sample_rate: rate, buffer_size: cpal::BufferSize::Default };
        let (ours, theirs) = (shared.clone(), shared.clone());
        let mut filter = Filter::new(rate, shared.gains());
        let stream = device
            .build_output_stream(
                config,
                move |out: &mut [f32], _: &cpal::OutputCallbackInfo| fill(&mut ring, &ours, &mut filter, out),
                move |e| {
                    log::line(&format!("sound output: {e}"));
                    theirs.failed.store(true, Relaxed);
                },
                None,
            )
            .map_err(|e| Error::Refused(format!("The sound device did not open: {e}")))?;
        Ok(Box::new(Card { stream, shared, device: device.id().ok(), looked: Instant::now().into() }))
    })
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// What the fake sound card saw.
    #[derive(Default)]
    pub struct Card {
        pub heard: Mutex<Vec<f32>>,
        pub rates: Mutex<Vec<u32>>,
        pub paused: AtomicBool,
        /// Fails once this many frames were heard; 0 is never.
        pub fail_at: AtomicUsize,
        /// How often opening fails from then on.
        pub refuse: AtomicUsize,
    }
    struct Fake {
        card: Arc<Card>,
        shared: Arc<Shared>,
        gone: Arc<AtomicBool>,
    }
    impl Output for Fake {
        fn failed(&self) -> bool {
            self.shared.failed.load(Relaxed)
        }
        fn play(&self) {
            self.card.paused.store(false, Relaxed);
        }
        fn pause(&self) {
            self.card.paused.store(true, Relaxed);
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            self.gone.store(true, Relaxed);
        }
    }

    /// A sound card that plays 20 times too fast.
    pub fn output(c: Arc<Card>) -> OutputFactory {
        Box::new(move |rate, mut ring, shared| {
            c.rates.lock().unwrap().push(rate);
            if c.refuse.load(Relaxed) > 0 {
                c.refuse.fetch_sub(1, Relaxed);
                return Err(Error::Net("no device".into()));
            }
            c.paused.store(true, Relaxed);
            let gone = Arc::new(AtomicBool::new(false));
            let (card, sh, g) = (c.clone(), shared.clone(), gone.clone());
            std::thread::spawn(move || {
                let mut filter = Filter::new(rate, sh.gains());
                let mut last = Instant::now();
                while !g.load(Relaxed) {
                    std::thread::sleep(Duration::from_millis(2));
                    let n = (last.elapsed().as_secs_f64() * 20.0 * rate as f64) as usize;
                    last = Instant::now();
                    if card.paused.load(Relaxed) || sh.failed.load(Relaxed) {
                        continue;
                    }
                    let before = sh.played.load(Relaxed);
                    let mut buf = vec![0.0; n * 2];
                    fill(&mut ring, &sh, &mut filter, &mut buf);
                    let new = (sh.played.load(Relaxed) - before) as usize;
                    let mut heard = card.heard.lock().unwrap();
                    heard.extend_from_slice(&buf[..new * 2]);
                    let limit = card.fail_at.load(Relaxed);
                    if limit > 0 && heard.len() / 2 >= limit {
                        card.fail_at.store(0, Relaxed);
                        sh.failed.store(true, Relaxed);
                    }
                }
            });
            Ok(Box::new(Fake { card: c.clone(), shared, gone }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::fake::Card;
    use super::*;
    use crate::testserver::wait_for;
    use std::path::Path;

    struct Rig {
        e: Engine,
        card: Arc<Card>,
        log: Arc<Mutex<Vec<Event>>>,
    }
    impl Rig {
        fn count(&self, f: impl Fn(&Event) -> bool) -> usize {
            self.log.lock().unwrap().iter().filter(|e| f(e)).count()
        }
        fn started(&self, g: u64) -> bool {
            self.count(|e| matches!(e, Event::Started { generation, .. } if *generation == g)) > 0
        }
        fn ended(&self) -> usize {
            self.count(|e| matches!(e, Event::Ended { .. }))
        }
        fn positions(&self) -> Vec<f64> {
            let log = self.log.lock().unwrap();
            log.iter()
                .filter_map(|e| if let Event::Position { at, .. } = e { Some(at.as_secs_f64()) } else { None })
                .collect()
        }
        fn heard(&self) -> f64 {
            self.card.heard.lock().unwrap().len() as f64 / 2.0
        }
        fn load(&self, generation: u64, track: &Arc<TrackFile>, at: f64, play: bool) {
            self.e.send(Cmd::Load {
                generation,
                track: Sound::File(track.clone()),
                at: Duration::from_secs_f64(at),
                play,
            });
        }
    }

    /// An engine whose sound card plays 20 times too fast.
    fn rig() -> Rig {
        let card = Arc::new(Card::default());
        let log = Arc::new(Mutex::new(vec![]));
        let l = log.clone();
        Rig { e: Engine::spawn(fake::output(card.clone()), Box::new(move |e| l.lock().unwrap().push(e))), card, log }
    }
    fn tone(ext: &str) -> Arc<TrackFile> {
        let p = format!("{}/TESTDATA/tone.{ext}", env!("CARGO_MANIFEST_DIR"));
        TrackFile::finished(Path::new(&p), if ext == "webm" { Container::WebM } else { Container::M4a }, 12000)
    }
    fn near(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() <= by, "{a} is not {b}");
    }

    #[test]
    fn plays_to_the_end() {
        let r = rig();
        r.load(1, &tone("webm"), 0.0, true);
        wait_for("the end", || r.ended() == 1);
        near(r.heard() / 48000.0, 12.0, 0.05);
        let p = r.positions();
        assert!(p.len() > 2 && p.windows(2).all(|w| w[0] <= w[1]), "{p:?}");
        let log = r.log.lock().unwrap();
        assert!(matches!(log[0], Event::Started { generation: 1, duration } if duration.as_secs() == 12));
        assert!(matches!(log.last(), Some(Event::Ended { generation: 1 })));
    }

    #[test]
    fn the_next_track_follows_without_a_gap() {
        let r = rig();
        let t = tone("webm");
        r.load(1, &t, 0.0, true);
        r.e.send(Cmd::Next(Some((2, t))));
        wait_for("the second", || r.started(2));
        assert_eq!(r.ended(), 0);
        assert!(r.heard() >= 11.9 * 48000.0);
        wait_for("the end", || r.ended() == 1);
        near(r.heard() / 48000.0, 24.0, 0.1);
        assert_eq!(*r.card.rates.lock().unwrap(), [48000]);
    }

    #[test]
    fn a_dropped_next_does_not_play() {
        let r = rig();
        let t = tone("webm");
        r.load(1, &t, 9.0, true);
        r.e.send(Cmd::Next(Some((2, t))));
        r.e.send(Cmd::Next(None));
        wait_for("the end", || r.ended() == 1);
        assert!(!r.started(2));
    }

    #[test]
    fn another_rate_reopens_the_output() {
        let r = rig();
        r.load(1, &tone("webm"), 10.0, true);
        r.e.send(Cmd::Next(Some((2, tone("m4a")))));
        wait_for("the end", || r.ended() == 1);
        assert!(r.started(2));
        near(r.heard(), 2.0 * 48000.0 + 12.0 * 44100.0, 5000.0);
        assert_eq!(*r.card.rates.lock().unwrap(), [48000, 44100]);
    }

    #[test]
    fn pause_and_seek_while_paused() {
        let r = rig();
        r.load(1, &tone("webm"), 0.0, true);
        wait_for("sound", || r.heard() > 0.0);
        r.e.send(Cmd::Pause);
        std::thread::sleep(Duration::from_millis(100));
        let h = r.heard();
        r.e.send(Cmd::Seek(Duration::from_secs(8)));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(r.heard(), h);
        near(*r.positions().last().unwrap(), 8.0, 0.03);
        r.e.send(Cmd::Play);
        wait_for("the end", || r.ended() == 1);
        near((r.heard() - h) / 48000.0, 4.0, 0.05);
    }

    #[test]
    fn a_track_can_be_loaded_paused() {
        let r = rig();
        r.load(1, &tone("webm"), 5.0, false);
        wait_for("the start", || r.started(1));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!((r.heard(), r.card.rates.lock().unwrap().len()), (0.0, 0));
        r.e.send(Cmd::Play);
        wait_for("the end", || r.ended() == 1);
        near(r.heard() / 48000.0, 7.0, 0.05);
    }

    #[test]
    fn equalizer_survives_a_load_and_can_be_bypassed() {
        let r = rig();
        let energy = |generation, gains| {
            r.card.heard.lock().unwrap().clear();
            r.e.send(Cmd::Equalizer(gains));
            r.load(generation, &tone("webm"), 11.0, true);
            wait_for("the end", || r.ended() == generation as usize);
            let samples = r.card.heard.lock().unwrap();
            samples.iter().skip(4800).map(|x| x * x).sum::<f32>()
        };
        // The fixture is a 440 Hz sine.
        let cut = energy(1, [0, 0, -12, 0, 0, 0]);
        let flat = energy(2, [0; 6]);
        assert!(cut > 0.0 && cut < flat * 0.12);
    }

    #[test]
    fn volume_zero_is_silent() {
        let r = rig();
        r.e.send(Cmd::Volume(0.0));
        r.load(1, &tone("webm"), 10.0, true);
        wait_for("the end", || r.ended() == 1);
        assert!(r.card.heard.lock().unwrap().iter().all(|s| *s == 0.0));
    }

    #[test]
    fn a_load_does_not_wait_for_a_stuck_track() {
        let (r, d) = (rig(), tempfile::tempdir().unwrap());
        r.load(1, &TrackFile::stuck(d.path()), 0.0, true);
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(r.count(|e| matches!(e, Event::Buffering(true))), 1);
        let at = Instant::now();
        r.load(2, &tone("webm"), 0.0, true);
        wait_for("the second", || r.started(2));
        assert!(at.elapsed() < Duration::from_millis(300));
        assert!(!r.started(1));
        wait_for("sound again", || r.count(|e| matches!(e, Event::Buffering(false))) == 1);
    }

    #[test]
    fn a_failed_track_says_why() {
        let (r, d) = (rig(), tempfile::tempdir().unwrap());
        let t = TrackFile::stuck(d.path());
        t.fail("no luck");
        r.load(7, &t, 0.0, true);
        wait_for("the failure", || {
            r.count(|e| matches!(e, Event::Failed { generation: 7, why, for_good: false } if why.contains("no luck")))
                == 1
        });
    }

    #[test]
    fn a_lost_device_goes_on_where_it_was() {
        let r = rig();
        r.card.fail_at.store(5 * 48000, Relaxed);
        r.card.refuse.store(0, Relaxed);
        let c = r.card.clone();
        r.load(1, &tone("webm"), 0.0, true);
        wait_for("the first output", || !c.rates.lock().unwrap().is_empty());
        r.card.refuse.store(2, Relaxed);
        wait_for("the end", || r.ended() == 1);
        assert_eq!(r.card.rates.lock().unwrap().len(), 4);
        near(r.heard() / 48000.0, 12.0, 0.3);
        assert!(r.count(|e| matches!(e, Event::Buffering(true))) >= 1);
        assert_eq!(r.count(|e| matches!(e, Event::Started { .. })), 1);
    }

    #[test]
    fn nothing_old_follows_a_new_start() {
        let r = rig();
        let t = tone("webm");
        for g in 1..=20 {
            r.load(g, &t, g as f64 / 2.0, true);
            std::thread::sleep(Duration::from_millis(g * 3));
        }
        wait_for("the end", || r.ended() == 1);
        let mut newest = 0;
        for e in r.log.lock().unwrap().iter() {
            let g = match e {
                Event::Started { generation, .. } => {
                    newest = *generation;
                    newest
                }
                Event::Position { generation, .. } | Event::Ended { generation } => *generation,
                _ => newest,
            };
            assert_eq!(g, newest);
        }
        assert_eq!(newest, 20);
    }
}
