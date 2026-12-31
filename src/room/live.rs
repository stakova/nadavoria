//! The room that is open: one thread that talks to the pipe, keeps a friend's player with the host's, and hands the
//! room on when a host goes. Without a room there is no thread and no connection.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::Duration,
};

use super::{
    Clock, Do, Follow, Micros, Place, ask_again,
    link::{Heard, Key, Link, No},
    say::{self, AHEAD, Greeting, How, Knock, PEOPLE, Person, Say, Secret, Song, Wish},
};
use crate::{
    blend::Blend,
    engine::now_us,
    log,
    net::Http,
    player::{Aim, Look, Player, Tell},
};

/// Where rooms are. `NADAVORIA_ROOMS` names another place, to try things out; a phone gets it when it is built.
const PIPE: &str = "wss://rooms.fireis.my.id/";
/// What an invite begins with; the code follows.
pub const INVITE: &str = "https://rooms.fireis.my.id/";

const LOOK: Duration = Duration::from_millis(20);
/// The host tells its place again once friends would be this wrong about it, in seconds.
const WRONG: f64 = 0.010;
/// Answers to wait for before the first song.
const ENOUGH: u32 = 3;
/// A friend this close is in step, in seconds.
const NEAR: f64 = 0.1;
const S: Micros = 1_000_000;
/// The host sends more songs when friends know fewer than this, but not at the seam of two.
const FEW: usize = 50;
const SETTLED: Micros = 5 * S;
/// Changes of who is there are told together.
const GATHER: Micros = S / 4;
/// A song that did not load is tried again after this.
const AGAIN: Micros = 10 * S;
/// How long the pipe keeps looking for a new host, and how long to try to reach it at all.
const NO_ROOM: Micros = 45 * S;
const NO_PIPE: Micros = 600 * S;
/// After this long without a connection, the window says so.
const NOTICE: Micros = 3 * S;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Phase {
    #[default]
    Off,
    /// A room is being opened.
    Opening,
    /// A room with this code is being looked for.
    Looking,
    /// It is there, and nobody has said yes yet.
    Found,
    In,
}

/// What the window shows of the room.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct View {
    pub phase: Phase,
    /// This app is the host.
    pub leads: bool,
    pub code: String,
    /// This one's number among `people`.
    pub me: u16,
    pub people: Vec<Person>,
    /// Friends may skip and seek.
    pub free: bool,
    /// Discord may name the host.
    pub named: bool,
    /// What plays there, before joining.
    pub song: Option<Song>,
    /// Why there is no room.
    pub trouble: String,
    /// The app is too old for that room.
    pub old: bool,
    /// The connection is lost.
    pub lost: bool,
    /// What this friend added last, as long as it can be taken back.
    pub undo: Vec<String>,
}

enum Order {
    Join(String),
    Leave,
    /// The app ends.
    Quit(Sender<()>),
    Free(bool),
    /// `Room::named` changed.
    Named,
    Remove(u16),
    Undo,
    KeepAdded,
    Player(Tell),
}

pub struct Room {
    http: Arc<Http>,
    url: String,
    player: Arc<Player>,
    view: Mutex<View>,
    /// The way to the room's thread. The number is another one for each: an older thread is on its way out.
    to: Mutex<(u64, Option<Sender<Order>>)>,
    /// Discord may name this one as the host. It is about the person, so it outlasts a room.
    named: AtomicBool,
    changed: Box<dyn Fn() + Send + Sync>,
}

impl Room {
    /// `changed` is called on any thread after something in the view changed.
    pub fn new(http: Arc<Http>, player: Arc<Player>, changed: Box<dyn Fn() + Send + Sync>) -> Arc<Room> {
        let url =
            std::env::var("NADAVORIA_ROOMS").unwrap_or_else(|_| option_env!("NADAVORIA_ROOMS").unwrap_or(PIPE).into());
        Room::at(url, http, player, changed)
    }

    fn at(url: String, http: Arc<Http>, player: Arc<Player>, changed: Box<dyn Fn() + Send + Sync>) -> Arc<Room> {
        Arc::new(Room {
            http,
            url,
            player,
            view: Mutex::default(),
            to: Mutex::default(),
            named: AtomicBool::new(false),
            changed,
        })
    }

    pub fn view(&self) -> View {
        self.view.lock().unwrap().clone()
    }

    /// Opens a room, and is its host.
    pub fn open(self: &Arc<Self>, name: &str) {
        self.begin(Phase::Opening, Role::Host(Box::default()), name, String::new());
    }

    /// Looks into the room with this code. Nothing changes here until `join`.
    pub fn look(self: &Arc<Self>, code: &str) {
        self.begin(Phase::Looking, Role::Friend(Box::default()), "", code.into());
    }

    fn begin(self: &Arc<Self>, phase: Phase, role: Role, name: &str, code: String) {
        let mut to = self.to.lock().unwrap();
        if self.view().phase == Phase::In {
            return;
        }
        // One that was only looked into goes away by itself: nobody listens to its view any more.
        if let Some(old) = to.1.take() {
            let _ = old.send(Order::Leave);
        }
        let (sender, orders) = channel();
        *to = (to.0 + 1, Some(sender.clone()));
        let id = to.0;
        *self.view.lock().unwrap() = View { phase, code: code.clone(), ..View::default() };
        drop(to);
        let now = now_us();
        let work = Work {
            room: self.clone(),
            id,
            orders,
            to: sender,
            link: None,
            dial: None,
            tries: 0,
            lost_at: now,
            dial_at: now,
            name: say::name(name),
            code,
            key: None,
            role,
            shown: View::default(),
        };
        if let Err(e) = std::thread::Builder::new().name("room".into()).spawn(move || work.run()) {
            log::line(&format!("no thread for the room: {e}"));
            *self.view.lock().unwrap() = View { trouble: REACH.into(), ..View::default() };
        }
        (self.changed)();
    }

    fn order(&self, o: Order) {
        if let Some(to) = &self.to.lock().unwrap().1 {
            let _ = to.send(o);
        }
    }

    pub fn join(&self, name: &str) {
        self.order(Order::Join(say::name(name)));
    }

    /// The host ends the room; a friend only goes.
    pub fn leave(&self) {
        self.order(Order::Leave);
    }

    pub fn set_free(&self, on: bool) {
        self.order(Order::Free(on));
    }

    pub fn set_named(&self, on: bool) {
        self.named.store(on, Relaxed);
        self.order(Order::Named);
    }

    pub fn remove(&self, friend: u16) {
        self.order(Order::Remove(friend));
    }

    /// Takes back what this friend added last.
    pub fn undo(&self) {
        self.order(Order::Undo);
    }

    /// It is too late for that.
    pub fn keep_added(&self) {
        self.order(Order::KeepAdded);
    }

    /// The app ends: a host leaves the room to the next.
    pub fn quit(&self) {
        let (done, wait) = channel();
        self.order(Order::Quit(done));
        // With no room open the sender is gone at once.
        let _ = wait.recv_timeout(Duration::from_secs(1));
    }

    /// Forgets why there is no room.
    pub fn dismiss(&self) {
        let mut v = self.view.lock().unwrap();
        if v.phase == Phase::Off {
            *v = View::default();
        }
    }
}

const REACH: &str = "Rooms can't be reached right now. Your music plays on.";
const NO_CODE: &str = "No room has this code. Ask for a new invite.";
const OLD: &str = "Update Nadavoria to join this room.";

/// One friend, as the host's app knows it.
#[derive(Default)]
struct Guest {
    secret: Option<Secret>,
    /// Once it takes part.
    name: Option<String>,
    how: How,
}

#[derive(Default)]
struct Host {
    friends: BTreeMap<u16, Guest>,
    free: bool,
    /// The songs that friends know, and which of them plays.
    list: u32,
    songs: Vec<Song>,
    cur: usize,
    /// What the player looked like when they were put together.
    mark: Option<((u64, u64), u64)>,
    since: Micros,
    /// There are more to send, soon.
    more: bool,
    told: Option<Place>,
    /// What was found out about songs, by their id.
    cuts: HashMap<String, Vec<(f64, f64)>>,
    overs: HashMap<String, Blend>,
    /// When to tell who is there.
    people_at: Option<Micros>,
    how: How,
}

#[derive(Default)]
struct Friend {
    secret: Option<Secret>,
    knock: Option<Knock>,
    clock: Clock,
    follow: Follow,
    asked: u32,
    answers: u32,
    ask_at: Micros,
    list: u32,
    songs: Vec<Song>,
    now: Option<(usize, Place)>,
    joined: bool,
    /// The player was told to play what the room plays.
    on: bool,
    /// The place where it was told to wait.
    held: Option<(u32, usize, f64)>,
    tried_at: Micros,
    how: How,
}

enum Role {
    Host(Box<Host>),
    Friend(Box<Friend>),
}

/// The thread is over; with a word for the user, if there is one.
struct End(&'static str);
type Go = std::result::Result<(), End>;

struct Work {
    room: Arc<Room>,
    id: u64,
    orders: Receiver<Order>,
    to: Sender<Order>,
    link: Option<Link>,
    /// A connection on its way.
    dial: Option<Receiver<std::result::Result<Link, No>>>,
    tries: u32,
    lost_at: Micros,
    dial_at: Micros,
    name: String,
    code: String,
    key: Option<Key>,
    role: Role,
    shown: View,
}

impl Work {
    fn run(mut self) {
        let End(why) = loop {
            if let Err(end) = self.turn() {
                break end;
            }
        };
        let was_in = self.shown.phase == Phase::In;
        if was_in {
            self.room.player.leave_room();
        }
        let mut to = self.room.to.lock().unwrap();
        // Another one may have begun already.
        if to.0 == self.id {
            to.1 = None;
            let trouble = if was_in { "" } else { why };
            *self.view() =
                View { trouble: trouble.into(), old: why == OLD, code: self.code.clone(), ..View::default() };
            drop(to);
            if was_in && !why.is_empty() {
                self.room.player.say(why);
            }
            (self.room.changed)();
        }
    }

    fn view(&self) -> MutexGuard<'_, View> {
        self.room.view.lock().unwrap()
    }

    fn turn(&mut self) -> Go {
        let heard = match &mut self.link {
            Some(l) => l.listen(LOOK),
            None => {
                self.dial()?;
                match self.orders.recv_timeout(LOOK) {
                    Ok(o) => self.obey(o)?,
                    Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
                }
                Ok(None)
            }
        };
        match heard {
            Ok(Some(h)) => self.hear(h)?,
            Ok(None) => {}
            Err(_) => self.lose(),
        }
        while let Ok(o) = self.orders.try_recv() {
            self.obey(o)?;
        }
        match &mut self.role {
            Role::Host(_) => self.lead(None),
            Role::Friend(_) => self.keep_up(None),
        }
        self.show();
        Ok(())
    }

    fn lose(&mut self) {
        if self.link.take().is_some() {
            log::line("room: the connection was lost");
            (self.tries, self.lost_at, self.dial_at) = (0, now_us(), now_us() + S / 2);
        }
    }

    /// Connects, and again when that failed.
    fn dial(&mut self) -> Go {
        let now = now_us();
        let Some(coming) = &self.dial else {
            if now >= self.dial_at {
                let (tell, coming) = channel();
                let (room, code, key) = (self.room.clone(), self.code.clone(), self.key.clone());
                let host = matches!(self.role, Role::Host(_));
                let connect = move || {
                    let _ = tell.send(if host {
                        Link::open(&room.http, &room.url, key.as_ref())
                    } else {
                        Link::join(&room.http, &room.url, &code)
                    });
                };
                if std::thread::Builder::new().name("room-link".into()).spawn(connect).is_ok() {
                    self.dial = Some(coming);
                }
                self.tries += 1;
                self.dial_at = now + S * (1 << self.tries.min(4)).min(15);
            }
            return Ok(());
        };
        let Ok(got) = coming.try_recv() else { return Ok(()) };
        self.dial = None;
        // Until somebody is in, a failure is the end; after that it may pass.
        let (first, gone) = (self.shown.phase != Phase::In, now - self.lost_at);
        match got {
            Ok(link) => self.linked(link),
            Err(No::Code) if first => return Err(End(NO_CODE)),
            Err(No::Full) if first => return Err(End("This room is full.")),
            Err(No::Wait) if first => return Err(End("Too many wrong codes. Try again in a minute.")),
            Err(No::Reach) if first => return Err(End(REACH)),
            Err(No::Taken) => return Err(End("The room went on without you.")),
            Err(No::Code | No::Full) if gone > NO_ROOM => {
                return Err(End("The room ended. Your own queue is back."));
            }
            Err(_) if gone > NO_PIPE => return Err(End("The connection to the room was lost.")),
            Err(_) => {}
        }
        Ok(())
    }

    fn linked(&mut self, link: Link) {
        let here = link.here.clone();
        self.link = Some(link);
        match &mut self.role {
            Role::Host(h) => {
                if let Some(key) = self.link.as_ref().and_then(|l| l.key.clone()) {
                    self.code = key.code.clone();
                    self.key = Some(key);
                }
                h.friends = here.into_iter().map(|n| (n, Guest::default())).collect();
                h.people_at = Some(now_us());
                if self.shown.phase != Phase::In {
                    self.room.player.open_room(teller(&self.to));
                    self.shown.phase = Phase::In;
                }
            }
            Role::Friend(_) => self.greet(),
        }
    }

    /// A friend's first words to a host, whose clock and keys are new to it.
    fn greet(&mut self) {
        let Role::Friend(f) = &mut self.role else { return };
        let (knock, words) = say::knock();
        **f = Friend {
            knock: Some(knock),
            // The music goes on as it is until the host says something.
            songs: std::mem::take(&mut f.songs),
            follow: std::mem::take(&mut f.follow),
            list: f.list,
            joined: f.joined,
            on: f.on,
            how: f.how,
            ..Friend::default()
        };
        let sent = self.link.as_mut().map(|l| {
            if f.joined {
                l.take_part()?;
            }
            l.say(0, &words)
        });
        if matches!(sent, Some(Err(_))) {
            self.lose();
        }
    }

    /// A friend says it to the host.
    fn say(&mut self, what: &Say) {
        let (Role::Friend(f), Some(link)) = (&mut self.role, &mut self.link) else { return };
        let Some(secret) = &mut f.secret else { return };
        if link.say(0, &secret.seal(what)).is_err() {
            self.lose();
        }
    }

    /// The host says it to one friend, or to all with 0.
    fn tell(&mut self, to: u16, what: &Say) {
        let (Role::Host(h), Some(link)) = (&mut self.role, &mut self.link) else { return };
        let mut fine = true;
        for (n, g) in h.friends.iter_mut().filter(|(n, _)| to == 0 || **n == to) {
            if let Some(secret) = &mut g.secret {
                fine &= link.say(*n, &secret.seal(what)).is_ok();
            }
        }
        if !fine {
            self.lose();
        }
    }

    fn hear(&mut self, what: Heard) -> Go {
        // Before anything else, for the clocks.
        let at = now_us();
        match (what, &mut self.role) {
            (Heard::Came(n), Role::Host(h)) => _ = h.friends.insert(n, Guest::default()),
            (Heard::Left(n), Role::Host(h)) => {
                if h.friends.remove(&n).is_some_and(|g| g.name.is_some()) {
                    h.people_at.get_or_insert(at + GATHER);
                }
            }
            (Heard::Code(code), Role::Host(h)) => {
                h.people_at = Some(at);
                self.code = code;
                self.key = self.link.as_ref().and_then(|l| l.key.clone());
            }
            (Heard::Said(n, bytes), Role::Host(_)) => self.hear_friend(n, &bytes, at),
            (Heard::Host(here), Role::Friend(f)) => {
                let (now, ahead) = (f.now, f.clock.ahead(at));
                self.take_over(here, now.zip(ahead));
            }
            (Heard::New, Role::Friend(_)) => self.greet(),
            (Heard::Said(_, bytes), Role::Friend(f)) => {
                if let Some(knock) = f.knock.take_if(|_| say::is_knock(&bytes)) {
                    match knock.answered(&bytes) {
                        Some(Greeting::In(secret)) => {
                            f.secret = Some(secret);
                            let how = f.how;
                            if f.joined {
                                self.say(&Say::Hello(self.name.clone()));
                                self.say(&Say::How(how));
                            }
                        }
                        Some(Greeting::Newer) => return Err(End(OLD)),
                        Some(Greeting::Older) => {
                            return Err(End("The host has an older Nadavoria. Ask them to update it."));
                        }
                        None => self.lose(),
                    }
                } else if let Some(said) = f.secret.as_mut().and_then(|s| s.open(&bytes)) {
                    self.hear_host(said, at)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    // The host.

    fn hear_friend(&mut self, n: u16, bytes: &[u8], at: Micros) {
        let Role::Host(h) = &mut self.role else { return };
        if !h.friends.contains_key(&n) && h.friends.len() >= PEOPLE {
            return;
        }
        let guest = h.friends.entry(n).or_default();
        if say::is_knock(bytes) {
            let Some((answer, secret)) = say::let_in(bytes) else { return };
            guest.secret = secret;
            if self.link.as_mut().is_some_and(|l| l.say(n, &answer).is_err()) {
                return self.lose();
            }
            let songs = Say::Songs { list: h.list, songs: h.songs.clone() };
            let now = h.told.map(|place| Say::Now { list: h.list, song: h.cur, place });
            let people = self.people();
            self.tell(n, &songs);
            self.tell(n, &people);
            now.into_iter().for_each(|now| self.tell(n, &now));
            return;
        }
        let Some(said) = guest.secret.as_mut().and_then(|s| s.open(bytes)) else { return };
        match said {
            Say::Ask(asked) => self.tell(n, &Say::Answer { asked, got: at, sent: now_us() }),
            Say::Hello(name) => {
                let taken = |name: &str| {
                    name == self.name || h.friends.iter().any(|(k, g)| *k != n && g.name.as_deref() == Some(name))
                };
                // Two of the same name could take out each other's songs.
                let own = (2..).map(|k| format!("{} {k}", name.chars().take(20).collect::<String>().trim_end()));
                let name = std::iter::once(name.clone()).chain(own).find(|n| !taken(n)).expect("numbers do not end");
                h.friends.entry(n).or_default().name = Some(name);
                h.people_at.get_or_insert(at + GATHER);
            }
            Say::How(how) => {
                guest.how = how;
                h.people_at.get_or_insert(at + GATHER);
            }
            Say::Wish(wish) => {
                if let Some(name) = &guest.name
                    && let Some(news) = self.room.player.grant(name, wish, h.free)
                {
                    self.room.player.hint(&news);
                }
            }
            _ => {}
        }
    }

    fn people(&self) -> Say {
        let Role::Host(h) = &self.role else { unreachable!("only a host says who is there") };
        let me = Person { n: 0, name: self.name.clone(), how: h.how };
        let friend = |(n, g): (&u16, &Guest)| Some(Person { n: *n, name: g.name.clone()?, how: g.how });
        let people = std::iter::once(me).chain(h.friends.iter().filter_map(friend)).take(PEOPLE).collect();
        Say::People { code: self.code.clone(), free: h.free, named: self.room.named.load(Relaxed), people }
    }

    /// Tells the friends what plays and what follows, when that is no longer what they know.
    fn lead(&mut self, heard: Option<(u64, f64, Micros)>) {
        let look = self.room.player.look();
        self.list_songs(&look);
        let Role::Host(h) = &mut self.role else { return };
        let now = now_us();
        let place = match heard {
            // What was on its way when a pause came would send the friends on again.
            Some((generation, at, when)) if look.sounding && generation == look.generation => {
                Some(Place { at, time: when, playing: true })
                    .filter(|p| h.told.is_none_or(|t| !t.playing || (t.at(p.time) - p.at).abs() > WRONG))
            }
            _ if look.sounding || look.index.is_none() => None,
            _ => Some(Place { at: look.position, time: now, playing: false })
                .filter(|p| h.told.is_none_or(|t| t.playing || (t.at - p.at).abs() > 0.5)),
        };
        let how = if look.playing { How::InStep } else { How::Paused };
        if how != h.how {
            h.how = how;
            h.people_at.get_or_insert(now + GATHER);
        }
        let people = h.people_at.take_if(|t| *t <= now).is_some();
        if let Some(place) = place {
            h.told = Some(place);
            let what = Say::Now { list: h.list, song: h.cur, place };
            self.tell(0, &what);
        }
        if people {
            let what = self.people();
            self.tell(0, &what);
            if let Say::People { people, free, named, .. } = what {
                self.news(&people);
                (self.shown.people, self.shown.free, self.shown.named) = (people, free, named);
            }
        }
    }

    fn list_songs(&mut self, look: &Look) {
        let Role::Host(h) = &mut self.role else { return };
        let now = now_us();
        let mark = (look.mark, look.generation);
        let settled = now - h.since > SETTLED;
        if h.mark == Some(mark) && !(h.more && settled) {
            return;
        }
        let ahead: Vec<Song> = self.room.player.ahead(AHEAD).iter().map(Song::of).collect();
        let moved = h.mark.is_some_and(|m| m.1 != look.generation);
        let next = h.cur + usize::from(moved);
        let rest = h.songs.get(next..).unwrap_or_default();
        let same = |a: &Song, b: &Song| (&a.id, &a.by) == (&b.id, &b.by);
        let fits = !rest.is_empty() && rest.len() <= ahead.len() && rest.iter().zip(&ahead).all(|(a, b)| same(a, b));
        h.mark = Some(mark);
        if moved {
            (h.since, h.told) = (now, None);
        }
        h.more = rest.len() < ahead.len().min(FEW);
        if fits && (!h.more || now - h.since <= SETTLED) {
            h.cur = next;
            return;
        }
        h.more = false;
        h.cuts.retain(|id, _| ahead.iter().any(|s| s.id == *id));
        h.overs.retain(|id, _| ahead.iter().any(|s| s.id == *id));
        let known = |mut s: Song| {
            (s.cuts, s.over) = (h.cuts.get(&s.id).cloned().unwrap_or_default(), h.overs.get(&s.id).copied());
            s
        };
        h.songs = ahead.into_iter().map(known).collect();
        (h.list, h.cur, h.told) = (h.list.wrapping_add(1), 0, None);
        let what = Say::Songs { list: h.list, songs: h.songs.clone() };
        self.tell(0, &what);
    }

    /// The host found out something about a song that friends know.
    fn about(&mut self, id: &str, set: impl Fn(&mut Song)) {
        let Role::Host(h) = &mut self.role else { return };
        let mut one = None;
        for s in h.songs.iter_mut().filter(|s| s.id == id) {
            let before = s.clone();
            set(s);
            one = Some(s.clone()).filter(|s| *s != before).or(one);
        }
        if let Some(s) = one {
            self.tell(0, &Say::About(s));
        }
    }

    /// The host is gone, and this friend is it now. The music goes on.
    fn take_over(&mut self, here: Vec<u16>, place: Option<((usize, Place), Micros)>) {
        let look = self.room.player.look();
        // It is heard where the room is, also when this friend had paused for itself: the others go on.
        if let Some(((song, place), ahead)) = place
            && (look.away || look.idle)
            && place.playing
        {
            self.room.player.go(song, Aim { place, ahead, further: 0.0 });
        }
        self.room.player.lead_room();
        let was = self.shown.people.first().map(|p| p.name.clone()).unwrap_or_default();
        let friends = here.into_iter().map(|n| (n, Guest::default())).collect();
        self.role = Role::Host(Box::new(Host {
            friends,
            free: self.shown.free,
            people_at: Some(now_us() + S),
            ..Host::default()
        }));
        if let Some(key) = self.link.as_ref().and_then(|l| l.key.clone()) {
            self.code = key.code.clone();
            self.key = Some(key);
        }
        // Nobody joined or left but the host, and that is said here.
        self.shown.people.clear();
        self.room.player.hint(&format!("{was} left. You are the host now."));
    }

    // A friend.

    fn hear_host(&mut self, said: Say, at: Micros) -> Go {
        let Role::Friend(f) = &mut self.role else { return Ok(()) };
        match said {
            Say::Answer { asked, got, sent } => {
                f.clock.answer(asked, (got, sent), at);
                f.answers += 1;
            }
            Say::Songs { list, songs } => {
                (f.list, f.now) = (list, None);
                if f.joined {
                    f.on &= self.room.player.room_songs(songs.clone());
                    f.held = None;
                }
                f.songs = songs;
            }
            Say::About(song) => {
                for s in f.songs.iter_mut().filter(|s| s.id == song.id) {
                    (s.cuts, s.over) = (song.cuts.clone(), song.over);
                }
                self.room.player.room_about(song);
            }
            Say::Now { list, song, place } if list == f.list && song < f.songs.len() => f.now = Some((song, place)),
            Say::People { code, free, named, people } => {
                self.code = code;
                self.room.player.room_rules(&people[0].name, free);
                if f.joined {
                    self.news(&people);
                } else {
                    self.shown.phase = Phase::Found;
                }
                (self.shown.people, self.shown.free, self.shown.named) = (people, free, named);
            }
            Say::Out => return Err(End("You are not in the room any more. Your own queue is back.")),
            Say::Over => return Err(End("The room ended. Your own queue is back.")),
            _ => {}
        }
        Ok(())
    }

    /// Keeps the player where the room is.
    fn keep_up(&mut self, heard: Option<(usize, f64, Micros)>) {
        let now = now_us();
        let Role::Friend(f) = &mut self.role else { return };
        if f.secret.is_some() && now >= f.ask_at {
            f.asked += 1;
            f.ask_at = now + ask_again(f.asked);
            self.say(&Say::Ask(now_us()));
        }
        let Role::Friend(f) = &mut self.role else { return };
        let ready = f.joined && f.answers >= ENOUGH;
        let (Some((song, place)), Some(ahead), true) = (f.now, f.clock.ahead(now), ready) else { return };
        let player = &self.room.player;
        let look = player.look();
        let mut how = f.how;
        if look.away {
            (how, f.on) = (How::Paused, false);
        } else if !place.playing {
            let here = (f.list, song, place.at);
            if f.held != Some(here) {
                player.hold(song, place.at);
                (f.held, f.on) = (Some(here), false);
            }
            how = How::InStep;
        } else {
            f.held = None;
            // A song that ended a little sooner here, or did not load.
            let quiet = f.on && look.idle && !look.barred && now - f.tried_at > AGAIN;
            let over = look.duration > 0.0 && place.at(now + ahead) > look.duration;
            let next = look.idle && look.index != Some(song);
            if !f.on || next || quiet && !over || f.follow.elsewhere(look.index, song, now) {
                player.go(song, Aim { place, ahead, further: f.follow.jump(now) });
                (f.on, f.tried_at, how) = (true, now, How::Joining);
            } else if let Some((index, at, when)) = heard
                && index == song
            {
                let off = at - place.at(when + ahead);
                match f.follow.look(off, when) {
                    Do::Nothing => {}
                    Do::Bend(by) => player.bend(by),
                    Do::Jump(further) => player.go(song, Aim { place, ahead, further }),
                }
                if off.abs() < NEAR {
                    how = How::InStep;
                }
            }
        }
        if how != f.how {
            f.how = how;
            self.say(&Say::How(how));
        }
    }

    // Both.

    /// Says who came and went since the last time.
    fn news(&mut self, people: &[Person]) {
        let old = &self.shown.people;
        let (Some(host), Some(was)) = (people.first(), old.first()) else { return };
        let missing = |from: &[Person], of: &[Person]| -> Vec<String> {
            from.iter().filter(|p| of.iter().all(|o| o.name != p.name)).map(|p| p.name.clone()).collect()
        };
        let (came, left) = (missing(people, old), missing(old, people));
        let said = match (&came[..], &left[..]) {
            _ if host.name != was.name => format!("{} left. {} is the host now.", was.name, host.name),
            ([], []) => return,
            ([one], []) if *one == self.name => return,
            ([one], _) => format!("{one} is listening too."),
            ([], [one]) => format!("{one} left."),
            ([], more) => format!("{} left.", more.join(", ")),
            (more, _) => format!("{} are listening too.", more.join(", ")),
        };
        self.room.player.hint(&said);
    }

    fn obey(&mut self, o: Order) -> Go {
        match o {
            Order::Join(name) => {
                let Role::Friend(f) = &mut self.role else { return Ok(()) };
                if f.joined || self.shown.phase != Phase::Found {
                    return Ok(());
                }
                (f.joined, self.name, self.shown.phase) = (true, name.clone(), Phase::In);
                let host = self.shown.people.first().map(|p| p.name.clone()).unwrap_or_default();
                self.room.player.enter_room(teller(&self.to), &host, self.shown.free);
                self.room.player.room_songs(f.songs.clone());
                if self.link.as_mut().is_some_and(|l| l.take_part().is_err()) {
                    self.lose();
                }
                self.say(&Say::Hello(name));
            }
            Order::Leave | Order::Player(Tell::Leave) => {
                if matches!(self.role, Role::Host(_)) {
                    self.tell(0, &Say::Over);
                    let _ = self.link.as_mut().map(Link::end);
                }
                return Err(End(""));
            }
            Order::Quit(done) => {
                if matches!(self.role, Role::Host(_)) {
                    let _ = self.link.as_mut().map(Link::hand_over);
                }
                let _ = done.send(());
                return Err(End(""));
            }
            Order::Free(on) => {
                if let Role::Host(h) = &mut self.role {
                    (h.free, h.people_at) = (on, Some(now_us()));
                    self.shown.free = on;
                }
            }
            Order::Named => {
                if let Role::Host(h) = &mut self.role {
                    h.people_at = Some(now_us());
                }
            }
            Order::Remove(n) => {
                self.tell(n, &Say::Out);
                if let (Role::Host(h), Some(link)) = (&mut self.role, &mut self.link) {
                    h.friends.remove(&n);
                    h.people_at = Some(now_us());
                    if link.put_out(n).is_err() {
                        self.lose();
                    }
                }
            }
            Order::Undo => {
                let ids = std::mem::take(&mut self.shown.undo);
                if !ids.is_empty() {
                    self.say(&Say::Wish(Wish::Take(ids)));
                    self.room.player.hint("Taken back.");
                }
            }
            Order::KeepAdded => self.shown.undo.clear(),
            Order::Player(tell) => self.told(tell),
        }
        Ok(())
    }

    fn told(&mut self, what: Tell) {
        match (what, &mut self.role) {
            (Tell::Heard { generation, at, when, .. }, Role::Host(_)) => self.lead(Some((generation, at, when))),
            (Tell::Heard { index, at, when, .. }, Role::Friend(_)) => self.keep_up(Some((index, at, when))),
            (Tell::Cuts(id, cuts), Role::Host(h)) => {
                h.cuts.insert(id.clone(), cuts.clone());
                self.about(&id, |s| s.cuts = cuts.clone());
            }
            (Tell::Over(id, how), Role::Host(h)) => {
                h.overs.insert(id.clone(), how);
                self.about(&id, |s| s.over = Some(how));
            }
            (Tell::Wish(wish), Role::Friend(_)) => {
                if let Wish::Add(songs) = &wish {
                    self.shown.undo = songs.iter().map(|s| s.id.clone()).collect();
                }
                self.say(&Say::Wish(wish));
            }
            (Tell::Back, Role::Friend(f)) => f.on = false,
            _ => {}
        }
    }

    /// Brings the view up to date.
    fn show(&mut self) {
        let v = &mut self.shown;
        let lost = self.link.is_none() && v.phase == Phase::In && now_us() - self.lost_at > NOTICE;
        (v.leads, v.lost) = (matches!(self.role, Role::Host(_)), lost);
        v.me = self.link.as_ref().filter(|_| !v.leads).map_or(if v.leads { 0 } else { v.me }, |l| l.number);
        if v.code != self.code {
            v.code = self.code.clone();
        }
        if v.phase == Phase::Off {
            v.phase = if v.leads { Phase::Opening } else { Phase::Looking };
        }
        let song = match &self.role {
            Role::Friend(f) if !f.joined => f.songs.get(f.now.map_or(0, |n| n.0)),
            _ => None,
        };
        if v.song.as_ref() != song {
            v.song = song.cloned();
        }
        let to = self.room.to.lock().unwrap();
        let mut now = self.room.view.lock().unwrap();
        if to.0 == self.id && *now != *v {
            *now = v.clone();
            drop((to, now));
            (self.room.changed)();
        }
    }
}

fn teller(to: &Sender<Order>) -> Box<dyn Fn(Tell) + Send> {
    let to = to.clone();
    Box::new(move |t| drop(to.send(Order::Player(t))))
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader},
        process::{Child, Command, Stdio},
        sync::OnceLock,
    };

    use super::*;
    use crate::{
        player::tests::{Rig, many, rig_of},
        store::SavedState,
        testserver::wait_for,
    };

    /// The pipe itself, on this computer.
    struct Pipe(Child, String);
    impl Drop for Pipe {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    fn pipe(address: &str) -> Pipe {
        static BUILT: OnceLock<()> = OnceLock::new();
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/pipe");
        BUILT.get_or_init(|| {
            let done = Command::new(env!("CARGO")).args(["build", "--locked", "-q"]).current_dir(folder).status();
            assert!(done.unwrap().success());
        });
        let program = format!("{folder}/target/debug/nadavoria-pipe{}", std::env::consts::EXE_SUFFIX);
        let mut child = Command::new(program).arg(address).stdout(Stdio::piped()).spawn().unwrap();
        let mut said = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut said).unwrap();
        Pipe(child, said.trim().rsplit(' ').next().unwrap().into())
    }

    /// An app without a window, with a queue of its own.
    struct App {
        rig: Rig,
        room: Arc<Room>,
    }
    fn app(pipe: &Pipe, own: &str) -> App {
        let mut saved = SavedState { position_s: 3.0, ..SavedState::default() };
        saved.queue.set(many(own), 1);
        // A long song: on a busy computer a short one is over before a test is done with it.
        let rig = rig_of("beat-120.webm", 90, saved);
        let http = Arc::new(Http::new(None).unwrap());
        let room = Room::at(format!("ws://{}/", pipe.1), http, rig.p.clone(), Box::new(|| {}));
        App { rig, room }
    }
    impl App {
        fn host(pipe: &Pipe, own: &str) -> App {
            let a = app(pipe, own);
            a.room.open("Rafi");
            wait_for("the room", || a.room.view().phase == Phase::In && !a.room.view().code.is_empty());
            a
        }
        fn friend(pipe: &Pipe, own: &str, host: &App, name: &str) -> App {
            let a = app(pipe, own);
            a.room.look(&host.room.view().code);
            wait_for("somebody to ask", || a.room.view().phase == Phase::Found);
            assert!(!a.rig.p.snapshot().playing, "nothing changes before joining");
            a.room.join(name);
            a
        }
        fn queue(&self) -> String {
            self.rig.p.queue().iter().map(|t| &t.video_id[..1]).collect()
        }
        fn plays(&self) -> String {
            let s = self.rig.p.snapshot();
            s.track.filter(|_| s.playing && !s.buffering).map(|t| t.video_id[..1].into()).unwrap_or_default()
        }
        fn how(&self, name: &str) -> Option<How> {
            self.room.view().people.iter().find(|p| p.name == name).map(|p| p.how)
        }
        fn in_step(&self, with: &App, name: &str) {
            // What the players say is up to a quarter of a second old. After a jump the host's says so before it is
            // heard, and only then does the room hear of it.
            let off = || self.rig.p.snapshot().position_s - with.rig.p.snapshot().position_s;
            wait_for("being in step", || {
                let same = self.plays() != "" && self.plays() == with.plays() && off().abs() < 0.4;
                same && with.how(name) == Some(How::InStep)
            });
        }
    }

    #[test]
    fn a_friend_hears_what_the_host_plays() {
        let pipe = pipe("127.0.0.1:0");
        let rafi = App::host(&pipe, "ab");
        rafi.rig.p.play_all(many("cde"), 0);
        wait_for("music", || rafi.plays() == "c");
        let sinta = App::friend(&pipe, "xyz", &rafi, "Sinta");
        sinta.in_step(&rafi, "Sinta");
        assert_eq!(sinta.queue(), "cde");
        assert_eq!(sinta.rig.p.saved().queue.current().unwrap().video_id, "yyyyyyyyyyy", "kept, also when it crashes");

        // Only the host picks, until it says otherwise.
        sinta.rig.p.next();
        assert_eq!(sinta.rig.p.snapshot().message, "Rafi picks the music.");
        rafi.room.set_free(true);
        wait_for("the word", || sinta.room.view().free);
        sinta.rig.p.next();
        wait_for("the next", || rafi.plays() == "d");
        sinta.in_step(&rafi, "Sinta");

        // A friend's pause is for itself.
        sinta.rig.p.toggle();
        wait_for("the host to know", || rafi.how("Sinta") == Some(How::Paused));
        assert_eq!((rafi.plays().as_str(), sinta.plays().as_str()), ("d", ""));
        rafi.rig.p.seek(5.0);
        sinta.rig.p.toggle();
        sinta.in_step(&rafi, "Sinta");
        assert!(sinta.rig.p.snapshot().position_s > 4.0);

        rafi.rig.p.toggle();
        wait_for("the pause", || !sinta.rig.p.snapshot().playing);
        rafi.rig.p.toggle();
        sinta.in_step(&rafi, "Sinta");

        // Songs for everyone, which stay when the host picks something else.
        sinta.rig.p.play_all(many("q"), 0);
        wait_for("the song", || rafi.queue() == "cdqe" && sinta.queue().contains('q'));
        assert_eq!(rafi.rig.p.queue()[2].by, "Sinta");
        rafi.rig.p.play_all(many("gh"), 0);
        wait_for("the new songs", || sinta.queue() == "gqh");
        assert_eq!(sinta.room.view().undo.len(), 1);
        sinta.room.undo();
        wait_for("the song to go", || rafi.queue() == "gh" && sinta.queue() == "gh");

        sinta.room.leave();
        wait_for("her own queue", || sinta.queue() == "xyz");
        let s = sinta.rig.p.snapshot();
        assert_eq!((s.index, s.position_s, s.playing, s.guest), (Some(1), 3.0, false, None));
        wait_for("the host to see it", || rafi.room.view().people.len() == 1);
        wait_for("the host to play on", || rafi.plays() == "g");
    }

    #[test]
    fn the_music_goes_on_when_the_host_goes() {
        let pipe = pipe("127.0.0.1:0");
        let rafi = App::host(&pipe, "ab");
        rafi.rig.p.play_all(many("cde"), 0);
        let sinta = App::friend(&pipe, "xy", &rafi, "Sinta");
        sinta.in_step(&rafi, "Sinta");
        assert!(!sinta.room.view().named, "not before the host says so");
        rafi.room.set_named(true);
        wait_for("the word", || sinta.room.view().named && rafi.room.view().named);
        let dewi = App::friend(&pipe, "z", &rafi, "Sinta");
        dewi.in_step(&rafi, "Sinta 2");
        rafi.room.quit();
        wait_for("the new host", || sinta.room.view().leads);
        assert_eq!(sinta.rig.p.snapshot().message, "Rafi left. You are the host now.");
        assert_ne!(sinta.plays(), "");
        wait_for("everybody", || sinta.room.view().people.len() == 2);
        dewi.in_step(&sinta, "Sinta 2");
        assert!(!dewi.room.view().named && !sinta.room.view().named, "the new host has a say of her own");
        assert_eq!(sinta.rig.p.saved().queue.items().len(), 2, "her own waits still");
        // And the room is hers to end.
        sinta.rig.p.next();
        dewi.in_step(&sinta, "Sinta 2");
        sinta.room.leave();
        wait_for("their own queues", || (sinta.queue(), dewi.queue()) == ("xy".into(), "z".into()));
        assert_eq!(dewi.rig.p.snapshot().message, "The room ended. Your own queue is back.");
        assert_eq!(dewi.room.view(), View { code: dewi.room.view().code, ..View::default() });
    }

    #[test]
    fn a_pipe_that_starts_again_does_not_stop_the_music() {
        let first = pipe("127.0.0.1:0");
        let rafi = App::host(&first, "ab");
        rafi.rig.p.play_all(many("cde"), 0);
        let sinta = App::friend(&first, "xy", &rafi, "Sinta");
        sinta.in_step(&rafi, "Sinta");
        let (address, code) = (first.1.clone(), rafi.room.view().code);
        drop(first);
        wait_for("the window to say so", || sinta.room.view().lost && rafi.room.view().lost);
        assert!(rafi.plays() != "" && sinta.plays() != "");
        let _again = pipe(&address);
        wait_for("both", || !sinta.room.view().lost && !rafi.room.view().lost);
        wait_for("her name", || rafi.room.view().people.len() == 2);
        assert_eq!(rafi.room.view().code, code);
        sinta.in_step(&rafi, "Sinta");
    }

    #[test]
    fn who_is_put_out_stays_out() {
        let pipe = pipe("127.0.0.1:0");
        let lost = app(&pipe, "x");
        lost.room.look("AAAAAA");
        wait_for("the answer", || lost.room.view().phase == Phase::Off);
        assert_eq!((lost.room.view().trouble.as_str(), lost.room.view().code.as_str()), (NO_CODE, "AAAAAA"));

        let rafi = App::host(&pipe, "ab");
        rafi.rig.p.play_all(many("cde"), 0);
        let sinta = App::friend(&pipe, "xy", &rafi, "Sinta");
        sinta.in_step(&rafi, "Sinta");
        let (code, n) = (rafi.room.view().code, rafi.room.view().people[1].n);
        rafi.room.remove(n);
        wait_for("her own queue", || sinta.queue() == "xy");
        wait_for("another code", || rafi.room.view().code != code && rafi.room.view().people.len() == 1);
        sinta.room.look(&code);
        wait_for("the answer", || sinta.room.view().trouble == NO_CODE);
    }
}
