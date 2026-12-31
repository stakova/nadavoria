//! Playback. The engine thread owns the output and takes commands; a decode thread per track fills
//! a ring. The sound card's callback applies the equalizer and volume as it empties the ring.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Condvar, LazyLock, Mutex,
        atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, AtomicU64, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

use crate::{
    blend::Blend,
    cache::TrackFile,
    decode::Decoder,
    equalizer::{Filter, Gains},
    error::{Error, Result},
    formats::Container,
    live::Live,
    log,
    rate::Rate,
    stretch::{Ease, Stretch},
};

/// Sound held ready, in milliseconds.
const RING_MS: usize = 400;
const TICK: Duration = Duration::from_millis(50);
const REPORT_EVERY: Duration = Duration::from_millis(250);
/// Silence longer than this shows as buffering.
const PATIENCE: Duration = Duration::from_millis(400);
const DEVICE_RETRY: Duration = Duration::from_secs(1);
/// For `Shared::since`.
const UNKNOWN: i64 = i64::MIN;

/// What the engine and the sound card's callback share.
#[derive(Default)]
pub struct Shared {
    volume: AtomicU32,
    // All six gains change together on a preset switch.
    bands: AtomicU64,
    /// Frames heard.
    played: AtomicU64,
    failed: AtomicBool,
    /// How much faster to play, in millionths.
    bend: AtomicI32,
    /// When the first frame would have been heard, had the sound never stopped or been bent since: on `now_us`.
    since: AtomicI64,
}

/// This device's own clock, in microseconds.
pub fn now_us() -> i64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_micros() as i64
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

    fn file(&self) -> Option<&Arc<TrackFile>> {
        if let Sound::File(f) = self { Some(f) } else { None }
    }

    /// Where it begins when somebody wants it from `at`, in seconds: what is not music there is left out.
    fn begins(&self, at: f64) -> f64 {
        self.file().and_then(|f| f.next_skip(at, at)).filter(|s| s.0 <= at).map_or(at, |s| s.1)
    }

    fn failure(&self) -> Option<String> {
        match self {
            Sound::File(f) => f.failure(),
            Sound::Live(l) => l.failure(),
        }
    }

    pub fn open(&self, cancel: &Arc<AtomicBool>) -> Result<Decoder> {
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
    /// How the loaded track goes over into this one, which `Next` named before.
    Blend(u64, Blend),
    Play,
    Pause,
    Seek(Duration),
    Volume(f32),
    /// Play this much faster, in millionths, until the next `Load` or `Seek`.
    Bend(i32),
    /// Whether to tell what is heard, for a room.
    Tell(bool),
    Equalizer(Gains),
    /// Whether loud songs are turned down.
    Even(bool),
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
    /// What the ear hears at `when`, the sound card's delay counted: `at` seconds. Only after `Cmd::Tell`.
    Heard {
        generation: u64,
        at: f64,
        when: i64,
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

/// The callback's end of the ring. It neither locks nor allocates.
pub struct Tap {
    ring: rtrb::Consumer<f32>,
    shared: Arc<Shared>,
    rate: u32,
    filter: Filter,
    bent: Option<Bent>,
}

impl Tap {
    pub fn new(rate: u32, ring: rtrb::Consumer<f32>, shared: Arc<Shared>) -> Tap {
        let filter = Filter::new(rate, shared.gains());
        Tap { ring, shared, rate, filter, bent: None }
    }

    /// Fills `out`, which is heard after `delay`, from the ring, and with silence what is missing.
    fn fill(&mut self, out: &mut [f32], delay: Duration) {
        let before = self.shared.played.load(Relaxed);
        let bend = self.shared.bend.load(Relaxed);
        if bend != 0 && self.bent.is_none() {
            self.bent = Bent::start(&mut self.ring);
        }
        let taken = match &mut self.bent {
            None => {
                let (got, missing) = self.ring.pop_partial_slice(out);
                missing.fill(0.0);
                self.filter.process(self.shared.gains(), got);
                got.len() as u64 / 2
            }
            Some(b) => {
                let taken = b.fill(&mut self.ring, bend, out);
                self.filter.process(self.shared.gains(), out);
                taken
            }
        };
        let volume = f32::from_bits(self.shared.volume.load(Relaxed));
        out.iter_mut().for_each(|s| *s *= volume);
        if taken > 0 {
            let heard = now_us() + delay.as_micros() as i64;
            self.shared.since.store(heard - (before as f64 * 1e6 / self.rate as f64) as i64, Relaxed);
            self.shared.played.fetch_add(taken, Relaxed);
        }
    }
}

/// Plays between the samples, to be a little faster or slower. Once back at the usual speed it lands on a
/// sample again, and hands on what the ring holds unchanged.
/// shortcut: four points lose up to 0.6 dB at 10 kHz while bent, which lasts seconds; a longer filter if it is heard.
struct Bent {
    /// Four frames; the place is between the second and the third.
    near: [[f32; 2]; 4],
    phase: f64,
    step: f64,
}

impl Bent {
    fn start(ring: &mut rtrb::Consumer<f32>) -> Option<Bent> {
        let mut f = [0.0; 6];
        if ring.slots() < f.len() {
            return None;
        }
        let _ = ring.pop_partial_slice(&mut f);
        Some(Bent { near: [[f[0], f[1]], [f[0], f[1]], [f[2], f[3]], [f[4], f[5]]], phase: 0.0, step: 1.0 })
    }

    /// Returns the frames taken from the ring.
    fn fill(&mut self, ring: &mut rtrb::Consumer<f32>, bend: i32, out: &mut [f32]) -> u64 {
        if bend != 0 {
            self.step = 1.0 + bend as f64 / 1e6;
        }
        let mut taken = 0;
        for i in (0..out.len()).step_by(2) {
            while self.phase >= 1.0 {
                let mut frame = [0.0; 2];
                if ring.slots() < 2 {
                    out[i..].fill(0.0);
                    return taken;
                }
                let _ = ring.pop_partial_slice(&mut frame);
                self.near = [self.near[1], self.near[2], self.near[3], frame];
                self.phase -= 1.0;
                taken += 1;
            }
            let t = self.phase as f32;
            for side in 0..2 {
                let [a, b, c, d] = self.near.map(|f| f[side]);
                out[i + side] =
                    b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)));
            }
            let was = self.phase.fract();
            self.phase += self.step;
            if bend == 0 && self.step != 1.0 && (self.phase.fract() - was).abs() > 0.5 {
                (self.phase, self.step) = (self.phase.round(), 1.0);
            }
        }
        taken
    }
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
            State {
                factory,
                on,
                to: own,
                shared,
                session: None,
                next: None,
                blend: None,
                playing: false,
                buffering: false,
                tell: false,
                even: Arc::default(),
                ids: 0,
            }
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
    blend: Option<(u64, Blend)>,
    /// Tracks the decoder went on to, with the frame each begins at and its place then.
    follows: VecDeque<(u64, f64, u64, Arc<TrackFile>)>,
    written: u64,
    /// All of the track is in the ring.
    done: bool,
}

struct Session {
    id: u64,
    generation: u64,
    track: Sound,
    /// The time, in seconds, and frame that the position counts from.
    base: f64,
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
    blend: Option<(u64, Blend)>,
    playing: bool,
    buffering: bool,
    tell: bool,
    even: Arc<AtomicBool>,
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
                (self.next, self.blend) = (None, None);
                self.playing = play;
                self.start(generation, track, at, false);
            }
            Cmd::Next(next) => {
                (self.next, self.blend) = (next.clone(), None);
                if let Some(s) = &self.session {
                    let mut l = s.line.0.lock().unwrap();
                    (l.next, l.blend) = (next, None);
                    s.line.1.notify_all();
                }
            }
            Cmd::Blend(generation, how) if self.next.as_ref().is_some_and(|n| n.0 == generation) => {
                self.blend = Some((generation, how));
                if let Some(s) = &self.session {
                    s.line.0.lock().unwrap().blend = self.blend;
                }
            }
            Cmd::Blend(..) => {}
            Cmd::Play => {
                self.playing = true;
                if let Some(s) = &mut self.session {
                    s.heard_at = Instant::now();
                    // It would count the pause as heard, until the card asks again.
                    self.shared.since.store(UNKNOWN, Relaxed);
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
            Cmd::Bend(by) => self.shared.bend.store(by, Relaxed),
            Cmd::Tell(on) => self.tell = on,
            Cmd::Equalizer(gains) => {
                let mut bytes = [0; 8];
                bytes[..6].copy_from_slice(&gains.map(|db| db as u8));
                self.shared.bands.store(u64::from_ne_bytes(bytes), Relaxed);
            }
            Cmd::Even(on) => self.even.store(on, Relaxed),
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
        let line = Arc::new((
            Mutex::new(Line { next: self.next.clone(), blend: self.blend, ..Line::default() }),
            Condvar::new(),
        ));
        let cancel = Arc::new(AtomicBool::new(false));
        let work = Work {
            id: self.ids,
            generation,
            track: track.clone(),
            line: line.clone(),
            cancel: cancel.clone(),
            even: self.even.clone(),
            to: self.to.clone(),
        };
        let spawned = std::thread::Builder::new().name("decode".into()).spawn(move || work.run(at));
        self.session = Some(Session {
            id: self.ids,
            generation,
            track,
            base: at.as_secs_f64(),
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
        (s.rate, s.ring, s.base) = (rate, Some(ring), at.as_secs_f64());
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
        Some((s.generation, Duration::from_secs_f64((s.base + frames as f64 / s.rate as f64).max(0.0))))
    }

    fn report(&mut self) {
        if let Some((generation, at)) = self.position()
            && let Some(s) = self.session.as_mut().filter(|s| s.announced)
        {
            s.reported_at = Instant::now();
            (self.on)(Event::Position { generation, at });
        }
    }

    /// Only while sound comes: what is heard goes on by the clock.
    fn tell(&self) {
        if let Some(s) = self.session.as_ref().filter(|_| self.tell) {
            let since = self.shared.since.load(Relaxed);
            if since == UNKNOWN {
                return;
            }
            let when = now_us();
            let since = when - since;
            let at = s.base + since as f64 / 1e6 - s.base_frame as f64 / s.rate as f64;
            (self.on)(Event::Heard { generation: s.generation, at, when });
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
            let (frame, base, generation, track) = line.follows.pop_front().expect("just seen");
            if self.next.as_ref().is_some_and(|n| n.0 == generation) {
                self.next = None;
            }
            let duration = Duration::from_millis(track.duration_ms());
            let new = s.generation != generation;
            (s.generation, s.track, s.base, s.base_frame) = (generation, Sound::File(track), base, frame);
            // Otherwise it only went on elsewhere.
            if new {
                (self.on)(Event::Started { generation, duration });
            }
        }
        let finished = line.done && played >= line.written;
        drop(line);
        if finished {
            self.report();
            let generation = self.session.take().map_or(0, |s| s.generation);
            self.buffer(false);
            match self.next.take() {
                // Not there in time.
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
                self.tell();
            }
        } else if s.heard_at.elapsed() > PATIENCE {
            self.buffer(true);
        }
    }
}

/// The number of a play, its song, and how that comes in.
type Coming = (u64, Arc<TrackFile>, Blend);

/// How long a song that came in at another speed takes to its own, in seconds.
pub const EASE: f64 = 8.0;

/// Turns one song down while `even` says so. A change takes some 10 ms, so that nobody hears a click.
struct Level {
    even: Arc<AtomicBool>,
    gain: f32,
    now: f32,
    pace: f32,
}

impl Level {
    fn new(rate: u32, gain: f32, even: Arc<AtomicBool>) -> Level {
        let mut l = Level { even, gain, now: 1.0, pace: 1.0 - (-100.0 / rate as f32).exp() };
        l.now = l.wanted();
        l
    }

    fn wanted(&self) -> f32 {
        if self.even.load(Relaxed) { self.gain } else { 1.0 }
    }

    fn turn(&mut self, sound: &mut [f32]) {
        let to = self.wanted();
        if self.now == 1.0 && to == 1.0 {
            return;
        }
        for f in sound.as_chunks_mut::<2>().0 {
            if self.now != to {
                self.now += (to - self.now) * self.pace;
                if (self.now - to).abs() < 1e-4 {
                    self.now = to;
                }
            }
            *f = f.map(|x| x * self.now);
        }
    }
}

/// Brings a song in as loud as the one before it, and little by little to its own loudness.
struct Meet {
    gain: f32,
    hold: f32,
    over: f32,
    done: f32,
}

impl Meet {
    /// `level` is how much louder the first one is, for a blend of so many `frames`.
    fn new(level: f32, frames: usize, rate: u32) -> Option<Meet> {
        if !(level.is_finite() && level > 0.0) {
            return None;
        }
        let (gain, frames) = (level.clamp(0.5, 1.4), frames as f32);
        // A song that was made louder is back before it is alone: nothing holds its peaks then.
        let (hold, over) = if gain > 1.0 { (frames / 2.0, frames / 2.0) } else { (frames, EASE as f32 * rate as f32) };
        Some(Meet { gain, hold, over, done: 0.0 })
    }

    fn turn(&mut self, sound: &mut [f32]) {
        for f in sound.as_chunks_mut::<2>().0 {
            let part = ((self.done - self.hold) / self.over).clamp(0.0, 1.0);
            if part == 1.0 {
                return;
            }
            let gain = self.gain.powf(1.0 - part);
            *f = f.map(|x| x * gain);
            self.done += 1.0;
        }
    }
}

/// A song on its way into the ring, at the ring's rate.
struct Voice {
    decoder: Decoder,
    level: Level,
    turn: Option<Rate>,
    stretch: Option<Stretch>,
    meet: Option<Meet>,
    raw: Vec<f32>,
    ready: Vec<f32>,
    /// So much of `ready` was taken.
    used: usize,
    over: bool,
}

impl Voice {
    fn new(decoder: Decoder, turn: Option<Rate>, level: Level) -> Voice {
        Voice { decoder, level, turn, stretch: None, meet: None, raw: vec![], ready: vec![], used: 0, over: false }
    }

    fn left(&self) -> &[f32] {
        &self.ready[self.used..]
    }

    /// Sees to it that something is left; `false` at the end.
    fn more(&mut self) -> Result<bool> {
        while self.left().is_empty() {
            if self.over {
                return Ok(false);
            }
            self.used = 0;
            self.over = !self.decoder.next(&mut self.ready)?;
            if self.over {
                self.ready.clear();
            }
            self.level.turn(&mut self.ready);
            if let Some(t) = &mut self.turn {
                std::mem::swap(&mut self.raw, &mut self.ready);
                self.ready.clear();
                if self.over { t.end(&mut self.ready) } else { t.turn(&self.raw, &mut self.ready) }
            }
            if let Some(s) = &mut self.stretch {
                std::mem::swap(&mut self.raw, &mut self.ready);
                self.ready.clear();
                s.turn(&self.raw, &mut self.ready);
                if self.over {
                    s.end(&mut self.ready);
                }
            }
            if let Some(m) = &mut self.meet {
                m.turn(&mut self.ready);
            }
        }
        Ok(true)
    }

    /// Takes nothing more from the song.
    fn end(&mut self) {
        self.ready.clear();
        (self.used, self.over) = (0, true);
    }

    /// Puts the next `frames` into `to`, silence after the end.
    fn take(&mut self, frames: usize, to: &mut Vec<f32>) -> Result<()> {
        to.clear();
        let mut done = Ok(true);
        while to.len() < frames * 2 {
            done = self.more();
            if !matches!(done, Ok(true)) {
                break;
            }
            let n = self.left().len().min(frames * 2 - to.len());
            to.extend_from_slice(&self.ready[self.used..self.used + n]);
            self.used += n;
        }
        to.resize(frames * 2, 0.0);
        done.map(drop)
    }
}

/// Takes one song out and the next in, as a disc jockey does: the bass, of which two at once are mud, changes hands
/// in the middle of the first one's leaving, and all else little by little.
struct Desk {
    pole: f32,
    gain: f32,
    release: f32,
    /// The bass of each song and side, and that once more.
    low: [[f32; 2]; 4],
    done: f32,
    frames: f32,
    turn: f32,
    /// What is heard again of the first song, and where in it.
    echo: Vec<[f32; 2]>,
    at: usize,
}

impl Desk {
    fn new(rate: u32, frames: usize, turn: usize, echo: f64) -> Desk {
        let pole = 1.0 - (-std::f32::consts::TAU * 200.0 / rate as f32).exp();
        let release = 1. - (-1. / (0.060 * rate as f32)).exp();
        let echo = if (0.1..=1.0).contains(&echo) { vec![[0.0; 2]; (echo * rate as f64) as usize] } else { vec![] };
        Desk {
            pole,
            gain: 1.,
            release,
            low: [[0.0; 2]; 4],
            done: 0.0,
            frames: frames as f32,
            turn: turn as f32,
            echo,
            at: 0,
        }
    }

    fn mix(&mut self, out: &mut [f32], into: &[f32]) {
        use std::f32::consts::FRAC_PI_2;
        for (a, b) in out.as_chunks_mut::<2>().0.iter_mut().zip(into.as_chunks::<2>().0) {
            let come = (self.done / self.turn).min(1.0);
            let part = ((self.done - self.frames) / self.turn + 1.0).max(0.0);
            self.done += 1.0;
            let ease = |x: f32| x * x * (3. - 2. * x) * FRAC_PI_2;
            // One that is heard again leaves in half the time: its echoes take the rest.
            let gone = if self.echo.is_empty() { part } else { (part * 2.0).min(1.0) };
            let (into, away) = (ease(come).sin(), ease(gone).cos());
            let (low_into, low_away) = ease(((part - 0.5) * 8.0 + 0.5).clamp(0.0, 1.0)).sin_cos();
            for side in 0..2 {
                let mut low = [a[side], b[side]];
                for (song, x) in low.iter_mut().enumerate() {
                    for l in &mut self.low[song * 2 + side] {
                        *l += (*x - *l) * self.pole;
                        *x = *l;
                    }
                }
                let mut first = (a[side] - low[0]) * away;
                if let Some(echo) = self.echo.get_mut(self.at) {
                    // Without its bass, and each time quieter.
                    let again = echo[side] * 0.6;
                    echo[side] = if part > 0.0 { first + again } else { 0.0 };
                    first += again * (1.0 - part);
                }
                a[side] = low[0] * low_away + low[1] * low_into + first + (b[side] - low[1]) * into;
            }
            self.at = if self.at + 1 < self.echo.len() { self.at + 1 } else { 0 };
            // Ease peaks into the available headroom with the same gain on both channels.
            let peak = a[0].abs().max(a[1].abs());
            self.gain += (1. - self.gain) * self.release;
            let overlap = (come * (1. - part) * 4.).min(1.);
            let knee = 0.1 * overlap;
            let limit = if peak > 1. - knee {
                let over = peak - (1. - knee);
                (1. - knee + over * knee / (knee + over)) / peak
            } else {
                1.
            };
            self.gain = self.gain.min(limit);
            let gain = (1. - (1. - self.gain) * overlap).min(limit);
            a[0] *= gain;
            a[1] *= gain;
        }
    }
}

/// A blend that comes too late for its place is at least and at most this long, in seconds.
const LEAST: f64 = 1.0;
const LATE: f64 = 8.0;

/// How long the song takes to go over what is not music, in seconds, and to go out before it.
const JUMP: f64 = 0.3;

/// A decode thread's job.
struct Work {
    id: u64,
    generation: u64,
    track: Sound,
    line: Arc<(Mutex<Line>, Condvar)>,
    cancel: Arc<AtomicBool>,
    even: Arc<AtomicBool>,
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
        let at = Duration::from_secs_f64(self.track.begins(at.as_secs_f64()));
        // A live stream goes on from its edge.
        let at = if at.is_zero() || matches!(self.track, Sound::Live(_)) { at } else { decoder.seek(at)? };
        let rate = decoder.rate();
        let (mut ring, consumer) = rtrb::RingBuffer::new(rate as usize * RING_MS / 1000 * 2);
        let _ = self.to.send(Msg::Ready(self.id, rate, consumer, at));
        let level = self.level(rate);
        let mut voice = Voice::new(decoder, None, level);
        // Where in the song the frame `first` is.
        let (mut base, mut first) = (at.as_secs_f64(), 0);
        // Where in it the listener came in.
        let mut from = base;
        loop {
            while voice.more()? {
                if let Some((frames, how, last)) = self.jumps(from, base, first, rate, voice.left().len() as u64 / 2) {
                    let until = voice.used + frames as usize * 2;
                    self.put(&mut ring, &voice.ready[voice.used..until])?;
                    voice.used = until;
                    if last {
                        let (mut out, frames) = (vec![], (JUMP * rate as f64) as usize);
                        voice.take(frames, &mut out)?;
                        let left = |i: usize| 1.0 - i as f32 / frames as f32;
                        out.as_chunks_mut::<2>()
                            .0
                            .iter_mut()
                            .enumerate()
                            .for_each(|(i, f)| *f = f.map(|x| x * left(i)));
                        self.put(&mut ring, &out)?;
                        voice.end();
                    } else if let Some(file) = self.track.file().cloned() {
                        from = how.into;
                        (base, first) = self.blend(&mut ring, &mut voice, (self.generation, file, how), rate)?;
                    }
                    continue;
                }
                match self.meets(base, first, rate, voice.left().len() as u64 / 2) {
                    Some((frames, next)) => {
                        let until = voice.used + frames as usize * 2;
                        self.put(&mut ring, &voice.ready[voice.used..until])?;
                        voice.used = until;
                        from = next.2.into;
                        (base, first) = self.blend(&mut ring, &mut voice, next, rate)?;
                    }
                    None => {
                        self.put(&mut ring, voice.left())?;
                        voice.used = voice.ready.len();
                    }
                }
            }
            if let Some(why) = self.track.failure() {
                return Err(Error::Refused(why));
            }
            let (decoder, at) = self.follow()?;
            let turn = (decoder.rate() != rate).then(|| Rate::new(decoder.rate(), rate));
            // From where the last one was: songs that belong together may have no silence between them.
            let level = Level { now: voice.level.now, ..self.level(decoder.rate()) };
            voice = Voice::new(decoder, turn, level);
            (base, first, from) = (at, self.line.0.lock().unwrap().written, at);
        }
    }

    /// For the song that `track` is by now.
    fn level(&self, rate: u32) -> Level {
        Level::new(rate, self.track.file().map_or(1.0, |f| f.gain()), self.even.clone())
    }

    /// Whether a part that is not music begins within the coming `frames`, or has begun: after how many, how the
    /// song goes over it, and whether it is the last one. `from` is where the listener came in.
    fn jumps(&self, from: f64, base: f64, first: u64, rate: u32, frames: u64) -> Option<(u64, Blend, bool)> {
        let file = self.track.file()?;
        let now = base + (self.line.0.lock().unwrap().written - first) as f64 / rate as f64;
        let (start, end) = file.next_skip(from, now)?;
        let after = ((start - now).max(0.0) * rate as f64) as u64;
        let how = Blend { out: start.max(now), into: end, long: JUMP, turn: JUMP, speed: 1.0, level: 0.0, echo: 0.0 };
        (after < frames).then_some((after, how, end * 1e3 >= file.duration_ms() as f64))
    }

    /// Whether the next song comes in within the coming `frames`: after how many, and how.
    fn meets(&self, base: f64, first: u64, rate: u32, frames: u64) -> Option<(u64, Coming)> {
        let mut l = self.line.0.lock().unwrap();
        let (generation, mut how) = l.blend?;
        let after = ((how.out - base) * rate as f64).round() as i64 - (l.written - first) as i64;
        if after >= frames as i64 {
            return None;
        }
        l.blend = None;
        let (_, track) = l.next.clone().filter(|n| n.0 == generation)?;
        if after < 0 {
            // Late, as after a jump to near the end: at once, in the time that is left, and without the beat.
            let now = how.out - after as f64 / rate as f64;
            let left = how.out + how.long - now;
            let long = if left >= LEAST { left } else { (self.track.file()?.music().1 - now).min(LATE) };
            if long < LEAST {
                return None;
            }
            how = Blend { out: now, long, turn: how.turn.min(long), speed: 1.0, ..how };
        }
        Some((after.max(0) as u64, (generation, track, how)))
    }

    /// Lets `voice` go over into the next song, and says where that one is at which frame. If it cannot be
    /// opened, `voice` goes on to its end.
    fn blend(
        &mut self,
        ring: &mut rtrb::Producer<f32>,
        voice: &mut Voice,
        next: Coming,
        rate: u32,
    ) -> Result<(f64, u64)> {
        let (generation, file, how) = next;
        let track = Sound::File(file.clone());
        let opened = track.open(&self.cancel).and_then(|mut d| {
            let at = if how.into > 0.0 { d.seek(Duration::from_secs_f64(how.into))? } else { Duration::ZERO };
            Ok((d, at.as_secs_f64()))
        });
        let frames = (how.long * rate as f64) as usize;
        let frame = {
            let mut l = self.line.0.lock().unwrap();
            let Ok((_, at)) = &opened else { return Ok((how.out, l.written)) };
            // The song may only go on elsewhere.
            if generation != self.generation {
                l.next = None;
            }
            // As if it had always been at its own speed: that is where it is once it has come back to it.
            // shortcut: until then the place shown is wrong by up to a second, matters when lyrics begin at once
            let base = at + (how.speed - 1.0) * (how.long + EASE / 2.0);
            let frame = l.written;
            l.follows.push_back((frame, base, generation, file));
            (base, frame)
        };
        let (d, _) = opened?;
        (self.generation, self.track) = (generation, track);
        let ease = Ease { speed: how.speed, hold: how.long * rate as f64, over: EASE * rate as f64 };
        let turn = (d.rate() != rate).then(|| Rate::new(d.rate(), rate));
        let level = self.level(d.rate());
        let stretch = (how.speed != 1.0).then(|| Stretch::new(rate, ease));
        // As both are heard: loud songs may be turned down.
        let meet = Meet::new(how.level * voice.level.wanted() / level.wanted(), frames, rate);
        let mut new = Voice { stretch, meet, ..Voice::new(d, turn, level) };
        let (mut out, mut into) = (vec![], vec![]);
        let mut desk = Desk::new(rate, frames, (how.turn * rate as f64) as usize, how.echo);
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(1024);
            // One that is over, or breaks off, is silent for the rest.
            let _ = voice.take(n, &mut out);
            new.take(n, &mut into)?;
            desk.mix(&mut out, &into);
            self.put(ring, &out)?;
            done += n;
        }
        *voice = new;
        Ok(frame)
    }

    /// Hands on sound, and counts it.
    fn put(&self, ring: &mut rtrb::Producer<f32>, sound: &[f32]) -> Result<()> {
        self.push(ring, sound)?;
        self.line.0.lock().unwrap().written += sound.len() as u64 / 2;
        Ok(())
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

    /// Waits at the end of a track for one to go on with, opened, and says where that begins.
    fn follow(&mut self) -> Result<(Decoder, f64)> {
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
            let opened = track.open(&self.cancel).and_then(|mut d| {
                let at = track.begins(0.0);
                let at = if at > 0.0 { d.seek(Duration::from_secs_f64(at))?.as_secs_f64() } else { 0.0 };
                Ok((d, at))
            });
            l = line.0.lock().unwrap();
            if l.next.as_ref().is_some_and(|n| n.0 == generation)
                && let Ok(d) = opened
            {
                l.next = None;
                l.done = false;
                let frame = l.written;
                if let Sound::File(f) = &track {
                    l.follows.push_back((frame, d.1, generation, f.clone()));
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

    Box::new(move |rate, ring, shared| {
        let device = cpal::default_host().default_output_device().ok_or(Error::Refused("No sound device".into()))?;
        let config = cpal::StreamConfig { channels: 2, sample_rate: rate, buffer_size: cpal::BufferSize::Default };
        let (mut tap, theirs) = (Tap::new(rate, ring, shared.clone()), shared.clone());
        let stream = device
            .build_output_stream(
                config,
                move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    let t = info.timestamp();
                    tap.fill(out, t.playback.duration_since(t.callback));
                },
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
        output_at(c, 20.0)
    }

    pub fn output_at(c: Arc<Card>, speed: f64) -> OutputFactory {
        Box::new(move |rate, ring, shared| {
            c.rates.lock().unwrap().push(rate);
            if c.refuse.load(Relaxed) > 0 {
                c.refuse.fetch_sub(1, Relaxed);
                return Err(Error::Net("no device".into()));
            }
            c.paused.store(true, Relaxed);
            let gone = Arc::new(AtomicBool::new(false));
            let (card, sh, g) = (c.clone(), shared.clone(), gone.clone());
            let mut tap = Tap::new(rate, ring, shared.clone());
            std::thread::spawn(move || {
                let mut last = Instant::now();
                while !g.load(Relaxed) {
                    std::thread::sleep(Duration::from_millis(2));
                    let n = (last.elapsed().as_secs_f64() * speed * rate as f64) as usize;
                    last = Instant::now();
                    if card.paused.load(Relaxed) || sh.failed.load(Relaxed) {
                        continue;
                    }
                    let before = sh.played.load(Relaxed);
                    let mut buf = vec![0.0; n * 2];
                    tap.fill(&mut buf, Duration::ZERO);
                    // Played a little faster, it takes more than it fills.
                    let new = ((sh.played.load(Relaxed) - before) as usize).min(n);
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

    /// A tap on `frames` frames of a 1 kHz tone, whose right channel is upside down.
    fn tap(frames: usize) -> (Tap, Vec<f32>) {
        let tone: Vec<f32> =
            (0..frames).map(|i| (i as f32 * std::f32::consts::TAU / 48.0).sin() * 0.5).flat_map(|s| [s, -s]).collect();
        let (mut p, c) = rtrb::RingBuffer::new(tone.len());
        let _ = p.push_partial_slice(&tone);
        let shared = Shared { volume: 1f32.to_bits().into(), ..Shared::default() };
        (Tap::new(48000, c, Arc::new(shared)), tone)
    }
    fn pour(t: &mut Tap, frames: usize) -> Vec<f32> {
        let mut all = vec![];
        while all.len() < frames * 2 {
            let mut out = vec![9.0; 960.min(frames * 2 - all.len())];
            t.fill(&mut out, Duration::ZERO);
            all.extend(out);
        }
        all
    }

    #[test]
    fn unbent_sound_is_handed_on_unchanged() {
        let (mut t, tone) = tap(4800);
        assert_eq!(pour(&mut t, 4800), tone);
        assert_eq!(pour(&mut t, 10), [0.0; 20]);
        assert_eq!(t.shared.played.load(Relaxed), 4800);
    }

    #[test]
    fn a_bend_takes_more_or_less_and_does_not_click() {
        for bend in [5000, -5000] {
            let (mut t, _) = tap(60000);
            pour(&mut t, 480);
            t.shared.bend.store(bend, Relaxed);
            let out = pour(&mut t, 48000);
            let taken = t.shared.played.load(Relaxed) as f64 - 480.0;
            near(taken, 48000.0 * (1.0 + bend as f64 / 1e6), 4.0);
            // No step is steeper than the tone itself can be.
            let most = out.windows(3).map(|w| (w[2] - w[0]).abs()).fold(0.0, f32::max);
            assert!(most < 0.5 * std::f32::consts::TAU / 48.0 * 1.02, "{most}");
            assert!(out.chunks(2).all(|f| f[0] == -f[1]));
        }
    }

    #[test]
    fn after_a_bend_the_samples_are_the_songs_own_again() {
        for bend in [5000, -5000] {
            let (mut t, tone) = tap(20000);
            t.shared.bend.store(bend, Relaxed);
            pour(&mut t, 4800);
            t.shared.bend.store(0, Relaxed);
            pour(&mut t, 480);
            let out = pour(&mut t, 48);
            assert!(tone.windows(96).step_by(2).any(|w| w == out), "{bend}");
        }
    }

    #[test]
    fn a_dry_ring_is_silence_while_bent_too() {
        let (mut t, _) = tap(100);
        t.shared.bend.store(5000, Relaxed);
        let out = pour(&mut t, 480);
        assert!(out[220..].iter().all(|s| *s == 0.0));
        assert_eq!(t.shared.played.load(Relaxed), 97);
    }

    #[test]
    fn what_is_heard_lags_by_the_cards_delay() {
        let (mut t, _) = tap(9600);
        let mut out = [0.0; 9600];
        t.fill(&mut out, Duration::from_millis(80));
        t.fill(&mut out, Duration::from_millis(80));
        // The second 100 ms begin to be heard in 80 ms, so now it is at 20 ms.
        near((now_us() - t.shared.since.load(Relaxed)) as f64, 20_000.0, 2_000.0);
    }

    #[test]
    fn it_tells_what_is_heard_only_when_asked() {
        let r = rig();
        let told = |r: &Rig| r.count(|e| matches!(e, Event::Heard { .. }));
        let t = tone("webm");
        r.load(1, &t, 0.0, true);
        r.e.send(Cmd::Next(Some((2, t))));
        wait_for("a position", || r.positions().len() > 1);
        assert_eq!(told(&r), 0);
        r.e.send(Cmd::Tell(true));
        wait_for("what is heard", || told(&r) > 0);
    }

    #[test]
    fn a_pause_does_not_count_as_heard() {
        let r = rig();
        let t = tone("webm");
        r.load(1, &t, 0.0, true);
        r.e.send(Cmd::Next(Some((2, t))));
        r.e.send(Cmd::Tell(true));
        wait_for("a position", || r.positions().len() > 1);
        r.e.send(Cmd::Pause);
        std::thread::sleep(Duration::from_millis(1500));
        r.log.lock().unwrap().clear();
        r.e.send(Cmd::Play);
        wait_for("what is heard", || r.count(|e| matches!(e, Event::Heard { .. })) > 0);
        let log = r.log.lock().unwrap();
        // It is told right after the position.
        let i = log.iter().position(|e| matches!(e, Event::Heard { .. })).unwrap();
        let [Event::Position { at: handed, .. }, Event::Heard { at, .. }] = &log[i - 1..=i] else { panic!("{log:?}") };
        // The card is 20 times too fast, so this is no more than near.
        near(*at, handed.as_secs_f64(), 1.0);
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

    /// The tone, said to be so many dB too loud.
    fn loud_tone(db: f32) -> Arc<TrackFile> {
        let p = format!("{}/TESTDATA/tone.webm", env!("CARGO_MANIFEST_DIR"));
        TrackFile::as_loud_as(Path::new(&p), Container::WebM, 12000, Some(db))
    }

    /// The loudest sample from second `from` to `to` of what was heard.
    fn peak(r: &Rig, from: f64, to: f64) -> f32 {
        let at = |s: f64| (s * 96000.0) as usize;
        r.card.heard.lock().unwrap()[at(from)..at(to)].iter().fold(0f32, |m, s| m.max(s.abs()))
    }

    #[test]
    fn loud_songs_are_turned_down_and_no_others() {
        for (db, even, less) in [(6.02, true, 0.5), (6.02, false, 1.0), (-9.0, true, 1.0), (60.0, true, 0.2)] {
            let r = rig();
            r.e.send(Cmd::Even(even));
            r.load(1, &tone("webm"), 0.0, true);
            r.e.send(Cmd::Next(Some((2, loud_tone(db)))));
            wait_for("the end", || r.ended() == 1);
            near((peak(&r, 13.0, 23.0) / peak(&r, 1.0, 11.0)).into(), less, 0.01);
        }
    }

    #[test]
    fn in_a_blend_each_song_keeps_its_own_level() {
        let r = rig();
        r.e.send(Cmd::Even(true));
        r.load(1, &loud_tone(12.04), 0.0, true);
        r.e.send(Cmd::Next(Some((2, loud_tone(6.02)))));
        r.e.send(Cmd::Blend(2, Blend { out: 8.0, into: 1.0, long: 2.0, turn: 2.0, speed: 1.0, level: 0.0, echo: 0.0 }));
        wait_for("the end", || r.ended() == 1);
        near((peak(&r, 11.0, 18.0) / peak(&r, 1.0, 7.0)).into(), 2.0, 0.05);
        assert!(peak(&r, 8.0, 10.0) < peak(&r, 11.0, 18.0) * 1.5);
    }

    #[test]
    fn the_level_changes_without_a_click() {
        let even = Arc::new(AtomicBool::new(false));
        let mut l = Level::new(48000, 0.25, even.clone());
        let mut before = vec![1.0; 960];
        l.turn(&mut before);
        assert_eq!(before, [1.0; 960]);
        for (on, end) in [(true, 0.25), (false, 1.0)] {
            even.store(on, Relaxed);
            let mut s = vec![1.0; 96000 / 5];
            l.turn(&mut s);
            assert!(s.windows(3).all(|w| (w[2] - w[0]).abs() < 0.002), "a step");
            assert_eq!((s[s.len() - 1], s[0] == s[1]), (end, true));
        }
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
    fn mix_limits_peaks_without_moving_the_stereo_image() {
        let mut desk = Desk::new(48000, 480, 480, 0.0);
        let mut out = [1., -0.5].repeat(480);
        desk.mix(&mut out, &[1., -0.5].repeat(480));
        assert!(out.as_chunks::<2>().0.iter().all(|s| s[0].abs() <= 1. && s[1] == -0.5 * s[0]));
    }

    #[test]
    fn a_short_peak_recovers_gradually_and_the_mix_ends_at_unity() {
        let mut desk = Desk::new(48000, 48000, 48000, 0.0);
        let mut out = [0.1, 0.1].repeat(48000);
        let mut next = out.clone();
        out[48000] = 1.;
        next[48000] = 1.;
        desk.mix(&mut out[..48002], &next[..48002]);
        let reduced = desk.gain;
        assert!(reduced < 0.9);
        desk.mix(&mut out[48002..48962], &next[48002..48962]);
        assert!(desk.gain > reduced && desk.gain < 0.95);
        desk.mix(&mut out[48962..], &next[48962..]);
        assert!((out[95998] - 0.1).abs() < 0.0001);
    }

    #[test]
    fn two_songs_blend() {
        let r = rig();
        let t = tone("webm");
        r.load(1, &t, 0.0, true);
        r.e.send(Cmd::Next(Some((2, t.clone()))));
        r.e.send(Cmd::Blend(
            2,
            Blend { out: 8.0, into: 1.0, long: 2.0, turn: 2.0, speed: 1.02, level: 0.0, echo: 0.0 },
        ));
        // Not about the next one.
        r.e.send(Cmd::Blend(3, Blend { out: 3.0, into: 0.0, long: 2.0, turn: 2.0, speed: 1.0, level: 0.0, echo: 0.0 }));
        wait_for("the second", || r.started(2));
        let heard = r.heard() / 48000.0;
        assert!((7.9..9.5).contains(&heard), "it came in at {heard}");
        r.e.send(Cmd::Next(None));
        wait_for("the end", || r.ended() == 1);
        // 8 s of the first and 11 s of the second, which was 2 % faster for 2 s and on its way back for as long as that takes.
        near(r.heard() / 48000.0, 19.0 - 0.02 * (2.0 + EASE / 2.0), 0.03);
        let log = r.log.lock().unwrap();
        let last = log.iter().rev().find_map(|e| match e {
            Event::Position { generation: 2, at } => Some(at.as_secs_f64()),
            _ => None,
        });
        near(last.unwrap(), 12.0, 0.03);
        // Never a hole, and never louder than both together.
        let sound = r.card.heard.lock().unwrap();
        let peak = |c: &[f32]| c.iter().fold(0f32, |m, s| m.max(s.abs()));
        let usual = peak(&sound[48000 * 4..48000 * 8]);
        for c in sound[48000 * 2..48000 * 36].chunks(960) {
            assert!(peak(c) > 0.0 && peak(c) < usual * 1.5, "{}", peak(c));
        }
    }

    #[test]
    fn the_bass_changes_hands_in_the_middle() {
        let tone = |hz: f64| -> Vec<f32> {
            (0..48000 * 8).flat_map(|i| [(i as f64 / 48000.0 * hz * std::f64::consts::TAU).sin() as f32; 2]).collect()
        };
        let loud = |s: &[f32], t: f64| s[(t * 96000.0) as usize..][..9600].iter().fold(0f32, |m, s| m.max(s.abs()));
        let (none, bass, high) = (vec![0.0; 96000 * 8], tone(50.0), tone(2000.0));
        let mixed = |out: &[f32], into: &[f32]| {
            let (mut desk, mut out) = (Desk::new(48000, 48000 * 8, 48000 * 8, 0.0), out.to_vec());
            out.chunks_mut(2048).zip(into.chunks(2048)).for_each(|(a, b)| desk.mix(a, b));
            out
        };
        let (away, into) = (mixed(&bass, &none), mixed(&none, &bass));
        assert!(loud(&away, 3.0) > 0.85 && loud(&away, 5.0) < 0.3, "{} {}", loud(&away, 3.0), loud(&away, 5.0));
        assert!(loud(&into, 3.0) < 0.3 && loud(&into, 5.0) > 0.85, "{} {}", loud(&into, 3.0), loud(&into, 5.0));
        // All else is half way there in the middle.
        for (out, into) in [(&high, &none), (&none, &high)] {
            assert!((loud(&mixed(out, into), 3.95) - 0.71).abs() < 0.03);
        }
    }

    #[test]
    fn a_song_comes_in_as_loud_as_the_last_and_goes_to_its_own_loudness() {
        assert!(Meet::new(0.0, 10, 10).is_none() && Meet::new(f32::NAN, 10, 10).is_none());
        // A blend of 2 s at 100 samples a second.
        let at = |level: f32, times: [usize; 4]| {
            let mut sound = vec![1.0; 2 * 1200];
            Meet::new(level, 200, 100).unwrap().turn(&mut sound);
            times.map(|t| (sound[2 * t] * 100.0).round() / 100.0)
        };
        assert_eq!(at(0.5, [0, 199, 600, 1100]), [0.5, 0.5, 0.71, 1.0]);
        assert_eq!(at(0.01, [0, 199, 600, 1100]), [0.5, 0.5, 0.71, 1.0]);
        assert_eq!(at(1.4, [0, 99, 150, 200]), [1.4, 1.4, 1.18, 1.0]);
    }

    #[test]
    fn echoes_follow_the_first_song_and_are_over_with_it() {
        // One click of the first song, early in a blend of 2 s, then nothing.
        let heard = |echo: f64| {
            let (mut desk, mut out) = (Desk::new(48000, 96000, 96000, echo), vec![0.0; 192000]);
            out[2 * 4800..2 * 4803].fill(0.8);
            desk.mix(&mut out, &vec![0.0; 192000]);
            [0.1, 0.35, 0.6, 1.85].map(|t| {
                let at = (t * 96000.0) as usize;
                out[at - 96..at + 192].iter().fold(0f32, |m, s| m.max(s.abs()))
            })
        };
        let [click, once, twice, last] = heard(0.25);
        assert!(
            click > 0.7 && once > 0.3 && twice > 0.1 && twice < once && last < 0.02,
            "{click} {once} {twice} {last}"
        );
        assert!(heard(0.0)[1] < 0.05);
        assert!(Desk::new(48000, 1, 1, 1e9).echo.is_empty() && Desk::new(48000, 1, 1, f64::NAN).echo.is_empty());
    }

    #[test]
    fn a_blend_that_comes_late_begins_at_once() {
        // From 5 s, where it should have begun at 4; and from 9 s, where it should be over.
        for (from, least, most) in [(5.0, 11.0, 15.0), (9.0, 11.0, 13.0)] {
            let r = rig();
            let t = tone("webm");
            r.load(1, &t, from, true);
            r.e.send(Cmd::Next(Some((2, t.clone()))));
            r.e.send(Cmd::Blend(
                2,
                Blend { out: 4.0, into: 1.0, long: 4.0, turn: 4.0, speed: 1.02, level: 0.0, echo: 0.0 },
            ));
            wait_for("the end", || r.ended() == 1);
            let heard = r.heard() / 48000.0;
            assert!((least - 0.1..most).contains(&heard), "{from}: {heard}");
        }
    }

    #[test]
    fn at_the_very_end_it_is_too_late_to_blend() {
        let r = rig();
        let t = tone("webm");
        r.load(1, &t, 11.5, true);
        r.e.send(Cmd::Next(Some((2, t.clone()))));
        r.e.send(Cmd::Blend(2, Blend { out: 8.0, into: 1.0, long: 2.0, turn: 2.0, speed: 1.0, level: 0.0, echo: 0.0 }));
        wait_for("the end", || r.ended() == 1);
        near(r.heard() / 48000.0, 12.5, 0.1);
    }

    #[test]
    fn parts_that_are_not_music_are_jumped_over() {
        let r = rig();
        let t = tone("webm");
        // At the start, in the middle and at the end: 1 to 4 and 6 to 10 are left.
        t.skip(vec![(0.0, 1.0), (4.0, 6.0), (10.0, 12.0)]);
        r.load(1, &t, 0.0, true);
        r.e.send(Cmd::Next(Some((2, t.clone()))));
        wait_for("the end", || r.ended() == 1);
        // Where one is left, the parts on both sides are heard at once for a moment.
        near(r.heard() / 48000.0, 14.0, 0.7);
        assert!(r.started(1) && r.started(2));
        let at = r.positions();
        assert!(at.iter().all(|p| !(0.05..0.95).contains(p) && !(4.6..5.9).contains(p) && *p < 10.4), "{at:?}");
        assert_eq!(r.card.rates.lock().unwrap().len(), 1, "no gap");
    }

    #[test]
    fn a_place_somebody_chose_in_such_a_part_is_heard() {
        let r = rig();
        let t = tone("webm");
        t.skip(vec![(8.0, 12.0)]);
        r.load(1, &t, 9.0, true);
        wait_for("the end", || r.ended() == 1);
        near(r.heard() / 48000.0, 3.0, 0.1);
    }

    #[test]
    fn another_rate_follows_without_a_gap_too() {
        let r = rig();
        r.load(1, &tone("webm"), 10.0, true);
        r.e.send(Cmd::Next(Some((2, tone("m4a")))));
        wait_for("the end", || r.ended() == 1);
        assert!(r.started(2));
        near(r.heard(), 14.0 * 48000.0, 5000.0);
        assert_eq!(*r.card.rates.lock().unwrap(), [48000]);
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
