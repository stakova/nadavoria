//! The player: takes what the queue says through resolver and cache to the engine, prepares what
//! follows, skips what does not play, and reports plays.

use std::{
    collections::HashSet,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, Weak,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use crate::{
    account::Account,
    blend,
    cache::{Cache, TrackFile},
    engine::{Cmd, Engine, Event, OutputFactory, Sound},
    error::{Error, Result},
    formats::Quality,
    innertube::unix_now,
    log,
    model::Track,
    os,
    plays::Plays,
    queue::{Queue, Repeat},
    resolver::{Resolved, Resolver},
    room::say::Wish,
    skips::{self, About, Skips},
    store::SavedState,
};

mod room;
mod score;
pub use room::{Aim, Look, Tell};

/// This many unplayable tracks in a row stop the player.
const MAX_FAILURES: u32 = 3;
/// A live stream heard this long is joined again when it breaks off: its address lasts 6 hours.
const REJOIN_AFTER: f64 = 60.0;
/// Seconds heard after which a track that broke off may be started anew once more.
const AGAIN_AFTER: f64 = 10.0;
/// Seconds of a long play after which it is written down again, so that a crash costs no more.
const WRITE_EVERY: f64 = 300.0;
/// Skips faster than this are one: only the last is looked up.
const SKIP_PAUSE: Duration = Duration::from_millis(250);
/// The sleep timer's fade, at the longest, and how often it goes down a step.
const FADE: Duration = Duration::from_secs(20);
const FADE_STEP: Duration = Duration::from_millis(250);
/// The share of the volume that is left while ducked. The engine squares it, so this is about a third as loud.
const DUCKED: f32 = 0.55;

/// When the music stops by itself.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Sleep {
    #[default]
    Off,
    /// After this long, fading out; in a snapshot, what is left.
    In(Duration),
    EndOfTrack,
}

/// What the window shows.
#[derive(Clone, Default)]
pub struct Snapshot {
    pub track: Option<Track>,
    /// Of the queue's items.
    pub index: Option<usize>,
    pub playing: bool,
    pub buffering: bool,
    pub position_s: f64,
    /// 0 when unknown.
    pub duration_s: f64,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub message: String,
    /// The message is a word in passing.
    pub brief: bool,
    /// The host's name while this is a friend in a room, and whether friends may skip and seek there.
    pub guest: Option<(String, bool)>,
    pub live: bool,
    /// Nothing comes after it.
    pub last: bool,
    /// Another number whenever the queue's items changed.
    pub queue_version: u64,
    pub sleep: Sleep,
}

#[derive(PartialEq)]
enum Stage {
    /// The engine has nothing to play.
    Idle,
    Loading,
    Loaded,
}

/// The track after this one, on its way to the engine.
struct Upcoming {
    generation: u64,
    id: String,
    resolving: bool,
    fetching: bool,
    /// Ends the work on it.
    off: Off,
}

/// Set when it is dropped.
#[derive(Default)]
struct Off(Arc<AtomicBool>);

impl Drop for Off {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

struct Inner {
    /// Without a network: whether a song plays all the same.
    here: Option<Here>,
    queue: Queue,
    queue_version: u64,
    stage: Stage,
    playing: bool,
    live: bool,
    /// Started anew after it broke off, and not yet heard for a while.
    again: bool,
    /// The engine waits for bytes.
    waiting: bool,
    position: f64,
    duration: f64,
    volume: f32,
    /// The sleep timer's share of it: 1 except while it fades out.
    fade: f32,
    ducked: bool,
    /// What the engine was told last.
    told: f32,
    sleep: Sleep,
    /// When `Sleep::In` is over.
    sleep_at: Instant,
    /// Another number for each timer: the thread of an older one ends.
    timer: u64,
    message: String,
    /// The message is a word in passing.
    brief: bool,
    /// Another number whenever the order of what follows was changed.
    orders: u64,
    /// The queue came to its end by itself.
    ended: bool,
    room: Option<room::InRoom>,
    /// The user's own queue, while the one of a room plays.
    aside: Option<SavedState>,
    /// Numbers handed out, and the one that plays.
    numbers: u64,
    generation: u64,
    upcoming: Option<Upcoming>,
    blend: Option<blend::Options>,
    /// Songs that came by themselves, and may change places.
    similar: HashSet<String>,
    /// The song that one of them was chosen to follow.
    chosen: String,
    skip: bool,
    failures: u32,
    /// Seconds of the current play that were heard, seeks left out.
    heard: f64,
    reported: bool,
    /// The play as it is written down on this device.
    play: Listen,
    loaded_at: Option<Instant>,
}

/// One play of a song, from its begin to its end, a new start after it broke off included.
#[derive(Default)]
struct Listen {
    /// The song, once the play counts.
    track: Option<Track>,
    /// Unix seconds of its begin, and the minutes that the clock was ahead of UTC; 0 before that.
    at: u64,
    offset: i32,
    heard: f64,
    /// So much of it is written down.
    told: f64,
}

/// Says which song on YouTube Music a track from elsewhere is.
pub type Finder = Box<dyn Fn(&Track) -> Result<Track> + Send + Sync>;

pub struct Player {
    me: Weak<Player>,
    inner: Mutex<Inner>,
    engine: Engine,
    cache: Arc<Cache>,
    resolver: Arc<Resolver>,
    account: Arc<Account>,
    changed: Box<dyn Fn() + Send + Sync>,
    /// The music behind a recap; and whether the user's own waits for its end.
    score: Mutex<Option<score::Score>>,
    aside: AtomicBool,
    pub finder: OnceLock<Finder>,
    pub skips: OnceLock<Skips>,
    pub plays: OnceLock<Arc<Plays>>,
}

type Here = Box<dyn Fn(&Track) -> bool + Send>;

/// Whether to look up and to fetch the next track, `heard` seconds into one with `left` to go.
fn prepare(heard: f64, left: f64) -> (bool, bool) {
    let resolve = heard >= 1.0;
    (resolve, heard >= 10.0 || resolve && left < 10.0)
}

/// Seconds after which YouTube Music counts a play.
fn counts_after(duration: f64) -> f64 {
    if duration > 0.0 { (duration / 2.0).min(30.0) } else { 30.0 }
}

fn worker(name: &str, f: impl FnOnce() + Send + 'static) {
    let spawned = std::thread::Builder::new().name(name.into()).stack_size(512 * 1024).spawn(f);
    if let Err(e) = spawned {
        log::line(&format!("no thread for {name}: {e}"));
    }
}

impl Player {
    /// `changed` is called on any thread after something in the snapshot changed.
    pub fn new(
        cache: Arc<Cache>,
        resolver: Arc<Resolver>,
        account: Arc<Account>,
        output: OutputFactory,
        saved: SavedState,
        changed: Box<dyn Fn() + Send + Sync>,
    ) -> Arc<Player> {
        Arc::new_cyclic(|me: &Weak<Player>| {
            let to = me.clone();
            let on = move |e| {
                if let Some(p) = to.upgrade() {
                    p.on(e);
                }
            };
            let engine = Engine::spawn(output, Box::new(on));
            let volume = saved.volume.clamp(0.0, 1.0);
            engine.send(Cmd::Volume(volume));
            let duration = saved.queue.current().map_or(0.0, |t| t.duration_s as f64);
            let inner = Inner {
                here: None,
                queue: saved.queue,
                queue_version: 0,
                stage: Stage::Idle,
                playing: false,
                live: false,
                again: false,
                waiting: false,
                position: saved.position_s.max(0.0),
                duration,
                volume,
                fade: 1.0,
                ducked: false,
                told: volume,
                sleep: Sleep::Off,
                sleep_at: Instant::now(),
                timer: 0,
                message: String::new(),
                brief: false,
                orders: 0,
                ended: false,
                room: None,
                aside: None,
                numbers: 0,
                generation: 0,
                upcoming: None,
                blend: None,
                similar: HashSet::new(),
                chosen: String::new(),
                skip: false,
                failures: 0,
                heard: 0.0,
                reported: false,
                play: Listen::default(),
                loaded_at: None,
            };
            Player {
                me: me.clone(),
                inner: Mutex::new(inner),
                engine,
                cache,
                resolver,
                account,
                changed,
                score: Mutex::default(),
                aside: AtomicBool::new(false),
                finder: OnceLock::new(),
                skips: OnceLock::new(),
                plays: OnceLock::new(),
            }
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap()
    }

    /// Without a network, `here` tells which songs play all the same, and the others are passed over.
    /// `None` once there is one again.
    pub fn set_offline(&self, here: Option<Here>) {
        self.lock().here = here;
    }

    /// Whether songs go over into each other, from the next one on.
    pub fn set_blend(&self, on: Option<blend::Options>) {
        let mut i = self.lock();
        if i.blend != on {
            // It is prepared anew.
            i.blend = on;
            i.upcoming = None;
            self.engine.send(Cmd::Next(None));
        }
    }

    /// Whether loud songs are turned down to the loudness of the others.
    pub fn set_even_volume(&self, on: bool) {
        self.engine.send(Cmd::Even(on));
    }

    /// Whether what is not music in a song's video is left out.
    pub fn set_skip(&self, on: bool) {
        let mut i = self.lock();
        if i.skip == on {
            return;
        }
        // The next one is prepared anew, and may be another.
        (i.skip, i.upcoming) = (on, None);
        self.engine.send(Cmd::Next(None));
        let now = i.queue.current().filter(|t| i.stage == Stage::Loaded && !i.live && self.cache.has(&t.video_id));
        if let (Some(now), Some(me)) = (now.cloned(), self.me.upgrade()) {
            worker("skips", move || drop(me.file(&now)));
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let i = self.lock();
        Snapshot {
            track: i.queue.current().cloned(),
            index: i.queue.current_index(),
            playing: i.playing,
            buffering: i.playing && (i.waiting || i.stage == Stage::Loading),
            position_s: i.position,
            duration_s: i.duration,
            volume: i.volume,
            shuffle: i.queue.shuffle,
            repeat: i.queue.repeat,
            message: i.message.clone(),
            brief: i.brief,
            guest: i.guest().map(|g| (g.host.clone(), g.free)),
            live: i.live,
            last: i.queue.peek_next().is_none(),
            queue_version: i.queue_version,
            sleep: match i.sleep {
                Sleep::In(_) => Sleep::In(i.sleep_at.saturating_duration_since(Instant::now())),
                s => s,
            },
        }
    }

    /// Shows a message of someone else's.
    pub fn say(&self, message: &str) {
        let mut i = self.lock();
        (i.message, i.brief) = (message.into(), false);
        drop(i);
        (self.changed)();
    }

    pub fn dismiss(&self) {
        self.say("");
    }

    pub fn queue(&self) -> Vec<Track> {
        self.lock().queue.items().to_vec()
    }

    pub fn saved(&self) -> SavedState {
        let i = self.lock();
        if let Some(own) = &i.aside {
            return SavedState { volume: i.volume, ..own.clone() };
        }
        let position_s = if i.live { 0.0 } else { i.position };
        SavedState { queue: i.queue.clone(), position_s, volume: i.volume }
    }

    /// Does what a user asked for, and tells the window.
    fn act<R>(&self, f: impl FnOnce(&mut Inner) -> R) -> R {
        let mut i = self.lock();
        i.failures = 0;
        i.message.clear();
        i.brief = false;
        let r = f(&mut i);
        drop(i);
        (self.changed)();
        r
    }

    /// Changes the queue. When that takes the current track away, what is current now plays.
    pub fn with_queue<R: Default>(&self, f: impl FnOnce(&mut Queue) -> R) -> R {
        if self.host_only() {
            return R::default();
        }
        self.act(|i| {
            let id = |i: &Inner| i.queue.current().map(|t| t.video_id.clone());
            let next = |i: &Inner| i.queue.peek_next().map(|t| t.video_id.clone());
            let (before, followed) = (id(i), next(i));
            let r = f(&mut i.queue);
            i.queue_version += 1;
            // What somebody puts next stays there.
            if let Some(next) = next(i).filter(|n| Some(n) != followed.as_ref()) {
                i.similar.remove(&next);
            }
            if id(i) != before {
                if i.playing && i.queue.current().is_some() {
                    self.start(i, 0.0);
                } else {
                    self.stop(i);
                    i.live = false;
                    i.position = 0.0;
                    i.duration = i.queue.current().map_or(0.0, |t| t.duration_s as f64);
                }
            }
            self.plan(i);
            r
        })
    }

    pub fn play_all(&self, mut tracks: Vec<Track>, start: usize) {
        if self.lock().guest().is_some() {
            return self.share(tracks.split_off(start.min(tracks.len())));
        }
        self.act(|i| {
            i.queue.set(tracks, start);
            i.queue_version += 1;
            i.similar.clear();
            self.start(i, 0.0);
        });
    }

    /// Puts songs behind `seed`, when that is still the end of the queue: those that are not in it yet.
    /// Nobody asked for it just now, so it leaves messages and failures as they are.
    pub fn follow(&self, seed: &str, tracks: Vec<Track>) {
        let mut i = self.lock();
        if i.guest().is_some() || i.queue.end().is_none_or(|t| t.video_id != seed) {
            return;
        }
        let mut seen: HashSet<String> = i.queue.items().iter().map(|t| t.video_id.clone()).collect();
        let new: Vec<Track> = tracks.into_iter().filter(|t| seen.insert(t.video_id.clone())).collect();
        if new.is_empty() {
            return;
        }
        i.similar.extend(new.iter().map(|t| t.video_id.clone()));
        i.queue.append(new);
        i.queue_version += 1;
        self.plan(&mut i);
        drop(i);
        (self.changed)();
    }

    /// Plays the queue's item `index`.
    pub fn jump(&self, index: usize) {
        let id = self.lock().queue.items().get(index).map(|t| t.video_id.clone());
        if id.is_some_and(|id| self.wish(Wish::Jump(id))) {
            return;
        }
        self.act(|i| {
            if i.queue.jump(index).is_some() {
                self.start(i, 0.0);
            }
        });
    }

    pub fn toggle(&self) {
        if self.quiet_score(None) {
            return;
        }
        let on = self.lock().playing;
        if self.apart(!on) {
            return;
        }
        self.act(|i| if i.playing { self.halt(i) } else { self.resume(i) });
    }

    fn halt(&self, i: &mut Inner) {
        if i.live {
            self.stop(i);
            i.position = 0.0;
        } else {
            i.playing = false;
            self.engine.send(Cmd::Pause);
            // A phone may end the app while it is silent.
            self.write_down(i);
        }
    }

    fn resume(&self, i: &mut Inner) {
        match i.stage {
            Stage::Loaded => {
                i.playing = true;
                self.engine.send(Cmd::Play);
            }
            // It starts once it is there.
            Stage::Loading => i.playing = true,
            Stage::Idle => {
                if i.queue.current().is_some() || i.queue.advance(true).is_some() {
                    self.start(i, i.position);
                }
            }
        }
    }

    /// Nothing when it plays already.
    pub fn play(&self) {
        if self.quiet_score(Some(false)) {
            return;
        }
        let on = self.lock().playing;
        if !on && !self.apart(true) {
            self.act(|i| {
                if !i.playing {
                    self.resume(i);
                }
            });
        }
    }

    /// Nothing when it does not play.
    pub fn pause(&self) {
        if self.quiet_score(Some(true)) {
            return;
        }
        let on = self.lock().playing;
        if on && !self.apart(false) {
            self.act(|i| {
                if i.playing {
                    self.halt(i);
                }
            });
        }
    }

    /// Stops the music after a while, or takes that back.
    pub fn set_sleep(&self, s: Sleep) {
        let mut i = self.lock();
        i.sleep = if s == Sleep::EndOfTrack && i.live { Sleep::Off } else { s };
        i.timer += 1;
        i.fade = 1.0;
        self.tune(&mut i);
        // The end of the song has nothing behind it; anything else does again.
        self.plan(&mut i);
        if let Sleep::In(d) = i.sleep {
            i.sleep_at = Instant::now() + d;
            let (me, timer, end) = (self.me.clone(), i.timer, i.sleep_at);
            worker("sleep", move || Self::count_down(me, timer, end, FADE.min(d / 2)));
        }
        drop(i);
        (self.changed)();
    }

    /// The thread of one `Sleep::In`: tells of each minute, fades out, pauses.
    fn count_down(me: Weak<Player>, timer: u64, end: Instant, fade: Duration) {
        const MINUTE: Duration = Duration::from_secs(60);
        let minutes = |left: Duration| left.as_millis().div_ceil(MINUTE.as_millis()) as u32;
        let mut shown = minutes(end.saturating_duration_since(Instant::now()));
        loop {
            let Some(p) = me.upgrade() else { return };
            let mut i = p.lock();
            if i.timer != timer {
                return;
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                p.end_score();
                if i.playing {
                    p.halt(&mut i);
                }
                i.leave_room();
                (i.sleep, i.fade) = (Sleep::Off, 1.0);
                p.tune(&mut i);
                drop(i);
                return (p.changed)();
            }
            if left < fade {
                i.fade = left.as_secs_f32() / fade.as_secs_f32();
                p.tune(&mut i);
            }
            drop(i);
            if minutes(left) != shown {
                shown = minutes(left);
                (p.changed)();
            }
            // Not held over the nap: the player may go.
            drop(p);
            let nap = if left > fade { (left - fade).min(left - MINUTE * (shown - 1)) } else { FADE_STEP.min(left) };
            std::thread::sleep(nap);
        }
    }

    /// Quieter for a while, as when a voice gives directions; the volume stays as it is set.
    pub fn duck(&self, on: bool) {
        let mut i = self.lock();
        i.ducked = on;
        self.tune(&mut i);
    }

    /// Tells the engine how loud to be, when that changed.
    fn tune(&self, i: &mut Inner) {
        let v = i.volume * i.fade * if i.ducked { DUCKED } else { 1.0 };
        if v != i.told {
            i.told = v;
            self.engine.send(Cmd::Volume(v));
        }
    }

    pub fn next(&self) {
        if self.wish(Wish::Next) || self.behind().is_some() {
            return;
        }
        self.act(|i| {
            if i.queue.advance(true).is_some() {
                self.start(i, 0.0);
            }
        });
    }

    pub fn previous(&self) {
        if self.wish(Wish::Previous) || self.behind().is_some() {
            return;
        }
        let i = self.lock();
        let begins_again = i.position > 3.0 && !i.live;
        drop(i);
        if begins_again {
            return self.seek(0.0);
        }
        self.act(|i| {
            if i.queue.back().is_some() {
                self.start(i, 0.0);
            }
        });
    }

    pub fn seek(&self, s: f64) {
        if self.wish(Wish::Seek(s.max(0.0))) {
            return;
        }
        self.act(|i| {
            if i.live {
                return;
            }
            let end = if i.duration > 0.0 { i.duration } else { f64::MAX };
            i.position = s.clamp(0.0, end);
            if i.stage == Stage::Loaded {
                let at = Duration::try_from_secs_f64(i.position).unwrap_or_default();
                self.engine.send(Cmd::Seek(at));
            }
        });
    }

    pub fn set_equalizer(&self, eq: crate::equalizer::Equalizer) {
        self.engine.send(Cmd::Equalizer(eq.active()));
    }

    pub fn set_volume(&self, v: f32) {
        self.act(|i| {
            i.volume = v.clamp(0.0, 1.0);
            self.tune(i);
        });
    }

    pub fn set_shuffle(&self, on: bool) {
        let mut seed = [0; 8];
        let _ = getrandom::fill(&mut seed);
        self.reorder(|q| q.set_shuffle(on, u64::from_le_bytes(seed)));
    }

    pub fn set_repeat(&self, r: Repeat) {
        self.reorder(|q| q.repeat = r);
    }

    /// Changes what follows, and neither the tracks nor the current one.
    fn reorder(&self, f: impl FnOnce(&mut Queue)) {
        if self.host_only() {
            return;
        }
        self.act(|i| {
            i.orders += 1;
            f(&mut i.queue);
            self.plan(i);
        });
    }

    /// Writes down how long this play was heard so far, once it counts.
    fn write_down(&self, i: &mut Inner) {
        let p = &mut i.play;
        let (Some(plays), Some(t)) = (self.plays.get(), &p.track) else { return };
        if p.heard - p.told < 1.0 {
            return;
        }
        p.told = p.heard;
        let (plays, t, at, offset, heard) = (plays.clone(), t.clone(), p.at, p.offset, p.heard);
        worker("plays", move || plays.add(&t, at, offset, heard));
    }

    /// The same before the app ends: it is written when this returns.
    pub fn write_down_now(&self) {
        let p = std::mem::take(&mut self.lock().play);
        if let (Some(plays), Some(t)) = (self.plays.get(), &p.track) {
            plays.add(t, p.at, p.offset, p.heard);
        }
    }

    fn stop(&self, i: &mut Inner) {
        self.engine.send(Cmd::Stop);
        self.write_down(i);
        i.play = Listen::default();
        i.stage = Stage::Idle;
        (i.playing, i.waiting, i.upcoming) = (false, false, None);
        i.generation = 0;
    }

    fn number(i: &mut Inner) -> u64 {
        i.numbers += 1;
        i.numbers
    }

    /// Without a network, goes on to the first song from the current one that plays without one, so that
    /// none is asked for in vain. `Some(true)` when it went on; `None` when there is no such song, and
    /// the queue stays where it is.
    fn reach(&self, i: &mut Inner) -> Option<bool> {
        // A friend plays what the room plays, or nothing.
        let here = i.here.as_ref().filter(|_| i.guest().is_none());
        let (Some(here), Some(current)) = (here, i.queue.current()) else { return Some(false) };
        if here(current) {
            return Some(false);
        }
        let title = current.title.clone();
        let mut q = i.queue.clone();
        if !(1..q.items().len()).any(|_| q.advance(true).is_some() && q.current().is_some_and(here)) {
            i.message = format!("“{title}” is not on this device, and there is no network.");
            return None;
        }
        i.queue = q;
        i.message = format!("Skipped “{title}”: it is not on this device.");
        // The word stays once the next one sounds.
        i.failures = i.failures.max(1);
        Some(true)
    }

    /// Plays the queue's current track from `at`.
    fn start(&self, i: &mut Inner, mut at: f64) {
        self.end_score();
        self.stop(i);
        match self.reach(i) {
            Some(true) => at = 0.0,
            Some(false) => {}
            None => return,
        }
        let Some(track) = i.queue.current().cloned() else { return };
        let generation = Self::number(i);
        i.generation = generation;
        (i.stage, i.playing) = (Stage::Loading, true);
        (i.live, i.again, i.ended) = (false, false, false);
        (i.position, i.duration, i.heard, i.reported) = (at, track.duration_s as f64, 0.0, false);
        let hurried = i.loaded_at.replace(Instant::now()).is_some_and(|t| t.elapsed() < SKIP_PAUSE);
        let Some(me) = self.me.upgrade() else { return };
        worker("load", move || {
            if hurried {
                std::thread::sleep(SKIP_PAUSE);
            }
            if me.lock().generation != generation {
                return;
            }
            let sound = me.found(&track).and_then(|t| me.sound(&t));
            let mut i = me.lock();
            if i.generation != generation {
                return;
            }
            match sound {
                Ok(sound) => {
                    i.stage = Stage::Loaded;
                    i.live = matches!(sound, Sound::Live(_));
                    if i.live {
                        (i.position, i.duration) = (0.0, 0.0);
                        if i.sleep == Sleep::EndOfTrack {
                            i.sleep = Sleep::Off;
                        }
                    }
                    if let Some(aim) = i.aim() {
                        i.position = aim.at();
                    }
                    let at = Duration::try_from_secs_f64(i.position).unwrap_or_default();
                    me.engine.send(Cmd::Load { generation, track: sound, at, play: i.playing });
                }
                Err(e) => me.failed(&mut i, &e.to_string(), matches!(e, Error::Unplayable(_))),
            }
            drop(i);
            (me.changed)();
        });
    }

    /// The track as YouTube Music has it; from then on the queue holds that one.
    fn found(&self, t: &Track) -> Result<Track> {
        if self.lock().guest().is_some() {
            // Which song it is, the host's app has decided, or will.
            return if t.unmatched() { Err(Error::Cancelled) } else { Ok(t.clone()) };
        }
        let found = if t.unmatched() {
            let find = self.finder.get().ok_or(Error::Unplayable("it is not from YouTube Music".into()))?;
            find(t)?
        } else {
            // A download is there because somebody wants that one, and without a network there is no other.
            let stays = self.lock().here.is_some() || self.cache.is_pinned(&t.video_id);
            match self.about(t).song.filter(|_| !stays) {
                Some(song) => song,
                None => return Ok(t.clone()),
            }
        };
        let mut i = self.lock();
        i.queue.replace(&t.video_id, &found);
        if i.similar.contains(&t.video_id) {
            i.similar.insert(found.video_id.clone());
        }
        i.queue_version += 1;
        // It is still the same song that is being prepared.
        if let Some(u) = i.upcoming.as_mut().filter(|u| u.id == t.video_id) {
            u.id = found.video_id.clone();
        }
        drop(i);
        (self.changed)();
        Ok(found)
    }

    /// What knows about music videos, unless somebody wants them as they are.
    pub fn skips(&self) -> Option<&Skips> {
        self.skips.get().filter(|_| self.lock().skip)
    }

    fn about(&self, t: &Track) -> About {
        self.skips().map_or_else(About::default, |s| s.about(t))
    }

    /// The track's file, which knows what to leave out of it.
    fn file(&self, t: &Track) -> Result<Arc<TrackFile>> {
        let file = self.cache.track(t, &self.resolver)?;
        let theirs = self.lock().cuts_of_room(&t.video_id);
        file.skip(theirs.unwrap_or_else(|| {
            let cuts = skips::parts(&self.about(t).marks, file.duration_ms() as f64 / 1e3);
            self.lock().tell(|| Tell::Cuts(t.video_id.clone(), cuts.clone()));
            cuts
        }));
        Ok(file)
    }

    fn sound(&self, track: &Track) -> Result<Sound> {
        if !self.cache.has(&track.video_id)
            && let Resolved::Live { manifest } = self.resolver.resolve(&track.video_id)?
        {
            return Ok(Sound::Live(Arc::new(self.resolver.live(&manifest)?)));
        }
        self.file(track).map(Sound::File)
    }

    /// The current track does not play. One that never will is skipped; for the others the user
    /// may try again, so that a lost network does not run through the queue.
    fn failed(&self, i: &mut Inner, why: &str, for_good: bool) {
        log::line(&format!("not played: {why}"));
        self.stop(i);
        if for_good && i.bar() {
            return;
        }
        if !for_good {
            i.message = why.into();
            return;
        }
        let title = i.queue.current().map(|t| t.title.clone()).unwrap_or_default();
        i.message = format!("Skipped “{title}”: {why}");
        i.failures += 1;
        if i.failures < MAX_FAILURES && i.queue.advance(true).is_some() {
            self.start(i, 0.0);
        } else {
            i.position = 0.0;
        }
    }

    /// Listens to the first of the similar songs that follow, and puts the one next that goes best with the end of
    /// `before`, which stays in `end`.
    fn smoothest(
        &self,
        before: &Track,
        options: blend::Options,
        generation: u64,
        off: &Arc<AtomicBool>,
        end: &mut Option<blend::End>,
    ) -> Option<(Track, Arc<TrackFile>, Option<blend::Blend>)> {
        /// YouTube refuses who asks for many songs in a short time, and then nothing plays.
        const TRIED: usize = 3;
        /// Seconds of `before` that must be left, so that the next song is ready in any case.
        const TIME: f64 = 60.0;
        /// One that fits this well is taken at once.
        const FINE: f32 = 0.85;
        if options.fixed || self.resolver.quality() == Quality::DataSaver {
            return None;
        }
        let songs = {
            let mut i = self.lock();
            let free = i.room.is_none() && i.here.is_none() && i.queue.repeat == Repeat::Off;
            if !free || i.chosen == before.video_id {
                return None;
            }
            i.chosen = before.video_id.clone();
            let ahead = i.queue.ahead(TRIED + 1).into_iter().skip(1);
            ahead.take_while(|t| i.similar.contains(&t.video_id)).collect::<Vec<_>>()
        };
        if songs.len() < 2 {
            return None;
        }
        *end = self.file(before).and_then(|f| blend::end(&f, off)).ok()?;
        let end = end.as_ref().filter(|e| e.steady())?;
        let mut best: Option<(f32, Track, Arc<TrackFile>, Option<blend::Blend>)> = None;
        for song in songs {
            let i = self.lock();
            let late = i.duration - i.position < TIME;
            drop(i);
            if late {
                break;
            }
            if !options.allows(before, &song) {
                continue;
            }
            let heard = self.found(&song).and_then(|t| {
                let file = self.file(&t)?;
                Ok((blend::start(&file, off)?, t, file))
            });
            let (start, song, file) = match heard {
                Ok((Some(start), song, file)) => (start, song, file),
                Ok((None, ..)) => continue,
                Err(Error::Cancelled) => return None,
                Err(e) => {
                    log::line(&format!("{}: not listened to: {e}", song.video_id));
                    break;
                }
            };
            let Some(fits) = end.fits(&start) else { continue };
            log::line(&format!("{}: fits {:.0} %", song.video_id, fits * 100.0));
            if best.as_ref().is_none_or(|b| fits > b.0) {
                best = Some((fits, song, file, end.over_to(&start, options)));
            }
            if fits >= FINE {
                break;
            }
        }
        let (_, song, file, how) = best.filter(|_| !off.load(Relaxed))?;
        let mut i = self.lock();
        let place = i.queue.find(&song.video_id)?;
        let first = i.queue.peek_next().is_some_and(|t| t.video_id == song.video_id);
        let u = i.upcoming.as_mut().filter(|u| u.generation == generation)?;
        u.id = song.video_id.clone();
        if !first {
            i.queue.remove(place);
            i.queue.play_next(song.clone());
            i.queue_version += 1;
        }
        drop(i);
        (self.changed)();
        Some((song, file, how))
    }

    /// Prepares the track that follows, as far as it is time for it.
    fn plan(&self, i: &mut Inner) {
        let next = i.queue.peek_next().filter(|_| i.sleep != Sleep::EndOfTrack).cloned();
        if let Some(u) = &i.upcoming
            && next.as_ref().is_none_or(|n| n.video_id != u.id)
        {
            self.engine.send(Cmd::Next(None));
            i.upcoming = None;
        }
        let Some(next) = next.filter(|_| i.stage == Stage::Loaded) else { return };
        let left = if i.duration > 0.0 { i.duration - i.position } else { f64::MAX };
        let (resolve, fetch) = prepare(i.heard, left);
        if i.upcoming.is_none() {
            let generation = Self::number(i);
            let id = next.video_id.clone();
            i.upcoming = Some(Upcoming { generation, id, resolving: false, fetching: false, off: Off::default() });
        }
        let guest = i.guest().is_some();
        let before = i
            .blend
            .filter(|_| {
                fetch
                    && !guest
                    && !i.live
                    && i.queue.repeat != Repeat::One
                    && i.upcoming.as_ref().is_some_and(|u| !u.fetching)
            })
            .and_then(|options| i.queue.current().filter(|t| options.allows(t, &next)).cloned().map(|t| (t, options)));
        let (Some(u), Some(me)) = (&mut i.upcoming, self.me.upgrade()) else { return };
        let (generation, off) = (u.generation, u.off.0.clone());
        if fetch && !u.fetching {
            u.fetching = true;
            worker("next", move || {
                // Its file is kept until it is asked for again.
                let mut end = None;
                let better =
                    before.as_ref().and_then(|(b, options)| me.smoothest(b, *options, generation, &off, &mut end));
                let next = better.as_ref().map_or(next, |b| b.0.clone());
                match me.found(&next).and_then(|t| me.file(&t)) {
                    Ok(file) => {
                        let waits = |i: &Inner| i.upcoming.as_ref().is_some_and(|u| u.generation == generation);
                        let i = me.lock();
                        if waits(&i) {
                            me.engine.send(Cmd::Next(Some((generation, file.clone()))));
                            if let Some(how) = i.blend_of_room(&next.video_id) {
                                me.engine.send(Cmd::Blend(generation, how));
                            }
                        }
                        drop(i);
                        let Some((before, options)) = before.filter(|_| !off.load(Relaxed)) else { return };
                        // Without one, the songs follow each other without a gap.
                        let how = match better.and_then(|b| b.2) {
                            Some(how) => Ok(Some(how)),
                            None => me.file(&before).and_then(|b| blend::between(&b, &file, &off, options, end)),
                        };
                        let i = me.lock();
                        match how {
                            _ if !waits(&i) => {}
                            Ok(Some(how)) => {
                                me.engine.send(Cmd::Blend(generation, how));
                                let id = i.upcoming.as_ref().map(|u| u.id.clone()).unwrap_or_default();
                                i.tell(|| Tell::Over(id, how));
                            }
                            Ok(None) => {}
                            Err(e) => log::line(&format!("not blended: {e}")),
                        }
                    }
                    // It is tried again, and reported, when its turn comes.
                    Err(e) => log::line(&format!("next track not ready: {e}")),
                }
            });
        } else if resolve && !u.resolving && !u.fetching {
            u.resolving = true;
            worker("next", move || {
                // One that fails is reported when its turn comes.
                if let Ok(next) = me.found(&next)
                    && !me.cache.has(&next.video_id)
                {
                    let _ = me.resolver.resolve(&next.video_id);
                }
            });
        }
    }

    /// Whether an event of `generation` is about what plays. The engine may have gone on to the track
    /// prepared for it; when that is no longer the one that follows, the right one is started.
    fn current(&self, i: &mut Inner, generation: u64) -> bool {
        // Numbers rise, so a smaller one is of a play that is over.
        if generation <= i.generation || i.stage != Stage::Loaded {
            return generation == i.generation;
        }
        // The engine had gone on already when the end of the song was chosen.
        if i.sleep == Sleep::EndOfTrack {
            self.song_over(i);
            (self.changed)();
            return false;
        }
        let prepared = i.upcoming.take().filter(|u| u.generation == generation);
        if i.queue.advance(false).is_none() {
            self.stop(i);
            return false;
        }
        if prepared.is_none_or(|u| i.queue.current().is_none_or(|t| t.video_id != u.id)) {
            self.start(i, 0.0);
            return false;
        }
        i.generation = generation;
        self.write_down(i);
        i.play = Listen::default();
        (i.position, i.heard, i.reported, i.again) = (0.0, 0.0, false, false);
        i.duration = i.queue.current().map_or(0.0, |t| t.duration_s as f64);
        true
    }

    /// On to the next track, when there is one; a sleep timer that waited for this stops there.
    fn song_over(&self, i: &mut Inner) {
        let more = i.queue.advance(false).is_some();
        if more && i.sleep != Sleep::EndOfTrack {
            return self.start(i, 0.0);
        }
        if i.sleep == Sleep::EndOfTrack {
            i.leave_room();
        }
        i.ended = !more;
        i.sleep = Sleep::Off;
        self.stop(i);
        i.position = 0.0;
        i.duration = i.queue.current().map_or(0.0, |t| t.duration_s as f64);
    }

    fn on(&self, e: Event) {
        let mut i = self.lock();
        match e {
            Event::Started { generation, duration } => {
                if !self.current(&mut i, generation) {
                    return;
                }
                if !duration.is_zero() {
                    i.duration = duration.as_secs_f64();
                }
                if i.failures == 0 {
                    i.message.clear();
                }
                i.failures = 0;
            }
            Event::Position { generation, at } => {
                if generation != i.generation {
                    return;
                }
                let at = at.as_secs_f64();
                let step = at - i.position;
                // Reports come 4 times a second; a longer step is a seek.
                if (0.0..6.0).contains(&step) {
                    i.heard += step;
                    self.listen(&mut i, step);
                }
                i.position = at;
                i.again &= i.heard < AGAIN_AFTER;
                if !i.reported && i.heard >= counts_after(i.duration) {
                    i.reported = true;
                    self.report(&i);
                }
                self.plan(&mut i);
            }
            Event::Heard { generation, at, when } => {
                if let Some(index) = i.queue.current_index().filter(|_| generation == i.generation) {
                    i.tell(|| Tell::Heard { generation, index, at, when });
                }
                return;
            }
            Event::Buffering(on) => i.waiting = on,
            Event::Ended { generation } => {
                if generation != i.generation {
                    return;
                }
                self.song_over(&mut i);
            }
            Event::Failed { generation, why, for_good } => {
                if !self.current(&mut i, generation) {
                    return;
                }
                if i.live && i.heard > REJOIN_AFTER {
                    log::line(&format!("live stream joined again: {why}"));
                    self.start(&mut i, 0.0);
                } else if !i.live && !for_good && !i.again {
                    // The network may be back since the download gave up.
                    log::line(&format!("started anew: {why}"));
                    let (at, reported) = (i.position, i.reported);
                    let play = std::mem::take(&mut i.play);
                    self.start(&mut i, at);
                    (i.again, i.reported, i.play) = (true, reported, play);
                } else {
                    self.failed(&mut i, &why, for_good);
                }
            }
        }
        drop(i);
        (self.changed)();
    }

    /// Goes on with the play that is written down on this device, by so many seconds.
    fn listen(&self, i: &mut Inner, step: f64) {
        // A live stream is no song, and never ends.
        if i.live {
            return;
        }
        if i.play.at == 0 {
            (i.play.at, i.play.offset) = (unix_now(), os::utc_offset());
        }
        i.play.heard += step;
        if i.play.track.is_none() && i.play.heard >= counts_after(i.duration) {
            i.play.track = i.queue.current().cloned();
            self.write_down(i);
        } else if i.play.heard - i.play.told >= WRITE_EVERY {
            self.write_down(i);
        }
    }

    /// Adds the current track to the account's history.
    fn report(&self, i: &Inner) {
        let Some(id) = i.queue.current().map(|t| t.video_id.clone()) else { return };
        let account = self.account.clone();
        worker("history", move || {
            if account.signed_in()
                && let Err(e) = account.report_play(&id)
            {
                log::line(&format!("{id}: play not reported: {e}"));
            }
        });
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{
        engine::fake::{Card, output_at},
        formats::Quality,
        innertube::InnerTube,
        net::{Http, Origins},
        testserver::{Req, Resp, TestServer, fixture, playable, wait_for, youtube},
    };
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

    pub struct Rig {
        pub p: Arc<Player>,
        s: TestServer,
        pub card: Arc<Card>,
        changes: Arc<AtomicUsize>,
        _d: tempfile::TempDir,
    }
    impl Rig {
        fn asked(&self, id: &str) -> usize {
            let r = self.s.requests("/youtubei/v1/player");
            r.iter().filter(|r| r.json()["videoId"] == id && !web(r)).count()
        }
        fn chunks(&self, id: &str) -> usize {
            let r = self.s.requests(&format!("/videoplayback?id={id}"));
            r.iter().filter(|r| r.range().is_some_and(|(a, b)| b > a)).count()
        }
        pub fn now(&self) -> String {
            self.p.snapshot().track.map(|t| t.video_id).unwrap_or_default()
        }
        pub fn playing(&self, id: &str) -> bool {
            let s = self.p.snapshot();
            s.playing && !s.buffering && s.position_s > 0.0 && self.now() == id
        }
        fn heard(&self) -> f64 {
            self.card.heard.lock().unwrap().len() as f64 / 96000.0
        }
    }
    fn web(r: &Req) -> bool {
        r.json()["context"]["client"]["clientName"] == "WEB_REMIX"
    }
    fn rig(saved: SavedState, signed: bool, hook: impl Fn(&Req) -> Option<Resp> + Send + Sync + 'static) -> Rig {
        rig_at(20.0, saved, signed, hook)
    }
    /// One whose sound card plays this many times too fast.
    pub fn rig_at(
        speed: f64,
        saved: SavedState,
        signed: bool,
        hook: impl Fn(&Req) -> Option<Resp> + Send + Sync + 'static,
    ) -> Rig {
        rig_with("tone.webm", speed, saved, signed, hook)
    }
    /// One where every song is this file.
    pub fn rig_of(file: &'static str, seconds: u32, saved: SavedState) -> Rig {
        let size = std::fs::metadata(format!("{}/TESTDATA/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap().len();
        rig_with(file, 1.0, saved, false, move |r| {
            (r.path.contains("/youtubei/v1/player") && !web(r)).then(|| {
                let mut v = playable(r, size as usize, 251);
                v["streamingData"]["adaptiveFormats"][0]["approxDurationMs"] = format!("{seconds}000").into();
                Resp::json(&v)
            })
        })
    }
    fn rig_with(
        file: &str,
        speed: f64,
        saved: SavedState,
        signed: bool,
        hook: impl Fn(&Req) -> Option<Resp> + Send + Sync + 'static,
    ) -> Rig {
        let tone = std::fs::read(format!("{}/TESTDATA/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let s = youtube(tone, move |r| {
            if r.path.contains("/api/stats") {
                return Some(Resp::new(204, ""));
            }
            if r.path.contains("/youtubei/v1/player") && web(r) {
                let url = format!("http://{}/api/stats/playback?docid={}", r.headers["host"], r.json()["videoId"]);
                return Some(Resp::json(
                    &serde_json::json!({"playbackTracking": {"videostatsPlaybackUrl": {"baseUrl": url.replace('"', "")}}}),
                ));
            }
            hook(r)
        });
        let yt = Arc::new(InnerTube::new(Http::new(None).unwrap(), Origins::all(&s.base)));
        let d = tempfile::tempdir().unwrap();
        if signed {
            std::fs::write(d.path().join("session.json"), r#"{"cookies":{"SAPISID":"x"}}"#).unwrap();
        }
        let account = Arc::new(Account::open(yt.clone(), d.path().join("session.json"), d.path().into()));
        let cache = Cache::open(&d.path().join("cache"), 1 << 40).unwrap();
        let (card, changes) = (Arc::new(Card::default()), Arc::new(AtomicUsize::new(0)));
        let c = changes.clone();
        let resolver = Arc::new(Resolver::new(yt, Quality::Best));
        let changed = Box::new(move || {
            c.fetch_add(1, Relaxed);
        });
        let p = Player::new(cache, resolver, account, output_at(card.clone(), speed), saved, changed);
        Rig { p, s, card, changes, _d: d }
    }
    fn t(c: char) -> Track {
        Track { video_id: c.to_string().repeat(11), title: format!("title {c}"), duration_s: 12, ..Track::default() }
    }
    pub fn many(s: &str) -> Vec<Track> {
        s.chars().map(t).collect()
    }
    fn unplayable(bad: &'static str) -> impl Fn(&Req) -> Option<Resp> + Send + Sync {
        move |r| {
            let id = r.json()["videoId"].as_str().unwrap_or("").to_string();
            let hit = r.path.contains("/player") && !id.is_empty() && bad.contains(&id[..1]);
            hit.then(|| Resp::json(&fixture("visionos-player-error", "")))
        }
    }
    const A: &str = "aaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbb";
    const C: &str = "ccccccccccc";

    #[test]
    fn plays_tracks_in_order_without_a_gap() {
        // Slower than the others: a busy computer has to have the next song in time.
        let r = rig_at(6.0, SavedState::default(), false, |_| None);
        r.p.play_all(many("abc"), 0);
        wait_for("the first", || r.playing(A));
        wait_for("the second", || r.playing(B));
        wait_for("the third", || r.playing(C));
        wait_for("the end", || !r.p.snapshot().playing);
        assert!((r.heard() - 36.0).abs() < 0.2, "{}", r.heard());
        // One output for all three: nothing was stopped and started in between.
        assert_eq!(r.card.rates.lock().unwrap().len(), 1);
        assert_eq!((r.now().as_str(), r.p.snapshot().position_s), (C, 0.0));
        assert!(r.changes.load(Relaxed) > 5);
        r.p.toggle();
        wait_for("the last again", || r.playing(C));
    }

    fn theirs(c: char) -> Track {
        let uri = format!("spotify:track:{c}");
        Track { video_id: uri.clone(), spotify: uri, ..t(c) }
    }

    /// Finds all but `x`, and counts how often it was asked.
    fn finds(r: &Rig) -> Arc<AtomicUsize> {
        let asked = Arc::new(AtomicUsize::new(0));
        let n = asked.clone();
        let find = move |t: &Track| {
            n.fetch_add(1, Relaxed);
            match t.spotify.chars().last() {
                Some('x') => Err(Error::Unplayable("not there".into())),
                c => Ok(Track { video_id: c.unwrap().to_string().repeat(11), ..t.clone() }),
            }
        };
        let _ = r.p.finder.set(Box::new(find));
        asked
    }

    #[test]
    fn songs_from_elsewhere_are_found_when_their_turn_comes() {
        // Slower than the others: a busy computer has to have the next song in time.
        let r = rig_at(6.0, SavedState::default(), false, |_| None);
        let asked = finds(&r);
        r.p.play_all("abc".chars().map(theirs).collect(), 0);
        wait_for("the first", || r.playing(A));
        let now = r.p.snapshot().track.unwrap();
        assert_eq!((&*now.title, &*now.spotify), ("title a", "spotify:track:a"));
        assert!(r.p.queue()[2].unmatched(), "nobody hears that one yet");
        wait_for("the end", || r.now() == C && !r.p.snapshot().playing);
        assert!((r.heard() - 36.0).abs() < 0.2, "{}", r.heard());
        assert_eq!(r.card.rates.lock().unwrap().len(), 1, "no gap");
        r.p.jump(0);
        wait_for("the first again", || r.playing(A));
        assert_eq!(asked.load(Relaxed), 3);
    }

    /// `v` is a video with 2 s before the music and 3 s after it, `u` one that nobody marked.
    fn marked() -> Rig {
        // Slower than the others: a busy computer has to have the next song in time.
        let r = rig_at(4.0, SavedState::default(), false, |r| {
            let part = |a, b| {
                let p = [a, b];
                serde_json::json!({"category": "music_offtopic", "actionType": "skip", "segment": p, "videoDuration": 12})
            };
            r.path.contains("/api/skipSegments").then(|| {
                Resp::json(&serde_json::json!([{"videoID": "v".repeat(11), "segments": [part(0, 2), part(9, 12)]}]))
            })
        });
        let yt = Arc::new(InnerTube::new(Http::new(None).unwrap(), Origins::all(&r.s.base)));
        let song = |_: &str| Ok(vec![Track { duration_s: 100, title: "title u".into(), artist: "X".into(), ..t('a') }]);
        let _ = r.p.skips.set(Skips::open(yt, r._d.path().join("skips.json"), Box::new(song)));
        r.p.set_skip(true);
        r
    }
    fn video(c: char) -> Track {
        Track { thumb: "https://i.ytimg.com/vi/x/hqdefault.jpg".into(), artist: "X".into(), duration_s: 0, ..t(c) }
    }

    #[test]
    fn what_is_not_music_is_left_out() {
        let r = marked();
        r.p.play_all(vec![video('v'), t('b'), video('v')], 0);
        wait_for("the end", || r.p.snapshot().index == Some(2) && !r.p.snapshot().playing);
        assert!((r.heard() - 26.6).abs() < 0.3, "{}", r.heard());
        assert_eq!(r.card.rates.lock().unwrap().len(), 1, "no gap");
    }

    #[test]
    fn the_song_plays_for_a_video_that_nobody_marked() {
        let r = marked();
        r.p.play_all(vec![video('u'), video('v'), video('u')], 0);
        wait_for("the song", || r.playing(A));
        wait_for("the end", || r.p.snapshot().index == Some(2) && !r.p.snapshot().playing);
        assert_eq!((r.now().as_str(), r.asked("uuuuuuuuuuu")), (A, 0));
        r.p.set_skip(false);
        r.p.play_all(vec![video('u')], 0);
        wait_for("the video", || r.playing("uuuuuuuuuuu"));
    }

    #[test]
    fn a_song_that_is_nowhere_is_skipped() {
        let r = rig(SavedState::default(), false, |_| None);
        finds(&r);
        r.p.play_all("xb".chars().map(theirs).collect(), 0);
        wait_for("the second", || r.playing(B));
        assert_eq!(r.p.snapshot().message, "Skipped “title x”: not there");
    }

    #[test]
    fn when_the_next_track_is_looked_up_and_fetched() {
        assert_eq!(prepare(0.5, 200.0), (false, false));
        assert_eq!(prepare(1.0, 200.0), (true, false));
        assert_eq!(prepare(10.0, 200.0), (true, true));
        assert_eq!(prepare(1.0, 9.0), (true, true));
        assert_eq!(prepare(0.0, 5.0), (false, false));
    }

    #[test]
    fn changing_the_queue_changes_what_follows() {
        let r = rig(SavedState::default(), false, |_| None);
        r.p.play_all(many("ab"), 0);
        wait_for("sound", || r.playing(A));
        // The card is 20 times too fast: it stands still until the bytes are there, or A would end first.
        r.card.paused.store(true, Relaxed);
        r.p.lock().heard = 10.0;
        r.p.reorder(|_| ());
        wait_for("the next's bytes", || r.chunks(B) > 0);
        r.p.with_queue(|q| q.play_next(t('c')));
        wait_for("the new next's bytes", || r.p.cache.has(C));
        r.card.paused.store(false, Relaxed);
        wait_for("the new next", || r.playing(C));
        assert_eq!(r.card.rates.lock().unwrap().len(), 1);
        wait_for("then the other", || r.playing(B));
    }

    #[test]
    fn removing_the_current_track_plays_the_one_after() {
        let r = rig(SavedState::default(), false, |_| None);
        r.p.play_all(many("ab"), 0);
        wait_for("sound", || r.playing(A));
        r.p.with_queue(|q| q.remove(0));
        wait_for("the other", || r.playing(B));
        r.p.with_queue(|q| q.clear());
        let s = r.p.snapshot();
        assert!(!s.playing && s.track.is_none());
    }

    #[test]
    fn skips_an_unplayable_track_and_says_why() {
        let r = rig(SavedState::default(), false, unplayable("b"));
        r.p.play_all(many("abc"), 0);
        wait_for("the third", || r.playing(C));
        let m = r.p.snapshot().message;
        assert!(m.contains("This video is unavailable") && m.contains("title b"), "{m}");
    }

    #[test]
    fn three_failures_in_a_row_stop() {
        let r = rig(SavedState::default(), false, unplayable("abcdefghij"));
        r.p.play_all(many("abcdefghij"), 0);
        wait_for("it to stop", || !r.p.snapshot().playing);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(r.now(), C);
        assert_eq!(r.asked("ddddddddddd"), 0);
        assert!(r.p.snapshot().message.contains("unavailable"));
    }

    #[test]
    fn offline_the_songs_that_are_not_here_are_passed_over_with_a_word() {
        let r = rig(SavedState::default(), false, |_| None);
        r.p.set_offline(Some(Box::new(|t| t.video_id == C)));
        r.p.play_all(many("abcd"), 0);
        wait_for("the one that is here", || r.playing(C));
        let m = r.p.snapshot().message;
        assert!(m.contains("title a") && m.contains("not on this device"), "{m}");
        assert_eq!((r.asked(A), r.asked("bbbbbbbbbbb")), (0, 0));
    }

    #[test]
    fn offline_with_nothing_here_it_stays_where_it_is() {
        let r = rig(SavedState::default(), false, |_| None);
        r.p.set_offline(Some(Box::new(|_| false)));
        r.p.set_repeat(Repeat::All);
        r.p.play_all(many("ab"), 0);
        let s = r.p.snapshot();
        assert!(!s.playing && s.index == Some(0) && s.message.contains("title a"), "{}", s.message);
        assert_eq!(r.asked(A), 0);
    }

    #[test]
    fn no_network_does_not_skip() {
        let down = Arc::new(AtomicBool::new(true));
        let d = down.clone();
        let r = rig(SavedState::default(), false, move |_| d.load(Relaxed).then(Resp::hang_up));
        r.p.play_all(many("ab"), 0);
        assert!(r.p.snapshot().buffering);
        wait_for("it to give up", || !r.p.snapshot().playing);
        assert_eq!(r.now(), A);
        assert!(r.p.snapshot().message.contains("connection"), "{}", r.p.snapshot().message);
        down.store(false, Relaxed);
        r.p.toggle();
        wait_for("sound", || r.playing(A));
        assert_eq!(r.p.snapshot().message, "");
    }

    #[test]
    fn a_network_lost_mid_track_shows_as_buffering() {
        let down = Arc::new(AtomicBool::new(false));
        let d = down.clone();
        let r = rig(SavedState::default(), false, move |r| {
            let media = r.path.contains("/videoplayback") && r.range().is_some_and(|(a, b)| b > a);
            (media && d.load(Relaxed)).then(Resp::hang_up)
        });
        down.store(true, Relaxed);
        r.p.play_all(many("ab"), 0);
        std::thread::sleep(Duration::from_millis(700));
        let s = r.p.snapshot();
        assert!(s.playing && s.buffering && s.index == Some(0));
        down.store(false, Relaxed);
        wait_for("sound", || r.playing(A));
    }

    #[test]
    fn a_play_counts_after_30_s_or_half() {
        assert_eq!([200.0, 40.0, 0.0].map(counts_after), [30.0, 20.0, 30.0]);
    }

    #[test]
    fn history_once_per_play_by_time_heard() {
        let r = rig(SavedState::default(), true, |_| None);
        r.p.play_all(many("a"), 0);
        r.p.seek(9.0);
        wait_for("the end", || !r.p.snapshot().playing);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(r.s.count("/api/stats"), 0);
        r.p.set_repeat(Repeat::One);
        r.p.toggle();
        wait_for("two reports", || r.s.count("/api/stats") == 2);
        assert!(r.heard() > 15.0, "{}", r.heard());
        r.p.toggle();
    }

    #[test]
    fn plays_are_written_down_with_all_that_was_heard() {
        let d = tempfile::tempdir().unwrap();
        // Not as fast as the others: a busy computer would skip so much that it looks like a seek.
        let r = rig_at(3.0, SavedState::default(), false, |_| None);
        let plays = Arc::new(Plays::open(d.path().into(), true, Box::new(|_| None)));
        assert!(r.p.plays.set(plays.clone()).is_ok());
        let heard = || {
            let all: Vec<_> = plays.months().into_iter().map(|m| plays.read(m)).collect();
            let of = |h: &crate::plays::Heard| {
                h.plays.iter().map(|p| (h.songs[p.song].title.clone(), p.heard)).collect::<Vec<_>>()
            };
            all.iter().flat_map(of).collect::<Vec<_>>()
        };
        // The first is heard to its end and the second, though it follows without a gap, only in part.
        r.p.play_all(many("abc"), 0);
        // It counts at 6, and less than a second more would not be written down.
        wait_for("the second", || r.playing(B) && r.p.snapshot().position_s > 8.0);
        r.p.next();
        wait_for("the third", || r.playing(C));
        r.p.pause();
        wait_for("two plays", || heard().len() == 2);
        wait_for("all of them", || heard()[0].1 >= 10 && heard()[1].1 >= 7);
        let all = heard();
        assert_eq!((&*all[0].0, &*all[1].0), ("title a", "title b"), "{all:?}");
        assert!(all[0].1 <= 12 && all[1].1 <= 11, "{all:?}");
        // The third did not count yet; when the app ends in the middle of a song that did, it is there at once.
        r.p.play_all(many("a"), 0);
        wait_for("it counts", || r.p.lock().play.heard > 7.0);
        r.p.write_down_now();
        assert_eq!(heard().len(), 3);
        assert!(heard()[2].1 >= 7);
    }

    #[test]
    fn signed_out_reports_nothing() {
        let r = rig(SavedState::default(), false, |_| None);
        r.p.play_all(many("a"), 0);
        wait_for("the end", || r.heard() > 11.0);
        assert_eq!(r.s.count("/api/stats"), 0);
    }

    #[test]
    fn comes_back_paused_where_it_was() {
        let mut saved = SavedState { position_s: 7.0, volume: 0.5, ..SavedState::default() };
        saved.queue.set(many("ab"), 1);
        let r = rig(saved, false, |_| None);
        let s = r.p.snapshot();
        assert_eq!((s.position_s, s.playing, s.volume, s.index), (7.0, false, 0.5, Some(1)));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(r.s.count("/"), 0);
        r.p.toggle();
        wait_for("the end", || r.heard() > 0.0 && !r.p.snapshot().playing);
        assert!((r.heard() - 5.0).abs() < 0.1, "{}", r.heard());
        assert_eq!(r.p.saved().volume, 0.5);
    }

    #[test]
    fn previous_restarts_after_3_s() {
        let mut saved = SavedState { position_s: 2.0, ..SavedState::default() };
        saved.queue.set(many("ab"), 1);
        let r = rig(saved, false, |_| None);
        r.p.previous();
        assert_eq!(r.now(), A);
        r.p.seek(5.0);
        r.p.previous();
        assert_eq!((r.now().as_str(), r.p.snapshot().position_s), (A, 0.0));
    }

    #[test]
    fn rapid_next_plays_only_the_last() {
        let r = rig(SavedState::default(), false, |_| None);
        r.p.play_all(many("abcdef"), 0);
        for _ in 0..5 {
            r.p.next();
        }
        wait_for("the last", || r.playing("fffffffffff"));
        assert_eq!(r.card.rates.lock().unwrap().len(), 1);
        assert_eq!((r.asked(B), r.asked(C)), (0, 0));
    }

    #[test]
    fn pausing_while_it_loads_keeps_it_paused() {
        let r = rig(SavedState::default(), false, |_| None);
        r.p.play_all(many("a"), 0);
        r.p.toggle();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!((r.heard(), r.p.snapshot().playing), (0.0, false));
        r.p.toggle();
        wait_for("sound", || r.playing(A));
    }

    /// A rig where everything is live; `cut` gives the media playlist from the n-th look on.
    fn live_rig(cut: impl Fn(usize) -> bool + Send + Sync + 'static) -> Rig {
        let tone = std::fs::read(format!("{}/TESTDATA/tone.aac", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let looks = AtomicUsize::new(0);
        rig(SavedState::default(), false, move |r| {
            if r.path.contains("/youtubei/v1/player") && !web(r) {
                return Some(Resp::json(&fixture("visionos-player-live", &format!("http://{}", r.headers["host"]))));
            }
            match r.path.rsplit('/').next().unwrap() {
                "master.m3u8" => Some(Resp::new(200, "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"234\",URI=\"/live/list\"\n")),
                "list" => {
                    let n = looks.fetch_add(1, Relaxed);
                    if cut(n) {
                        return Some(Resp::new(404, ""));
                    }
                    let segments: String = (n..n + 4).map(|i| format!("#EXTINF:3,\n/seg/{i}\n")).collect();
                    let head = "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:";
                    Some(Resp::new(200, format!("{head}{n}\n{segments}")))
                }
                _ if r.path.contains("/seg/") => {
                    Some(Resp::new(200, [b"ID3\x03\0\0\0\0\0\x02xx".as_slice(), &tone].concat()))
                }
                _ => None,
            }
        })
    }

    #[test]
    fn a_live_stream_plays_from_its_edge_and_is_not_kept() {
        let r = live_rig(|_| false);
        r.p.play_all(many("ab"), 0);
        wait_for("sound", || r.playing(A) && r.heard() > 4.0);
        let s = r.p.snapshot();
        assert!(s.live && s.duration_s == 0.0 && s.message.is_empty(), "{}", s.message);
        assert_eq!(*r.card.rates.lock().unwrap(), [44100]);
        // Seeking does nothing.
        r.p.seek(0.5);
        assert!(r.p.snapshot().position_s > 1.0);
        // Pausing lets go of the stream; playing goes back to the edge.
        r.p.toggle();
        let s = r.p.snapshot();
        assert!(s.live && !s.playing && s.position_s == 0.0);
        std::thread::sleep(Duration::from_millis(1300));
        let asked = r.s.count("/live/list");
        std::thread::sleep(Duration::from_millis(1300));
        assert_eq!(r.s.count("/live/list"), asked);
        r.p.toggle();
        wait_for("sound again", || r.playing(A));
        // The previous button goes back, whatever the position.
        assert!(!r.p.cache.has(A));
        r.p.next();
        wait_for("the other", || r.playing(B));
        r.p.lock().position = 60.0;
        r.p.previous();
        wait_for("the first", || r.playing(A));
        assert_eq!(r.p.saved().position_s, 0.0);
    }

    #[test]
    fn a_lost_live_stream_is_joined_again() {
        // Its address stops working after some looks, as YouTube's do after 6 hours.
        let r = live_rig(|n| n == 3);
        r.p.play_all(many("a"), 0);
        wait_for("sound", || r.playing(A));
        r.p.lock().heard = 100.0;
        wait_for("a second look-up", || r.asked(A) == 2);
        wait_for("sound again", || r.playing(A));
    }

    #[test]
    fn a_long_outage_is_gone_over_once_the_network_is_back() {
        let since = Arc::new(Mutex::new(None::<Instant>));
        let r = rig(SavedState::default(), false, move |r| {
            let media = r.path.contains("/videoplayback") && r.range().is_some_and(|(a, b)| b > a);
            // Longer than a download waits.
            let out = media && since.lock().unwrap().get_or_insert_with(Instant::now).elapsed().as_secs_f64() < 4.5;
            out.then(Resp::hang_up)
        });
        r.p.play_all(many("ab"), 0);
        wait_for("sound", || r.playing(A));
        assert_eq!(r.p.snapshot().message, "");
    }

    #[test]
    fn a_track_youtube_has_no_audio_for_is_skipped() {
        let r = rig(SavedState::default(), false, |r| {
            let a = r.path.contains("/player") && r.json()["videoId"] == A;
            a.then(|| Resp::json(&serde_json::json!({"playabilityStatus": {"status": "OK"}})))
        });
        r.p.play_all(many("ab"), 0);
        wait_for("the second", || r.playing(B));
    }

    #[test]
    fn only_other_tracks_make_another_queue() {
        let r = rig(SavedState::default(), false, |_| None);
        let v = r.p.snapshot().queue_version;
        r.p.set_repeat(Repeat::All);
        r.p.set_shuffle(true);
        assert_eq!(r.p.snapshot().queue_version, v);
        r.p.with_queue(|q| q.append(many("a")));
        assert_ne!(r.p.snapshot().queue_version, v);
    }

    #[test]
    fn similar_songs_follow_the_last_one() {
        let r = rig(SavedState::default(), false, |_| None);
        r.p.play_all(many("ab"), 0);
        assert!(!r.p.snapshot().last);
        r.p.follow(A, many("c"));
        assert_eq!(r.p.queue().len(), 2, "something follows that one already");
        r.p.next();
        assert!(r.p.snapshot().last);
        wait_for("the last", || r.playing(B));
        r.p.say("told before");
        let version = r.p.snapshot().queue_version;
        r.p.follow(B, many("bacc"));
        let s = r.p.snapshot();
        assert_eq!((r.p.queue().len(), s.last, &*s.message, s.queue_version), (3, false, "told before", version + 1));
        r.p.follow(C, many("abc"));
        assert_eq!(r.p.snapshot().queue_version, version + 1, "nothing new");
        wait_for("what follows", || r.playing(C));
        r.p.set_repeat(Repeat::All);
        assert!(!r.p.snapshot().last, "it begins again instead");
    }

    #[test]
    fn the_similar_song_with_the_same_beat_comes_first() {
        let read = |f| std::fs::read(format!("{}/TESTDATA/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let (same, other) = (read("beat-120.webm"), read("beat-100.webm"));
        let r = rig_at(2.0, SavedState::default(), false, move |r| {
            let of = |id: &str| if id.starts_with(['a', 'd', 'e']) { (&same, 90) } else { (&other, 30) };
            if let Some((_, id)) = r.path.split_once("/videoplayback?id=") {
                return Some(Resp::media(r, of(id).0));
            }
            if !r.path.contains("/youtubei/v1/player") || web(r) {
                return None;
            }
            let (data, seconds) = of(r.json()["videoId"].as_str()?);
            let mut v = playable(r, data.len(), 251);
            v["streamingData"]["adaptiveFormats"][0]["approxDurationMs"] = (seconds * 1000).to_string().into();
            Some(Resp::json(&v))
        });
        let ids = |r: &Rig| r.p.queue().iter().map(|t| t.video_id[..1].to_string()).collect::<String>();
        r.p.set_blend(Some(blend::Options::default()));
        r.p.play_all(many("a"), 0);
        r.p.follow(A, many("bcde"));
        wait_for("the choice", || ids(&r) == "adbce");
        // It is asked for once, and chosen once.
        wait_for("its file", || r.p.cache.has(&"d".repeat(11)));
        assert_eq!((r.now().as_str(), r.asked(&"d".repeat(11)), ids(&r).as_str()), (A, 1, "adbce"));
        // What the user put there stays.
        r.p.with_queue(|q| q.play_next(t('c')));
        assert!(!r.p.lock().similar.contains(C) && r.p.lock().similar.contains(B));
        r.p.play_all(many("abd"), 0);
        wait_for("the user's own next song", || r.p.lock().upcoming.as_ref().is_some_and(|u| u.fetching));
        assert_eq!((ids(&r).as_str(), r.p.lock().similar.len()), ("abd", 0));
    }

    fn told(r: &Rig) -> f32 {
        r.p.lock().told
    }
    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-6
    }
    fn sleep(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    #[test]
    fn a_timer_fades_and_pauses_and_keeps_the_volume() {
        let r = rig(SavedState::default(), false, |_| None);
        r.p.set_volume(0.8);
        r.p.set_repeat(Repeat::One);
        r.p.play_all(many("a"), 0);
        wait_for("sound", || r.playing(A));
        r.p.set_sleep(Sleep::In(Duration::from_secs(2)));
        assert!(matches!(r.p.snapshot().sleep, Sleep::In(left) if left.as_secs_f64() > 1.5));
        sleep(500);
        assert!(near(told(&r), 0.8), "the fade is the last half of it");
        wait_for("the fade", || told(&r) < 0.6);
        assert_eq!((r.p.snapshot().volume, r.p.saved().volume), (0.8, 0.8));
        wait_for("the end", || r.p.snapshot().sleep == Sleep::Off);
        let s = r.p.snapshot();
        assert!(!s.playing && near(s.volume, 0.8) && near(told(&r), 0.8));
        wait_for("the card", || r.card.paused.load(Relaxed));
        r.p.play();
        wait_for("sound again", || r.playing(A));
    }

    #[test]
    fn the_end_of_the_song_stops_before_the_next() {
        let r = rig(SavedState::default(), false, |_| None);
        r.p.play_all(many("abc"), 0);
        r.p.set_sleep(Sleep::EndOfTrack);
        wait_for("the end of the song", || !r.p.snapshot().playing);
        let s = r.p.snapshot();
        assert_eq!((r.now().as_str(), s.position_s, s.sleep), (B, 0.0, Sleep::Off));
        assert!((r.heard() - 12.0).abs() < 0.1, "{}", r.heard());
        // A manual next keeps it for that song.
        r.p.set_sleep(Sleep::EndOfTrack);
        r.p.next();
        assert_eq!(r.p.snapshot().sleep, Sleep::EndOfTrack);
        wait_for("the end of the third", || !r.p.snapshot().playing);
        assert_eq!((r.now().as_str(), r.p.snapshot().sleep), (C, Sleep::Off));
        assert!((r.heard() - 24.0).abs() < 0.1, "{}", r.heard());
    }

    #[test]
    fn the_end_of_the_song_holds_though_the_next_is_in_the_engine() {
        let r = rig(SavedState::default(), false, |_| None);
        r.p.play_all(many("abc"), 0);
        wait_for("sound", || r.playing(A));
        // Just before the end and standing still, the next one's sound is behind this one's already.
        r.p.pause();
        r.p.seek(11.9);
        r.p.lock().heard = 10.0;
        r.p.reorder(|_| ());
        wait_for("the next's bytes", || r.p.cache.has(B));
        sleep(500);
        r.p.set_sleep(Sleep::EndOfTrack);
        r.p.play();
        wait_for("the end of the song", || !r.p.snapshot().playing);
        sleep(200);
        let s = r.p.snapshot();
        assert_eq!((r.now().as_str(), s.playing, s.position_s, s.sleep), (B, false, 0.0, Sleep::Off));
        r.p.play();
        wait_for("the next", || r.playing(B));
    }

    #[test]
    fn a_live_stream_has_no_end_to_wait_for() {
        let r = live_rig(|_| false);
        r.p.set_sleep(Sleep::EndOfTrack);
        r.p.play_all(many("a"), 0);
        wait_for("sound", || r.playing(A));
        assert_eq!(r.p.snapshot().sleep, Sleep::Off);
        r.p.set_sleep(Sleep::EndOfTrack);
        assert_eq!(r.p.snapshot().sleep, Sleep::Off);
    }

    #[test]
    fn off_undoes_a_timer_and_its_fade() {
        let r = rig(SavedState::default(), false, |_| None);
        let full = r.p.snapshot().volume;
        r.p.set_repeat(Repeat::One);
        r.p.play_all(many("a"), 0);
        r.p.set_sleep(Sleep::In(Duration::from_secs(2)));
        wait_for("the fade", || told(&r) < 0.9 * full);
        r.p.set_sleep(Sleep::Off);
        assert!(near(told(&r), full));
        sleep(1300);
        assert!(r.p.snapshot().playing && near(told(&r), full));
    }

    #[test]
    fn a_second_timer_replaces_the_first() {
        let r = rig(SavedState::default(), false, |_| None);
        r.p.set_repeat(Repeat::One);
        r.p.play_all(many("a"), 0);
        r.p.set_sleep(Sleep::In(Duration::from_millis(600)));
        r.p.set_sleep(Sleep::In(Duration::from_secs(60)));
        sleep(900);
        let s = r.p.snapshot();
        assert!(s.playing && matches!(s.sleep, Sleep::In(left) if left.as_secs() > 55));
        // Changing tracks, seeking and pausing by hand leave it running.
        r.p.pause();
        r.p.seek(3.0);
        r.p.play_all(many("b"), 0);
        assert!(matches!(r.p.snapshot().sleep, Sleep::In(_)));
    }

    #[test]
    fn a_timer_that_ends_while_paused_does_nothing() {
        let mut saved = SavedState::default();
        saved.queue.set(many("a"), 0);
        let r = rig(saved, false, |_| None);
        // One change as it starts, one a minute later, not more.
        r.p.set_sleep(Sleep::In(Duration::from_millis(60_500)));
        sleep(1200);
        assert_eq!(r.changes.load(Relaxed), 2);
        r.p.set_sleep(Sleep::In(Duration::from_millis(600)));
        wait_for("the end", || r.p.snapshot().sleep == Sleep::Off);
        sleep(100);
        let s = r.p.snapshot();
        assert!(!s.playing && s.message.is_empty() && near(told(&r), s.volume));
        // And one as it was replaced, one as it ended.
        assert_eq!(r.changes.load(Relaxed), 4);
        assert_eq!(r.s.count("/"), 0);
    }

    #[test]
    fn ducking_and_fading_leave_the_set_volume_alone() {
        let r = rig(SavedState::default(), false, |_| None);
        r.p.set_volume(0.5);
        r.p.duck(true);
        assert!(near(told(&r), 0.5 * DUCKED));
        assert_eq!((r.p.snapshot().volume, r.p.saved().volume), (0.5, 0.5));
        r.p.set_repeat(Repeat::One);
        r.p.play_all(many("a"), 0);
        r.p.set_sleep(Sleep::In(Duration::from_secs(2)));
        wait_for("the fade", || told(&r) < 0.45 * DUCKED);
        // The fade keeps its share of a volume set while it runs.
        let share = told(&r) / (0.5 * DUCKED);
        r.p.set_volume(1.0);
        assert!(told(&r) <= share * DUCKED + 1e-6 && told(&r) > 0.0, "{} of {share}", told(&r));
        assert_eq!(r.p.snapshot().volume, 1.0);
        r.p.duck(false);
        assert!(told(&r) <= share + 1e-6);
        wait_for("the end", || r.p.snapshot().sleep == Sleep::Off);
        assert!(near(told(&r), 1.0) && r.p.saved().volume == 1.0);
    }
}
