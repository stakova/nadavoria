//! The music behind a recap: the songs of its cards, each from its strongest part on, going over into the next as the
//! cards turn. It has an engine of its own for as long as it plays, so it is in no queue, in no history and on no
//! profile. What the user listened to waits, and goes on after it.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

use super::{Off, Player, worker};
use crate::{
    blend::{self, Part},
    cache::TrackFile,
    engine::{Cmd, EASE, Engine, Event, OutputFactory, Sound},
    equalizer::Equalizer,
    error::{Error, Result},
    log,
    model::Track,
};

/// How long it takes to come and to go, how long the user's own music does, and how often it is set on the way.
const COMES: Duration = Duration::from_millis(1200);
const GOES: Duration = Duration::from_millis(400);
const STEP: Duration = Duration::from_millis(30);
const REST: Duration = Duration::from_millis(200);
/// So far ahead, in seconds, the engine is told where the next song comes in: it holds sound ready.
const LEAD: f64 = 0.8;
/// A song is left so long before the part of it that was heard is over.
const LEFT: f64 = 16.0;
/// A song that is not ready so soon after its card came waits for the next card.
const LATE: Duration = Duration::from_secs(3);
/// The songs of so many cards are made ready.
const AHEAD: usize = 4;

pub(super) enum Msg {
    /// The song of each card.
    Plan(Vec<Track>),
    /// This card shows from then on.
    Turn(usize, Instant),
    /// Nobody sees the recap.
    Hidden(bool),
    /// The card stands still.
    Held(bool),
    /// Silent, or not, or the other way round, by a key or the system.
    Quiet(Option<bool>),
    End,
    Ready(String, Option<Arc<Piece>>),
    Engine(Event),
}

pub(super) struct Piece {
    track: Track,
    file: Arc<TrackFile>,
    part: Part,
}

/// Says which song is heard, or `None` when none of them can be played.
pub type Tells = Box<dyn Fn(Option<&Track>) + Send>;

/// The music, until this is dropped.
pub(super) struct Score {
    to: Sender<Msg>,
    /// What is heard, and whether it is.
    now: Arc<Mutex<Option<(Track, bool)>>>,
}

impl Drop for Score {
    fn drop(&mut self) {
        let _ = self.to.send(Msg::End);
    }
}

/// How the time that the engine tells goes with the time in the song: one that came in at another speed comes back
/// to its own by and by, which the engine's time leaves out.
#[derive(Clone, Copy)]
struct Place {
    into: f64,
    speed: f64,
    hold: f64,
}

impl Place {
    /// As the engine counts it.
    fn base(&self) -> f64 {
        self.into + (self.speed - 1.0) * (self.hold + EASE / 2.0)
    }

    /// The second of the song that is heard `t` seconds after it came in, and how fast it goes there.
    fn at(&self, t: f64) -> (f64, f64) {
        let back = (t - self.hold).clamp(0.0, EASE);
        let past = (t - self.hold - EASE).max(0.0);
        let less = 1.0 - self.speed;
        let song = self.into + self.speed * t + less * (back * back / (2.0 * EASE) + past);
        (song, self.speed + less * back / EASE)
    }

    /// How long after it came in a second of the song is heard.
    fn when(&self, song: f64) -> f64 {
        (0..6).fold(song - self.into, |t, _| {
            let (at, speed) = self.at(t);
            t - (at - song) / speed
        })
    }
}

struct Now {
    /// The engine's number for it.
    number: u64,
    piece: Arc<Piece>,
    place: Place,
    /// Where the engine was, by its own time, and when.
    told: (f64, Instant),
}

struct Work {
    player: Arc<Player>,
    engine: Engine,
    to: Sender<Msg>,
    tells: Tells,
    shows: Arc<Mutex<Option<(Track, bool)>>>,
    plan: Vec<Track>,
    card: usize,
    /// When that card comes or came, until its song is heard.
    turns: Option<Instant>,
    /// By the song's id; `None` for one that cannot be played.
    pieces: HashMap<String, Option<Arc<Piece>>>,
    loading: Option<Off>,
    now: Option<Now>,
    /// The song that was handed to the engine, and until when it has to be heard.
    next: Option<(Now, Instant)>,
    numbers: u64,
    playing: bool,
    hidden: bool,
    held: bool,
    quiet: bool,
    ends: bool,
    /// That none can be played was told.
    gave_up: bool,
    /// 0 to 1, and what the engine was told.
    loud: f32,
    volume: f32,
}

impl Player {
    /// Plays the song of each card, from the first card on. `tells` is called on another thread. In a room nothing is
    /// played besides what all hear.
    pub fn open_score(&self, plan: Vec<Track>, card: usize, out: OutputFactory, look: (Equalizer, bool), tells: Tells) {
        if self.lock().room.is_some() {
            return;
        }
        let Some(player) = self.me.upgrade() else { return };
        let (to, heard) = channel();
        let shows = Arc::new(Mutex::new(None));
        let score = Score { to: to.clone(), now: shows.clone() };
        *self.score.lock().unwrap() = Some(score);
        worker("score", move || {
            let events = to.clone();
            let engine = Engine::spawn(out, Box::new(move |e| _ = events.send(Msg::Engine(e))));
            engine.send(Cmd::Volume(0.0));
            engine.send(Cmd::Equalizer(look.0.active()));
            engine.send(Cmd::Even(look.1));
            let work = Work {
                player,
                engine,
                to,
                tells,
                shows,
                plan,
                card,
                turns: None,
                pieces: HashMap::new(),
                loading: None,
                now: None,
                next: None,
                numbers: 0,
                playing: false,
                hidden: false,
                held: false,
                quiet: false,
                ends: false,
                gave_up: false,
                loud: 0.0,
                volume: 0.0,
            };
            work.run(heard);
        });
    }

    fn score(&self, what: Msg) -> bool {
        self.score.lock().unwrap().as_ref().is_some_and(|s| s.to.send(what).is_ok())
    }

    /// The cards changed, or another one shows.
    pub fn plan_score(&self, plan: Vec<Track>) {
        self.score(Msg::Plan(plan));
    }

    /// Another card shows, or will after `wait`.
    pub fn turn_score(&self, card: usize, wait: Duration) {
        self.score(Msg::Turn(card, Instant::now() + wait));
    }

    pub fn hide_score(&self, on: bool) {
        self.score(Msg::Hidden(on));
    }

    pub fn hold_score(&self, on: bool) {
        self.score(Msg::Held(on));
    }

    /// Fades out, and what played before goes on.
    pub fn close_score(&self) {
        let old = self.score.lock().unwrap().take();
        if old.is_some() {
            drop(old);
            (self.changed)();
        }
    }

    /// Something else is to play, or nothing.
    pub(super) fn end_score(&self) {
        self.aside.store(false, Relaxed);
        self.score.lock().unwrap().take();
    }

    /// A key or the system means the music that is heard, which is that of the recap.
    pub(super) fn quiet_score(&self, on: Option<bool>) -> bool {
        self.behind().is_some() && self.score(Msg::Quiet(on))
    }

    /// The song that is heard behind a recap, and whether it is just now.
    pub fn behind(&self) -> Option<(Track, bool)> {
        self.score.lock().unwrap().as_ref().and_then(|s| s.now.lock().unwrap().clone())
    }

    /// The user's own music goes, or comes again.
    fn step_aside(&self, away: bool) {
        const STEPS: u32 = 10;
        if away == self.lock().playing {
            if !away {
                self.act(|i| {
                    i.fade = 0.0;
                    self.tune(i);
                    self.resume(i);
                });
            }
            for n in 1..=STEPS {
                std::thread::sleep(GOES / STEPS);
                let part = n as f32 / STEPS as f32;
                let mut i = self.lock();
                i.fade = if away { 1.0 - part } else { part };
                self.tune(&mut i);
            }
            if away {
                self.aside.store(true, Relaxed);
                self.act(|i| {
                    if i.playing {
                        self.halt(i);
                    }
                    i.fade = 1.0;
                    self.tune(i);
                });
            }
        }
    }

    fn piece(&self, track: Track, cancel: &Arc<AtomicBool>) -> Result<Piece> {
        let file = self.file(&track)?;
        let part = blend::part(&file, cancel)?.ok_or(Error::Unplayable("it is too short".into()))?;
        Ok(Piece { track, file, part })
    }
}

impl Work {
    fn run(mut self, heard: Receiver<Msg>) {
        let mut last = Instant::now();
        loop {
            let nap = if self.loud == self.aim() { REST } else { STEP };
            match heard.recv_timeout(nap) {
                Ok(what) => self.hear(what),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.fade(last.elapsed().min(STEP));
            last = Instant::now();
            if self.ends && self.loud == 0.0 {
                break;
            }
            self.go_on();
        }
        let p = self.player.clone();
        drop(self);
        // Unless another recap was opened, or something else is to play.
        if p.score.lock().unwrap().is_none() && p.aside.swap(false, Relaxed) {
            p.step_aside(false);
        }
    }

    fn aim(&self) -> f32 {
        if self.now.is_none() || self.hidden || self.held || self.quiet || self.ends { 0.0 } else { 1.0 }
    }

    /// Goes on towards as loud as it should be.
    fn fade(&mut self, by: Duration) {
        let aim = self.aim();
        let step = by.as_secs_f32() / if aim > self.loud { COMES } else { GOES }.as_secs_f32();
        self.loud = if aim > self.loud { (self.loud + step).min(aim) } else { (self.loud - step).max(aim) };
        // The user's volume, also while a voice speaks over it or the sleep timer fades out.
        let volume = self.player.lock().told * self.loud;
        if volume != self.volume {
            self.volume = volume;
            self.engine.send(Cmd::Volume(volume));
        }
        let plays = self.now.is_some() && (aim > 0.0 || self.loud > 0.0);
        if plays != self.playing {
            self.playing = plays;
            self.engine.send(if plays { Cmd::Play } else { Cmd::Pause });
            if let Some(n) = &mut self.now {
                // The song that comes in has waited, too.
                if let Some((_, by)) = self.next.as_mut().filter(|_| plays) {
                    *by += n.told.1.elapsed();
                }
                n.told.1 = Instant::now();
            }
            self.show();
        }
    }

    /// Tells who shows what is heard outside of the window.
    fn show(&self) {
        *self.shows.lock().unwrap() = self.now.as_ref().map(|n| (n.piece.track.clone(), self.playing));
        (self.player.changed)();
    }

    fn hear(&mut self, what: Msg) {
        match what {
            Msg::Plan(plan) => (self.plan, self.gave_up) = (plan, false),
            // Of a card that was foretold nothing is new when it comes.
            Msg::Turn(card, when) => {
                if card != self.card {
                    (self.card, self.turns) = (card, Some(when));
                }
            }
            Msg::Hidden(on) => self.hidden = on,
            Msg::Held(on) => self.held = on,
            Msg::Quiet(on) => self.quiet = on.unwrap_or(!self.quiet),
            Msg::End => self.ends = true,
            Msg::Ready(id, piece) => {
                self.loading = None;
                self.pieces.insert(id, piece);
            }
            Msg::Engine(Event::Started { generation, .. }) => {
                if let Some((mut n, _)) = self.next.take_if(|n| n.0.number == generation) {
                    n.told = (n.place.base(), Instant::now());
                    (self.tells)(Some(&n.piece.track));
                    self.now = Some(n);
                    self.show();
                }
            }
            Msg::Engine(Event::Position { generation, at }) => {
                if let Some(n) = self.now.as_mut().filter(|n| n.number == generation) {
                    n.told = (at.as_secs_f64(), Instant::now());
                }
            }
            Msg::Engine(Event::Failed { why, .. }) => {
                log::line(&format!("not played behind the recap: {why}"));
                let broken = self.now.take().or_else(|| self.next.take().map(|n| n.0));
                if let Some(n) = broken {
                    self.pieces.insert(n.piece.track.video_id.clone(), None);
                }
                self.stop();
            }
            // It was not left in time, as when it is the only one.
            Msg::Engine(Event::Ended { .. }) => self.stop(),
            Msg::Engine(_) => {}
        }
    }

    fn stop(&mut self) {
        self.engine.send(Cmd::Stop);
        (self.now, self.next, self.playing, self.loud) = (None, None, false, 0.0);
        self.show();
    }

    fn ready(&self, t: &Track) -> Option<Arc<Piece>> {
        self.pieces.get(&t.video_id).cloned().flatten()
    }

    /// Makes the next songs ready, one at a time, and goes over when another one is wanted.
    fn go_on(&mut self) {
        if self.ends {
            return;
        }
        let from = self.card.min(self.plan.len());
        // Of songs that cannot be played, others take the place.
        let mut playable = HashSet::new();
        let missing = self.plan[from..].iter().chain(&self.plan[..from]).find(|t| match self.pieces.get(&t.video_id) {
            None => playable.len() < AHEAD,
            Some(p) => {
                p.iter().for_each(|_| _ = playable.insert(&t.video_id));
                false
            }
        });
        if let Some(t) = missing.filter(|_| self.loading.is_none()).cloned() {
            let off = Off::default();
            let (p, to, cancel) = (self.player.clone(), self.to.clone(), off.0.clone());
            self.loading = Some(off);
            worker("score", move || {
                let id = t.video_id.clone();
                let piece = p.piece(t, &cancel);
                if let Err(e) = &piece {
                    log::line(&format!("not ready for the recap: {e}"));
                }
                let _ = to.send(Msg::Ready(id, piece.ok().map(Arc::new)));
            });
        }

        let still = self
            .now
            .as_ref()
            .is_some_and(|n| n.told.1.elapsed().as_secs_f64() + n.told.0 < n.place.base() + n.place.hold);
        if self.next.is_some() || still {
            // While one comes in, a card that came meanwhile is not late.
            self.turns = self.turns.map(|t| t.max(Instant::now()));
        }
        if let Some((n, by)) = &self.next {
            // The engine could not open it, and went on.
            if self.playing && *by < Instant::now() {
                self.pieces.insert(n.piece.track.video_id.clone(), None);
                self.stop();
            }
            return;
        }
        let wanted = self.plan.get(from);
        let Some(now) = &self.now else {
            let lost = |t: &Track| self.pieces.get(&t.video_id).is_some_and(Option::is_none);
            if !self.gave_up && !self.plan.is_empty() && self.plan.iter().all(lost) {
                self.gave_up = true;
                (self.tells)(None);
            }
            // While the wanted one is on its way, nothing takes its place.
            let first = wanted.filter(|t| !self.pieces.get(&t.video_id).is_some_and(Option::is_none));
            let any = || self.plan[from..].iter().chain(&self.plan[..from]).find_map(|t| self.ready(t));
            if let Some(p) =
                first.map_or_else(any, |t| self.ready(t)).filter(|_| !self.hidden && !self.held && !self.quiet)
            {
                self.begin(p);
            }
            return;
        };
        if !self.playing || self.loud < 1.0 {
            return;
        }
        let t = now.told.0 + now.told.1.elapsed().as_secs_f64() - now.place.base();
        // Never while the last one still comes in.
        if t < now.place.hold {
            return;
        }
        let other = |p: &Arc<Piece>| p.track.video_id != now.piece.track.video_id;
        // It changes with the card, and not while one shows.
        let turns = self.turns.filter(|t| t.elapsed() < LATE);
        let to = wanted.filter(|_| turns.is_some()).and_then(|t| self.ready(t)).filter(other).or_else(|| {
            let over = now.place.at(t).0 > now.piece.part.until() - LEFT;
            let mut others = self.plan[from..].iter().chain(&self.plan[..from]).filter_map(|t| self.ready(t));
            others.find(other).filter(|_| over)
        });
        if let Some(to) = to {
            let wait = turns.map_or(0.0, |w| w.saturating_duration_since(Instant::now()).as_secs_f64());
            self.turns = None;
            self.go_over(to, t, wait);
        }
    }

    fn begin(&mut self, piece: Arc<Piece>) {
        self.player.step_aside(true);
        self.numbers += 1;
        let place = Place { into: piece.part.begins, speed: 1.0, hold: 0.0 };
        self.engine.send(Cmd::Load {
            generation: self.numbers,
            track: Sound::File(piece.file.clone()),
            at: Duration::from_secs_f64(place.into),
            play: true,
        });
        let now = Instant::now();
        self.next = Some((Now { number: self.numbers, piece, place, told: (place.into, now) }, now));
    }

    /// From the song that is heard since `t` seconds into `to`, half of it after `wait` seconds.
    fn go_over(&mut self, to: Arc<Piece>, t: f64, wait: f64) {
        let Some(now) = &self.now else { return };
        let how = now.piece.part.over_to(now.place.at(t + LEAD).0, now.place.at(t + wait).0, &to.part);
        let out = now.place.when(how.out);
        // Both are heard at the speed that the first one has by then.
        let speed = now.place.at(out + how.long / 2.0).1;
        let how = blend::Blend {
            out: now.place.base() + out,
            long: how.long / speed,
            turn: how.turn / speed,
            speed: how.speed * speed,
            ..how
        };
        self.numbers += 1;
        self.engine.send(Cmd::Next(Some((self.numbers, to.file.clone()))));
        self.engine.send(Cmd::Blend(self.numbers, how));
        let place = Place { into: how.into, speed: how.speed, hold: how.long };
        let now = Instant::now();
        let n = Now { number: self.numbers, piece: to, place, told: (place.base(), now) };
        self.next = Some((n, now + Duration::from_secs_f64((out - t).max(0.0) + 5.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::{
            tests::{many, rig_of},
            *,
        },
        *,
    };
    use crate::{engine::fake::output_at, testserver::wait_for};

    #[test]
    fn time_in_a_song_that_came_in_faster() {
        let p = Place { into: 40.0, speed: 1.06, hold: 4.0 };
        assert!((p.at(4.0).0 - 44.24).abs() < 1e-9);
        // Once at its own speed it is where the engine says.
        assert!((p.at(20.0).0 - (p.base() + 20.0)).abs() < 1e-9 && p.at(20.0).1 == 1.0);
        for t in [0.0, 3.0, 7.5, 30.0] {
            assert!((p.when(p.at(t).0) - t).abs() < 1e-6, "{t}");
        }
    }

    #[test]
    fn the_songs_follow_the_cards_and_the_users_own_waits() {
        let r = rig_of("beat-120.webm", 90, SavedState::default());
        r.p.play_all(many("x"), 0);
        wait_for("the music", || r.playing(&"x".repeat(11)));
        let queue = r.p.queue();
        let heard = Arc::new(Mutex::new(String::new()));
        let h = heard.clone();
        let tells = Box::new(move |t: Option<&Track>| h.lock().unwrap().push_str(t.map_or("-", |t| &t.video_id[..1])));
        r.p.open_score(many("aab"), 0, output_at(r.card.clone(), 1.0), Default::default(), tells);
        wait_for("the music", || *heard.lock().unwrap() == "a" && r.p.behind().is_some_and(|b| b.1));
        assert!(!r.p.snapshot().playing);
        // The same song goes on, and another one comes in soon.
        r.p.turn_score(1, Duration::ZERO);
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(*heard.lock().unwrap(), "a");
        r.p.turn_score(2, Duration::from_secs(3));
        std::thread::sleep(Duration::from_millis(1000));
        assert_eq!(*heard.lock().unwrap(), "a", "not before the card comes");
        wait_for("the music", || *heard.lock().unwrap() == "ab");
        // It stands still with the card, and goes on with it.
        r.p.hold_score(true);
        wait_for("the music", || r.p.behind().is_some_and(|b| !b.1));
        r.p.hold_score(false);
        wait_for("the music", || r.p.behind().is_some_and(|b| b.1));
        // The pause key means this music.
        r.p.pause();
        wait_for("the music", || r.p.behind().is_some_and(|b| !b.1));
        r.p.play();
        wait_for("the music", || r.p.behind().is_some_and(|b| b.1));
        assert!(!r.p.snapshot().playing);
        r.p.close_score();
        wait_for("the music", || r.p.snapshot().playing);
        assert_eq!((r.p.queue(), r.now()), (queue, "x".repeat(11)));
    }

    #[test]
    fn what_cannot_be_played_leaves_the_users_own_alone() {
        let r = rig_of("tone.webm", 12, SavedState::default());
        r.p.play_all(many("x"), 0);
        wait_for("the music", || r.playing(&"x".repeat(11)));
        // It is too short.
        let (tell, told) = channel();
        let tells = Box::new(move |t: Option<&Track>| tell.send(t.is_none()).unwrap());
        r.p.open_score(many("ab"), 0, output_at(r.card.clone(), 1.0), Default::default(), tells);
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(told.try_iter().collect::<Vec<_>>(), [true], "it is said, and once");
        assert!(r.p.behind().is_none() && r.p.snapshot().playing);
    }
}
