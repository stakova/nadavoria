//! The player: takes what the queue says through resolver and cache to the engine, prepares what
//! follows, skips what does not play, and reports plays.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex, MutexGuard, Weak},
    time::{Duration, Instant},
};

use crate::{
    account::Account,
    cache::Cache,
    engine::{Cmd, Engine, Event, OutputFactory, Sound},
    error::{Error, Result},
    log,
    model::Track,
    queue::{Queue, Repeat},
    resolver::{Resolved, Resolver},
    store::SavedState,
};

/// This many unplayable tracks in a row stop the player.
const MAX_FAILURES: u32 = 3;
/// A live stream heard this long is joined again when it breaks off: its address lasts 6 hours.
const REJOIN_AFTER: f64 = 60.0;
/// Seconds heard after which a track that broke off may be started anew once more.
const AGAIN_AFTER: f64 = 10.0;
/// Skips faster than this are one: only the last is looked up.
const SKIP_PAUSE: Duration = Duration::from_millis(250);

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
    pub live: bool,
    /// Nothing comes after it.
    pub last: bool,
    /// Another number whenever the queue's items changed.
    pub queue_version: u64,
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
}

struct Inner {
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
    message: String,
    /// Numbers handed out, and the one that plays.
    numbers: u64,
    generation: u64,
    upcoming: Option<Upcoming>,
    failures: u32,
    /// Seconds of the current play that were heard, seeks left out.
    heard: f64,
    reported: bool,
    loaded_at: Option<Instant>,
}

pub struct Player {
    me: Weak<Player>,
    inner: Mutex<Inner>,
    engine: Engine,
    cache: Arc<Cache>,
    resolver: Arc<Resolver>,
    account: Arc<Account>,
    changed: Box<dyn Fn() + Send + Sync>,
}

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
                message: String::new(),
                numbers: 0,
                generation: 0,
                upcoming: None,
                failures: 0,
                heard: 0.0,
                reported: false,
                loaded_at: None,
            };
            Player { me: me.clone(), inner: Mutex::new(inner), engine, cache, resolver, account, changed }
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap()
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
            live: i.live,
            last: i.queue.peek_next().is_none(),
            queue_version: i.queue_version,
        }
    }

    /// Shows a message of someone else's.
    pub fn say(&self, message: &str) {
        self.lock().message = message.into();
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
        let position_s = if i.live { 0.0 } else { i.position };
        SavedState { queue: i.queue.clone(), position_s, volume: i.volume }
    }

    /// Does what a user asked for, and tells the window.
    fn act<R>(&self, f: impl FnOnce(&mut Inner) -> R) -> R {
        let mut i = self.lock();
        i.failures = 0;
        i.message.clear();
        let r = f(&mut i);
        drop(i);
        (self.changed)();
        r
    }

    /// Changes the queue. When that takes the current track away, what is current now plays.
    pub fn with_queue<R>(&self, f: impl FnOnce(&mut Queue) -> R) -> R {
        self.act(|i| {
            let id = |i: &Inner| i.queue.current().map(|t| t.video_id.clone());
            let before = id(i);
            let r = f(&mut i.queue);
            i.queue_version += 1;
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

    pub fn play_all(&self, tracks: Vec<Track>, start: usize) {
        self.act(|i| {
            i.queue.set(tracks, start);
            i.queue_version += 1;
            self.start(i, 0.0);
        });
    }

    /// Puts songs behind `seed`, when that is still the end of the queue: those that are not in it yet.
    /// Nobody asked for it just now, so it leaves messages and failures as they are.
    pub fn follow(&self, seed: &str, tracks: Vec<Track>) {
        let mut i = self.lock();
        if i.queue.end().is_none_or(|t| t.video_id != seed) {
            return;
        }
        let mut seen: HashSet<String> = i.queue.items().iter().map(|t| t.video_id.clone()).collect();
        let new: Vec<Track> = tracks.into_iter().filter(|t| seen.insert(t.video_id.clone())).collect();
        if new.is_empty() {
            return;
        }
        i.queue.append(new);
        i.queue_version += 1;
        self.plan(&mut i);
        drop(i);
        (self.changed)();
    }

    /// Plays the queue's item `index`.
    pub fn jump(&self, index: usize) {
        self.act(|i| {
            if i.queue.jump(index).is_some() {
                self.start(i, 0.0);
            }
        });
    }

    pub fn toggle(&self) {
        self.act(|i| {
            if i.playing {
                if i.live {
                    self.stop(i);
                    i.position = 0.0;
                } else {
                    i.playing = false;
                    self.engine.send(Cmd::Pause);
                }
                return;
            }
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
        });
    }

    pub fn next(&self) {
        self.act(|i| {
            if i.queue.advance(true).is_some() {
                self.start(i, 0.0);
            }
        });
    }

    pub fn previous(&self) {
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

    pub fn set_volume(&self, v: f32) {
        self.act(|i| i.volume = v.clamp(0.0, 1.0));
        self.engine.send(Cmd::Volume(v));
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
        self.act(|i| {
            f(&mut i.queue);
            self.plan(i);
        });
    }

    fn stop(&self, i: &mut Inner) {
        self.engine.send(Cmd::Stop);
        i.stage = Stage::Idle;
        (i.playing, i.waiting, i.upcoming) = (false, false, None);
        i.generation = 0;
    }

    fn number(i: &mut Inner) -> u64 {
        i.numbers += 1;
        i.numbers
    }

    /// Plays the queue's current track from `at`.
    fn start(&self, i: &mut Inner, at: f64) {
        self.stop(i);
        let Some(track) = i.queue.current().cloned() else { return };
        let generation = Self::number(i);
        i.generation = generation;
        (i.stage, i.playing) = (Stage::Loading, true);
        (i.live, i.again) = (false, false);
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
            let sound = me.sound(&track);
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

    fn sound(&self, track: &Track) -> Result<Sound> {
        if !self.cache.has(&track.video_id)
            && let Resolved::Live { manifest } = self.resolver.resolve(&track.video_id)?
        {
            return Ok(Sound::Live(Arc::new(self.resolver.live(&manifest)?)));
        }
        self.cache.track(track, &self.resolver).map(Sound::File)
    }

    /// The current track does not play. One that never will is skipped; for the others the user
    /// may try again, so that a lost network does not run through the queue.
    fn failed(&self, i: &mut Inner, why: &str, for_good: bool) {
        log::line(&format!("not played: {why}"));
        self.stop(i);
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

    /// Prepares the track that follows, as far as it is time for it.
    fn plan(&self, i: &mut Inner) {
        let next = i.queue.peek_next().cloned();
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
            i.upcoming = Some(Upcoming { generation, id: next.video_id.clone(), resolving: false, fetching: false });
        }
        let (Some(u), Some(me)) = (&mut i.upcoming, self.me.upgrade()) else { return };
        let generation = u.generation;
        if fetch && !u.fetching {
            u.fetching = true;
            worker("next", move || match me.cache.track(&next, &me.resolver) {
                Ok(file) => {
                    let i = me.lock();
                    if i.upcoming.as_ref().is_some_and(|u| u.generation == generation) {
                        me.engine.send(Cmd::Next(Some((generation, file))));
                    }
                }
                // It is tried again, and reported, when its turn comes.
                Err(e) => log::line(&format!("next track not ready: {e}")),
            });
        } else if resolve && !u.resolving && !u.fetching {
            u.resolving = true;
            worker("next", move || {
                if !me.cache.has(&next.video_id) {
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
        (i.position, i.heard, i.reported, i.again) = (0.0, 0.0, false, false);
        i.duration = i.queue.current().map_or(0.0, |t| t.duration_s as f64);
        true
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
                }
                i.position = at;
                i.again &= i.heard < AGAIN_AFTER;
                if !i.reported && i.heard >= counts_after(i.duration) {
                    i.reported = true;
                    self.report(&i);
                }
                self.plan(&mut i);
            }
            Event::Buffering(on) => i.waiting = on,
            Event::Ended { generation } => {
                if generation != i.generation {
                    return;
                }
                if i.queue.advance(false).is_some() {
                    self.start(&mut i, 0.0);
                } else {
                    self.stop(&mut i);
                    i.position = 0.0;
                }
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
                    self.start(&mut i, at);
                    (i.again, i.reported) = (true, reported);
                } else {
                    self.failed(&mut i, &why, for_good);
                }
            }
        }
        drop(i);
        (self.changed)();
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
mod tests {
    use super::*;
    use crate::{
        engine::fake::{Card, output},
        formats::Quality,
        innertube::InnerTube,
        net::{Http, Origins},
        testserver::{Req, Resp, TestServer, fixture, wait_for, youtube},
    };
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

    struct Rig {
        p: Arc<Player>,
        s: TestServer,
        card: Arc<Card>,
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
        fn now(&self) -> String {
            self.p.snapshot().track.map(|t| t.video_id).unwrap_or_default()
        }
        fn playing(&self, id: &str) -> bool {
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
        let tone = std::fs::read(format!("{}/TESTDATA/tone.webm", env!("CARGO_MANIFEST_DIR"))).unwrap();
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
        let account = Arc::new(Account::open(yt.clone(), d.path().join("session.json")));
        let cache = Cache::open(&d.path().join("cache"), 1 << 40).unwrap();
        let (card, changes) = (Arc::new(Card::default()), Arc::new(AtomicUsize::new(0)));
        let c = changes.clone();
        let resolver = Arc::new(Resolver::new(yt, Quality::Best));
        let changed = Box::new(move || {
            c.fetch_add(1, Relaxed);
        });
        let p = Player::new(cache, resolver, account, output(card.clone()), saved, changed);
        Rig { p, s, card, changes, _d: d }
    }
    fn t(c: char) -> Track {
        Track { video_id: c.to_string().repeat(11), title: format!("title {c}"), duration_s: 12, ..Track::default() }
    }
    fn many(s: &str) -> Vec<Track> {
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
        let r = rig(SavedState::default(), false, |_| None);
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
}
