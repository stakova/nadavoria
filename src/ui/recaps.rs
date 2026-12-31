//! The recap of a month in the window: what its cards say, the record that goes with each, and where it is found.

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};

use lights::Shape;
use slint::{ComponentHandle, Global, Image, ModelRc, SharedString, Timer, TimerMode, VecModel};

use super::{
    App, Ui,
    glow::{self, Paint, Picture},
    images::{self, Pixels},
    later, poster, spawn,
    stage::{Frame, Say, Stage, View},
    views::Loaded,
};
use crate::{
    Backend,
    engine::cpal_output,
    genres::AT_ONCE,
    model::{Card as Link, CardKind, Item, Shelf, Track},
    os,
    plays::{self, Month},
    recap::{Earlier, Moment, NAME, NAMED, Recap, Top, enough},
    tone::{self, Tone},
};

/// How the pages call a month; its key follows.
pub(super) const LINK: &str = "recap:";
/// While the window is minimized it is looked at again so often.
const AGAIN: Duration = Duration::from_millis(300);
/// With so many plays each has a spoke around the cover, and one that can be counted.
const SPOKES: std::ops::RangeInclusive<usize> = 36..=110;
/// The window has faded out what it showed.
const GONE: Duration = Duration::from_millis(900);
/// For so many days Home still shows the month before.
const FIRST_DAYS: u32 = 7;
/// Small pictures of months that stay.
const SMALL: usize = 40;
/// The first page comes first, and what is new in the app.
const SOON: Duration = Duration::from_secs(6);

/// What a card shows, with what of the month that needs.
#[derive(Default, Debug, PartialEq)]
pub(super) enum Kind {
    /// The month as a sun.
    #[default]
    Intro,
    /// The number of its hours.
    Time(String),
    /// The share of each genre.
    Genres(Vec<f32>),
    Artist,
    Album,
    /// The song's place among the tracks, and its plays.
    Song(u32, usize),
    /// So often in one day.
    Again(usize),
    /// The days of one song.
    Days(u32),
    Night,
    Month,
}

impl Kind {
    /// What has a cover of the same size.
    pub fn like(&self) -> Shape {
        if *self == Kind::Artist { Shape::Artist } else { Shape::Album }
    }
}

/// What a card says.
#[derive(Default, Debug, PartialEq)]
pub(super) struct Card {
    pub kind: Kind,
    pub before: String,
    pub big: String,
    pub after: String,
    /// What stands on the left of a line, and on its right.
    pub lines: Vec<(String, String)>,
    /// The song whose cover it shows.
    pub cover: Option<usize>,
    /// Those that it is about, of `Recap::songs`.
    pub songs: HashSet<usize>,
}

/// "51 h 12 min".
pub(super) fn spent(seconds: u32) -> String {
    match (seconds / 3600, seconds / 60 % 60) {
        (0, 0) => "less than a minute".into(),
        // A line may not break inside.
        (0, m) => format!("{m}\u{a0}min"),
        (h, 0) => format!("{h}\u{a0}h"),
        (h, m) => format!("{h}\u{a0}h\u{a0}{m}\u{a0}min"),
    }
}

pub(super) fn many(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

/// A long title without what only tells which version it is.
pub(super) fn short(title: &str) -> &str {
    if title.chars().count() <= 34 {
        return title;
    }
    let cut = [" (", " [", " - ", " – "].iter().filter_map(|s| title.find(s)).filter(|at| *at > 0).min();
    cut.map_or(title, |at| title[..at].trim_end())
}

pub(super) fn percent(share: f32) -> String {
    match (share * 100.0).round() as u32 {
        0 => "less than 1%".into(),
        p => format!("{p}%"),
    }
}

fn line(what: &str, value: impl Into<String>) -> (String, String) {
    (what.into(), value.into())
}

fn cards(r: &Recap) -> Vec<Card> {
    let month = r.month.name();
    let others = |all: &[Top], value: fn(&Top) -> String| {
        all.iter().skip(1).take(NAMED - 2).map(|t| line(short(&t.name), value(t))).collect::<Vec<_>>()
    };
    let place = |t: &Top| r.tracks.iter().position(|o| o.own == t.own).unwrap_or_default() as u32;

    let mut begins = String::from("Every song you played is a light.");
    if let Some(day) = r.since {
        begins += &format!(" It begins on {}, when Nadavoria began to remember.", r.month.day(day));
    }
    if r.today.is_some() {
        begins += &format!(" {month} is not over, so there is more to come.");
    }
    let mut out = vec![Card { before: format!("Your {month}"), big: NAME.into(), after: begins, ..Card::default() }];

    let (h, m) = (r.seconds / 3600, r.seconds / 60 % 60);
    let (number, what) = if h > 0 { (h, "hour") } else { (m.max(1), "minute") };
    let and = if h > 0 && m > 0 { format!("And {}. ", many(m as usize, "minute")) } else { String::new() };
    let days = if r.days as u32 == r.last_day() {
        format!("music on all {} days", r.days)
    } else {
        format!("music on {} of {} days", r.days, r.last_day())
    };
    let hour = |h: u32| format!("{:02}:00", h % 24);
    let mut lines = vec![
        line(&format!("Longest day, {}", r.month.day(r.best_day.0)), spent(r.best_day.1)),
        line("Your hours", format!("{} to {}", hour(r.best_hour), hour(r.best_hour + 3))),
    ];
    if let Some(before) = r.before.filter(|b| *b > 0) {
        let last = r.month.previous().name();
        let (more, less) = (r.seconds.saturating_sub(before), before.saturating_sub(r.seconds));
        lines.push(match (more / 60, less / 60) {
            (0, 0) => line(&format!("Against {last}"), "the same"),
            (0, _) => line(&format!("Less than {last}"), spent(less)),
            _ => line(&format!("More than {last}"), spent(more)),
        });
    }
    out.push(Card {
        kind: Kind::Time(number.to_string()),
        before: "You listened for".into(),
        big: many(number as usize, what),
        after: format!("{and}{} of {}, and {days}.", many(r.lights.len(), "play"), many(r.song_count, "song")),
        lines,
        ..Card::default()
    });

    if let Some((name, ..)) = r.genres.first() {
        let named = || r.genres.iter().take(NAMED);
        let unknown = if r.unknown >= 0.01 {
            format!("For {} of the time nobody could tell the genre.", percent(r.unknown))
        } else {
            String::new()
        };
        out.push(Card {
            kind: Kind::Genres(named().map(|g| g.1).collect()),
            before: "Your month sounded like".into(),
            big: name.clone(),
            after: unknown,
            lines: named().map(|g| line(&g.0, percent(g.1))).collect(),
            songs: r.genres[0].2.clone(),
            ..Card::default()
        });
    }
    if let Some(t) = r.artists.first() {
        out.push(Card {
            kind: Kind::Artist,
            before: "Nobody was with you longer than".into(),
            big: t.name.clone(),
            after: format!(
                "{} together, over {} of {}.",
                spent(t.seconds),
                many(t.plays, "play"),
                many(t.songs, "song")
            ),
            lines: others(&r.artists, |t| spent(t.seconds)),
            cover: Some(t.cover),
            songs: t.own.clone(),
        });
    }
    if let Some(t) = r.albums.first() {
        out.push(Card {
            kind: Kind::Album,
            before: "The album you lived in".into(),
            big: short(&t.name).into(),
            after: format!("{} with {}, and {} of it.", spent(t.seconds), t.artist, many(t.songs, "song")),
            cover: Some(t.cover),
            songs: t.own.clone(),
            ..Card::default()
        });
    }
    if let Some(t) = r.tracks.first() {
        let spokes = if SPOKES.contains(&t.plays) { ", one spoke for each" } else { "" };
        out.push(Card {
            kind: Kind::Song(0, t.plays),
            before: if t.plays > 2 { "You kept going back to" } else { "The song of the month" }.into(),
            big: short(&t.name).into(),
            after: format!("By {}. {}{spokes}.", t.artist, many(t.plays, "play")),
            lines: others(&r.tracks, |t| many(t.plays, "play")),
            cover: Some(t.cover),
            songs: t.own.clone(),
        });
    }
    for m in &r.moments {
        let of = |t: &Top| Card {
            big: short(&t.name).into(),
            cover: Some(t.cover),
            songs: t.own.clone(),
            ..Card::default()
        };
        out.push(match m {
            Moment::Repeat { song, day, times } => Card {
                kind: Kind::Again(*times),
                before: format!("{}, on repeat", r.month.day(*day)),
                after: format!("By {}. {times} times in one day.", song.artist),
                ..of(song)
            },
            Moment::Night { artist, seconds } => Card {
                kind: Kind::Night,
                before: "After midnight you turned to".into(),
                after: format!("{}, all between midnight and five.", spent(*seconds)),
                cover: None,
                ..of(artist)
            },
            Moment::Found { artist, day } => Card {
                kind: Kind::Artist,
                before: "Somebody new".into(),
                after: format!(
                    "You first played {} here on {}. Since then, {}.",
                    artist.name,
                    r.month.day(*day),
                    spent(artist.seconds)
                ),
                ..of(artist)
            },
            Moment::Dropped { song, last } => Card {
                kind: Kind::Days(place(song)),
                before: "Loved, then let go".into(),
                after: format!(
                    "By {}. {}, and none after {}.",
                    song.artist,
                    many(song.plays, "play"),
                    r.month.day(*last)
                ),
                cover: None,
                ..of(song)
            },
        });
    }
    out.push(whole(r, if r.today.is_some() { format!("Your {month} so far") } else { format!("That was {month}") }));
    out
}

/// So many seconds ahead the music is told of the next card, to change with it.
const FORETOLD: f32 = 3.0;
const NO_MUSIC: &str = "There is no music this time: none of these songs could be loaded.";

/// The song that is heard at each card: one of those it is about, or else the one before goes on. A card that is not
/// about one song leaves that to those that are, for a month has more than one good song.
fn music(r: &Recap, cards: &[Card]) -> Vec<Track> {
    let one = |c: &Card| matches!(c.kind, Kind::Song(..) | Kind::Again(_) | Kind::Days(_));
    let place = |c: &Card| r.tracks.iter().position(|t| !t.own.is_disjoint(&c.songs));
    let later: HashSet<usize> = cards.iter().filter(|c| one(c)).filter_map(place).collect();
    let mut taken = later.clone();
    let mut last = (0..r.tracks.len()).find(|i| !taken.contains(i)).unwrap_or(0);
    taken.insert(last);
    let mut out = vec![];
    for c in cards {
        if one(c) {
            last = place(c).unwrap_or(last);
        } else if !c.songs.is_empty() {
            let own: Vec<usize> = (0..r.tracks.len()).filter(|i| !r.tracks[*i].own.is_disjoint(&c.songs)).collect();
            let but = |not: &HashSet<usize>| own.iter().find(|i| !not.contains(i));
            last = *but(&taken).or_else(|| but(&later)).or(own.first()).unwrap_or(&last);
            taken.insert(last);
        }
        out.extend(r.tracks.get(last).map(|t| r.songs[t.cover].track()));
    }
    out
}

/// The whole month in a few words.
pub(super) fn whole(r: &Recap, big: String) -> Card {
    Card { kind: Kind::Month, big, lines: facts(r), ..Card::default() }
}

fn facts(r: &Recap) -> Vec<(String, String)> {
    let mut out = vec![line("Time", spent(r.seconds))];
    let top = |all: &[Top]| all.first().map(|t| short(&t.name).to_string());
    out.extend(r.genres.first().map(|g| line("Genre", g.0.clone())));
    out.extend(top(&r.artists).map(|n| line("Artist", n)));
    out.extend(top(&r.albums).map(|n| line("Album", n)));
    out.extend(top(&r.tracks).map(|n| line("Song", n)));
    out
}

impl Card {
    /// All of it, for who has the screen read out.
    fn said(&self) -> SharedString {
        let lines: String = self.lines.iter().map(|(a, b)| format!(" {a}: {b}.")).collect();
        format!("{} {}. {}{lines}", self.before, self.big, self.after).trim().into()
    }
}

/// The recap that is open, and the small pictures of all.
#[derive(Default)]
pub(super) struct Shown {
    recap: Option<Arc<Recap>>,
    cards: Arc<Vec<Card>>,
    stage: Option<Stage>,
    /// The window was gone when the last picture came.
    away: bool,
    /// The last picture, until the window has the next one in its place.
    past: Option<Pixels>,
    /// Waits until the window is there again to show it.
    waits: Timer,
    /// Rises when what is on its way is not wanted any more.
    visit: Arc<AtomicU64>,
    /// The card stands still, by the user.
    held: bool,
    /// The music knows when the next card comes.
    foretold: bool,
    small: HashMap<(SharedString, u32), Option<Image>>,
    /// The month that is offered.
    offered: Option<Month>,
    soon: Timer,
}

/// What the plays of a month come to, with the genres that are known.
fn read(app: &App, month: Month) -> Option<Recap> {
    let now = plays::now();
    let today = (now.month == month).then_some(now.day);
    let before = app.plays.months().into_iter().take_while(|m| *m != month);
    let before: Vec<_> = before.map(|m| (m, app.plays.read(m))).collect();
    let genres = app.settings.lock().unwrap().genres;
    let of = |key: &str| app.genres.of(key).filter(|_| genres);
    Recap::of(month, app.plays.read(month), &Earlier::of(month, &before), today, of)
}

/// The strongest colour of the month: of the artists that were heard the longest, the one with the most of it.
fn month_tone(r: &Recap) -> Option<Tone> {
    let of = |t: &Top| r.songs[t.cover].tone().map(|tone| (tone.strength * t.seconds as f32, tone));
    r.artists.iter().take(NAMED).filter_map(of).max_by(|a, b| a.0.total_cmp(&b.0)).map(|t| t.1)
}

/// A small one, painted larger and brought down, for its rings are finer than its pixels.
fn small(r: &Recap, side: u32, paint: &Paint) -> Picture {
    let k = if paint.blocks { 1 } else { (600 / side.max(1)).clamp(1, 8) };
    let large = glow::record(r, side * k, paint);
    if k == 1 {
        return large;
    }
    let mut out = Picture::new(side, side);
    let from = large.as_slice();
    for (i, p) in out.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (i as u32 % side * k, i as u32 / side * k);
        let mut sum = [0u32; 4];
        for at in (0..k * k).map(|n| (y + n / k) * side * k + x + n % k) {
            let c = from[at as usize];
            for (s, v) in sum.iter_mut().zip([c.r, c.g, c.b, c.a]) {
                *s += u32::from(v);
            }
        }
        let [r, g, b, a] = sum.map(|s| (s / (k * k)) as u8);
        *p = slint::Rgba8Pixel { r, g, b, a };
    }
    out
}

impl Ui {
    pub(super) fn connect_recap(self: &Rc<Self>) {
        let w = crate::Recap::get(&self.window);
        w.set_name(NAME.into());
        macro_rules! on {
            ($set:ident, |$ui:ident $(, $arg:ident)*| $body:expr) => {
                let me = Rc::downgrade(self);
                w.$set(move |$($arg),*| {
                    if let Some($ui) = me.upgrade() {
                        $body;
                    }
                });
            };
        }
        on!(on_turned, |ui, i| ui.turned(i as usize));
        on!(on_sized, |ui, w, h, head, foot| ui.sized((w, h), (head, foot)));
        on!(on_taken, |ui| ui.taken());
        on!(on_hold, |ui, on| {
            ui.recaps.borrow_mut().held = on;
            ui.direct(Say::Hold(on));
            ui.app.player.hold_score(on);
        });
        on!(on_frame, |ui, what| ui.frame(what));
        on!(on_close, |ui| ui.close_recap());
        on!(on_save, |ui| ui.save_recap());
        on!(on_open_month, |ui| {
            let link = crate::Recap::get(&ui.window).get_month_link();
            link.strip_prefix(LINK).and_then(Month::parse).into_iter().for_each(|m| ui.open_recap(m));
        });
        on!(on_set_music, |ui, on| {
            ui.change(|s| s.recap_music = on);
            ui.play_recap();
        });
        on!(on_look, |ui| {
            let month = ui.recaps.borrow().offered;
            ui.offered();
            month.into_iter().for_each(|m| ui.open_recap(m));
        });
        on!(on_later, |ui| ui.offered());
        on!(on_set_on, |ui, on| {
            ui.app.plays.set_on(on);
            ui.change(|s| s.recap = on);
            ui.show_month();
        });
        on!(on_set_genres, |ui, on| ui.change(|s| s.genres = on));
        on!(on_forget, |ui| {
            let done = ui.app.plays.forget();
            ui.app.genres.forget();
            let mut s = ui.recaps.borrow_mut();
            (s.small, s.offered) = (HashMap::new(), None);
            let w = crate::Recap::get(&ui.window);
            w.set_offered(SharedString::new());
            ui.show_month();
            w.set_settings_note(match done {
                Ok(()) => "All months are deleted.".into(),
                Err(e) => format!("Not all of it could be deleted: {e}").into(),
            });
        });
        let me = Rc::downgrade(self);
        self.recaps.borrow().soon.start(TimerMode::SingleShot, SOON, move || {
            me.upgrade().into_iter().for_each(|ui| ui.offer_recap());
        });
    }

    /// Puts the month on Home: this one, or in its first days the one that is just over.
    pub(super) fn show_month(self: &Rc<Self>) {
        let app = self.app.clone();
        spawn(
            move || {
                let now = plays::now();
                let of = |m: Month| {
                    let seconds: u32 = app.plays.read(m).plays.iter().map(|p| p.heard).sum();
                    (seconds >= 60).then_some((m, seconds))
                };
                let (this, last) = (now.month, now.month.previous());
                let found = if now.day <= FIRST_DAYS { of(last).or_else(|| of(this)) } else { of(this) };
                found.map(|(m, s)| (m, spent(s) + if m == this { " of music so far" } else { " of music" }))
            },
            |ui, found| {
                let w = crate::Recap::get(&ui.window);
                let (month, note) = found.unzip();
                w.set_month_note(note.unwrap_or_default().into());
                w.set_month_link(month.map(|m| format!("{LINK}{}", m.key())).unwrap_or_default().into());
                w.set_month(month.map_or("", Month::name).into());
            },
        );
    }

    /// The months that have plays, the last one first.
    pub(super) fn months(app: &App) -> Loaded {
        let now = plays::now().month;
        let link = |m: Month| {
            let seconds: u32 = app.plays.read(m).plays.iter().map(|p| p.heard).sum();
            (seconds > 0).then(|| {
                Item::Card(Link {
                    kind: CardKind::Playlist,
                    id: format!("{LINK}{}", m.key()),
                    title: if m.year == now.year { m.name().into() } else { format!("{} {}", m.name(), m.year) },
                    subtitle: spent(seconds) + if m == now { " so far" } else { "" },
                    thumb: format!("{LINK}{}", m.key()),
                })
            })
        };
        let items = app.plays.months().into_iter().rev().filter_map(link).collect();
        Loaded { blocks: super::blocks(vec![Shelf { items, ..Shelf::default() }]), ..Loaded::default() }
    }

    /// What the page of the months says while there are none.
    pub(super) fn no_months(&self) -> String {
        if self.app.settings.lock().unwrap().recap {
            format!("Play some music, and your first {NAME} grows here: a month as a record, with all you listened to.")
        } else {
            format!("Nadavoria does not remember what you play. Turn that on in Settings for your {NAME}.")
        }
    }

    /// The small picture of a month, for the pages; an empty one until it is painted.
    pub(super) fn small_recap(self: &Rc<Self>, link: &SharedString, px: u32) -> Image {
        let mut s = self.recaps.borrow_mut();
        let key = (link.clone(), px);
        if let Some(i) = s.small.get(&key) {
            return i.clone().unwrap_or_default();
        }
        if s.small.len() >= SMALL {
            s.small.clear();
        }
        s.small.insert(key.clone(), None);
        let look = self.look();
        let (app, month) = (self.app.clone(), link.strip_prefix(LINK).and_then(Month::parse));
        spawn(
            move || {
                let r = read(&app, month?)?;
                Some(small(&r, px, &look(&r)))
            },
            move |ui, p| {
                let Some(p) = p else { return };
                ui.recaps.borrow_mut().small.insert(key, Some(Image::from_rgba8_premultiplied(p)));
                let b = Backend::get(&ui.window);
                b.set_version(b.get_version().wrapping_add(1));
            },
        );
        Image::default()
    }

    /// The colours of a small record: each month has its own.
    fn look(&self) -> impl Fn(&Recap) -> Paint + Send + use<> {
        let d = self.dress.borrow();
        let (own, fixed) = (d.own.clone(), d.own.pixel_art || d.scene.is_some());
        move |r| Paint::of(&month_tone(r).filter(|_| !fixed).map_or_else(|| own.clone(), |t| tone::tinted(&own, t)))
    }

    /// Offers the last month once it is over, and only once.
    pub(super) fn offer_recap(self: &Rc<Self>) {
        let month = plays::now().month.previous();
        {
            let s = self.app.settings.lock().unwrap();
            if !s.recap || s.recap_offered == month.key() || self.recaps.borrow().offered == Some(month) {
                return;
            }
        }
        let look = self.look();
        let side = |ui: &Self| (44.0 * ui.window.window().scale_factor()).round() as u32;
        let px = side(self);
        let (app, asks) = (self.app.clone(), self.asks_genres());
        spawn(
            move || {
                if !enough(&app.plays.read(month)) {
                    return None;
                }
                let r = read(&app, month)?;
                // So that they are there when somebody looks.
                asks.then(|| app.genres.learn(&app.http, &r, AT_ONCE));
                Some(small(&r, px, &look(&r)))
            },
            move |ui, sun| {
                let Some(sun) = sun else { return };
                // A phone tells its scale only once the window shows.
                if side(ui) != px {
                    return ui.offer_recap();
                }
                ui.recaps.borrow_mut().offered = Some(month);
                let w = crate::Recap::get(&ui.window);
                w.set_sun(Image::from_rgba8_premultiplied(sun));
                w.set_offered(month.name().into());
            },
        );
    }

    /// The offer was answered.
    fn offered(&self) {
        if let Some(m) = self.recaps.borrow_mut().offered.take() {
            self.change(|s| s.recap_offered = m.key());
        }
        crate::Recap::get(&self.window).set_offered(SharedString::new());
    }

    fn asks_genres(&self) -> bool {
        self.app.settings.lock().unwrap().genres && self.offline.online()
    }

    pub(super) fn open_recap(self: &Rc<Self>, month: Month) {
        let visit = self.recaps.borrow().visit.fetch_add(1, Relaxed) + 1;
        let app = self.app.clone();
        spawn(
            move || read(&app, month),
            move |ui, r| {
                let Some(r) = r.map(Arc::new).filter(|_| ui.recaps.borrow().visit.load(Relaxed) == visit) else {
                    return;
                };
                if ui.recaps.borrow().offered == Some(month) {
                    ui.offered();
                }
                let w = crate::Recap::get(&ui.window);
                w.set_at(0);
                w.set_run(0.0);
                w.set_note(SharedString::new());
                w.set_record(Image::default());
                let look = (ui.dress.borrow().own.pixel_art, super::Look::get(&ui.window).get_still());
                {
                    let mut s = ui.recaps.borrow_mut();
                    s.cards = Arc::new(cards(&r));
                    s.recap = Some(r.clone());
                    let shown = move |f| later(move |ui| ui.framed(visit, f));
                    s.stage = Some(Stage::open(ui.app.clone(), r.clone(), s.cards.clone(), look, shown));
                }
                ui.put_cards();
                ui.bare(true);
                w.set_open(true);
                ui.play_recap();
                if ui.asks_genres() {
                    ui.learn_genres(r, visit);
                }
            },
        );
    }

    /// Asks for the genres that are missing. When they come early enough they get their card.
    fn learn_genres(self: &Rc<Self>, r: Arc<Recap>, visit: u64) {
        let app = self.app.clone();
        spawn(
            move || app.genres.learn(&app.http, &r, AT_ONCE).then(|| read(&app, r.month)).flatten(),
            move |ui, r| {
                let Some(r) = r else { return };
                let here = ui.recaps.borrow().visit.load(Relaxed) == visit;
                if here && crate::Recap::get(&ui.window).get_at() < 2 {
                    let r = Arc::new(r);
                    {
                        let mut s = ui.recaps.borrow_mut();
                        (s.cards, s.recap) = (Arc::new(cards(&r)), Some(r.clone()));
                    }
                    ui.put_cards();
                    let cards = ui.recaps.borrow().cards.clone();
                    ui.app.player.plan_score(music(&r, &cards));
                    ui.direct(Say::Cards(r, cards));
                }
            },
        );
    }

    fn put_cards(&self) {
        let said: Vec<_> = self.recaps.borrow().cards.iter().map(Card::said).collect();
        crate::Recap::get(&self.window).set_cards(ModelRc::new(VecModel::from(said)));
    }

    fn direct(&self, what: Say) {
        if let Some(s) = &self.recaps.borrow().stage {
            s.say(what);
        }
    }

    /// Another card shows.
    fn turned(&self, i: usize) {
        self.direct(Say::Turn(i));
        self.app.player.turn_score(i, Duration::ZERO);
        self.recaps.borrow_mut().foretold = false;
    }

    /// Plays the month's songs behind the recap, or what was played before it.
    fn play_recap(&self) {
        let w = crate::Recap::get(&self.window);
        let (on, look) = {
            let s = self.app.settings.lock().unwrap();
            (s.recap_music, (s.equalizer, s.even_volume))
        };
        w.set_music(on);
        w.set_heard(SharedString::new());
        if !on {
            return self.app.player.close_score();
        }
        let s = self.recaps.borrow();
        let Some(r) = &s.recap else { return };
        let visit = s.visit.load(Relaxed);
        let tells = move |t: Option<&Track>| {
            let said = t.map(|t| SharedString::from(format!("{} · {}", short(&t.title), t.artist)));
            later(move |ui| {
                let w = crate::Recap::get(&ui.window);
                if ui.recaps.borrow().visit.load(Relaxed) == visit && w.get_music() {
                    match said {
                        Some(said) => w.set_heard(said),
                        None => w.set_note(NO_MUSIC.into()),
                    }
                }
            });
        };
        self.app.player.open_score(music(r, &s.cards), w.get_at() as usize, cpal_output(), look, Box::new(tells));
        self.app.player.hold_score(s.held);
    }

    /// The music waits, as the pictures do, while nobody sees them.
    fn seen(&self, on: bool) {
        if std::mem::replace(&mut self.recaps.borrow_mut().away, !on) == on {
            self.app.player.hide_score(!on);
        }
    }

    /// The window is this large, and the system has so much of it above and below.
    fn sized(&self, (w, h): (f32, f32), (head, foot): (f32, f32)) {
        self.bar();
        let scale = self.window.window().scale_factor();
        // Two pixels of the screen are one of pixel art, and it is painted so.
        let scale = if self.dress.borrow().own.pixel_art { scale / 2.0 } else { scale };
        let px = |v: f32| (v * scale).round().max(1.0) as usize;
        self.direct(Say::Room(View { w: px(w), h: px(h), scale, head, foot }));
    }

    /// The window shows the new picture. Before this it would still hold the last one, and to paint that means to
    /// copy it first.
    fn taken(&self) {
        // Reading it lets go of what this end of the property had.
        let _ = crate::Recap::get(&self.window).get_record();
        let past = self.recaps.borrow_mut().past.take();
        if let Some(p) = past {
            self.direct(Say::Back(p));
        }
    }

    /// Shows a picture of the recap, and gives the last one back to be painted anew.
    fn framed(self: &Rc<Self>, visit: u64, f: Frame) {
        let w = crate::Recap::get(&self.window);
        if self.recaps.borrow().visit.load(Relaxed) != visit {
            return;
        }
        // Nobody sees it. Without a picture that comes back no more are painted.
        let gone = self.window.window().is_minimized() || self.hidden.get();
        self.seen(!gone);
        if gone {
            let (me, f) = (Rc::downgrade(self), std::cell::Cell::new(Some(f)));
            self.recaps.borrow().waits.start(TimerMode::SingleShot, AGAIN, move || {
                if let Some((ui, f)) = me.upgrade().zip(f.take()) {
                    ui.framed(visit, f);
                }
            });
            return;
        }
        self.recaps.borrow_mut().past = w.get_record().to_rgb8();
        w.set_record(Image::from_rgb8(f.pixels));
        if w.get_at() as usize == f.card {
            w.set_run(f.way);
            let more = f.card + 1 < self.recaps.borrow().cards.len();
            if more && f.left < FORETOLD && !std::mem::replace(&mut self.recaps.borrow_mut().foretold, true) {
                self.app.player.turn_score(f.card + 1, Duration::from_secs_f32(f.left.max(0.0)));
            }
            if f.way >= 1.0 && more {
                w.set_run(0.0);
                w.set_at(f.card as i32 + 1);
                self.turned(f.card + 1);
            }
        }
    }

    fn close_recap(self: &Rc<Self>) {
        let w = crate::Recap::get(&self.window);
        if !w.get_open() {
            return;
        }
        w.set_open(false);
        self.app.player.close_score();
        {
            let mut s = self.recaps.borrow_mut();
            s.visit.fetch_add(1, Relaxed);
            // Its thread ends, and the last picture fades with the window over it.
            (s.stage, s.past) = (None, None);
            (s.recap, s.cards, s.away, s.foretold, s.held) = Default::default();
        }
        self.window.invoke_take_keys();
        Timer::single_shot(GONE, || {
            later(|ui| {
                let w = crate::Recap::get(&ui.window);
                if !w.get_open() {
                    w.set_record(Image::default());
                    w.set_cards(ModelRc::default());
                    ui.bare(false);
                }
            })
        });
    }

    fn save_recap(self: &Rc<Self>) {
        let (r, cards) = (self.recaps.borrow().recap.clone(), self.recaps.borrow().cards.clone());
        let Some(r) = r else { return };
        let w = crate::Recap::get(&self.window);
        let (app, i, pixel) = (self.app.clone(), w.get_at() as usize, self.dress.borrow().own.pixel_art);
        w.set_saving(true);
        w.set_note(SharedString::new());
        spawn(
            move || {
                let cover = |song: usize, px| images::square(&app.http, &app.paths.covers(), &r.songs[song].thumb, px);
                let png = poster::png(&r, &cards, i, pixel, cover)?;
                os::keep_picture(&format!("{NAME} {} {}.png", r.month.key(), i + 1), &png)
            },
            |ui, done| {
                let w = crate::Recap::get(&ui.window);
                w.set_saving(false);
                w.set_note(done.unwrap_or_else(|e| format!("The picture was not saved: {e}")).into());
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::{letters::Letters, stage},
        *,
    };
    use crate::{
        plays::{Heard, Play, Song},
        recap::Earlier,
    };

    /// 1 November 2026, 00:00 UTC.
    const NOVEMBER: u64 = 1_793_491_200;

    /// Plays as (song, day, hour, seconds), of songs as (title, artist, album).
    fn november(songs: &[(&str, &str, &str)], plays: &[(usize, u32, u32, u32)]) -> Recap {
        let songs = songs.iter().map(|(title, artist, album)| Song {
            id: (*title).into(),
            title: (*title).into(),
            artist: (*artist).into(),
            album: (*album).into(),
            ..Song::default()
        });
        let mut plays: Vec<Play> = plays
            .iter()
            .enumerate()
            .map(|(i, &(song, day, hour, heard))| {
                let at = NOVEMBER + u64::from((day - 1) * 86_400 + hour * 3600) + i as u64;
                Play { song, at, offset: 0, heard }
            })
            .collect();
        plays.sort_by_key(|p| p.at);
        let m = Month { year: 2026, month: 11 };
        Recap::of(m, Heard { songs: songs.collect(), plays }, &Earlier::default(), None, |_| None).unwrap()
    }

    #[test]
    fn times_and_names_are_short_and_whole() {
        let all = [0, 59, 60, 3600, 3661].map(spent);
        assert_eq!(
            all,
            ["less than a minute", "less than a minute", "1\u{a0}min", "1\u{a0}h", "1\u{a0}h\u{a0}1\u{a0}min"]
        );
        assert_eq!([0.001, 0.456, 1.0].map(percent), ["less than 1%", "46%", "100%"]);
        assert_eq!((many(1, "play"), many(2, "play")), ("1 play".into(), "2 plays".into()));
        let long = "Everything Is Romantic (featuring Caroline Polachek)";
        assert_eq!([short(long), short("Oh (No)")], ["Everything Is Romantic", "Oh (No)"]);
    }

    #[test]
    fn one_song_makes_no_card_about_what_nobody_knows() {
        let r = november(&[("Diri", "Tulus", "")], &[(0, 3, 9, 200)]);
        let cards = cards(&r);
        let big: Vec<&str> = cards.iter().map(|c| &*c.big).collect();
        assert_eq!(big, ["Afterglow", "3 minutes", "Tulus", "Diri", "That was November"]);
        assert_eq!(cards[0].before, "Your November");
        assert_eq!(cards[1].after, "1 play of 1 song, and music on 1 of 30 days.");
        assert_eq!(cards[3].before, "The song of the month");
        assert!(cards[2].lines.is_empty() && cards[3].lines.is_empty());
        let what: Vec<String> = facts(&r).into_iter().map(|f| f.0).collect();
        assert_eq!(what, ["Time", "Artist", "Song"]);
        assert_eq!(cards[4].said(), "That was November.  Time: 3\u{a0}min. Artist: Tulus. Song: Diri.");
    }

    #[test]
    fn each_card_is_heard_with_a_song_of_its_own() {
        let songs = [("One", "A", "X"), ("Two", "A", "X"), ("Three", "B", "Y"), ("Four", "A", "X")];
        let plays: Vec<_> = [(0, 5), (1, 4), (2, 3), (3, 2)]
            .iter()
            .flat_map(|&(song, n)| (0..n).map(move |i| (song, 3 + 2 * i, 9 + song as u32, 200)))
            .collect();
        let r = november(&songs, &plays);
        let cards = cards(&r);
        let all = music(&r, &cards);
        let heard: Vec<&str> = all.iter().map(|t| &*t.video_id).collect();
        // The month and its hours; the artist A, the album X, the song One, and that to the end.
        assert_eq!(heard, ["Two", "Two", "Four", "Two", "One", "One"]);
        let one = november(&songs[..1], &[(0, 3, 9, 200)]);
        assert!(music(&one, &super::cards(&one)).iter().all(|t| t.video_id == "One"));
    }

    #[test]
    fn a_play_shines_on_the_small_record() {
        let r = november(&[("Diri", "Tulus", "")], &[(0, 3, 9, 3000)]);
        let mut none = r.clone();
        none.lights.clear();
        let light = |r: &Recap| -> u64 {
            let p = glow::record(r, 300, &Paint::of(&crate::theme::Theme::default()));
            assert_eq!(p.as_slice()[0].a, 0);
            p.as_slice().iter().map(|p| u64::from(p.r) + u64::from(p.g) + u64::from(p.b)).sum()
        };
        assert!(light(&r) > light(&none));
    }

    /// Whatever the names are and however small the window is, the words of a card stay in it and off each other.
    #[test]
    fn words_find_their_place_in_every_window() {
        let long = "いつまでも終わらない夏の夜に、君と聴いた歌をもう一度だけ聴かせてほしい という とても長い題名";
        let name = "The Extraordinarily Long Named Orchestra of Llanfairpwllgwyngyll";
        let r = november(
            &[(long, name, "A"), ("Diri", "Tulus", "A"), ("C", name, "A")],
            &[(0, 3, 9, 9000), (1, 4, 9, 500), (2, 5, 1, 400)],
        );
        let cards = cards(&r);
        for (w, h, scale, pixel) in [
            (1200, 760, 1.0, false),
            (640, 480, 1.0, false),
            (1080, 2400, 2.75, false),
            (800, 360, 1.0, false),
            (600, 380, 0.5, true),
        ] {
            let mut letters = Letters::new(pixel);
            let v = View { w, h, scale, head: 0.0, foot: 0.0 };
            for (i, c) in cards.iter().enumerate() {
                let s = stage::scene(&r, c, i + 1 == cards.len(), &v, &mut letters);
                let all: Vec<[f32; 4]> = s.words.iter().map(|w| w.bounds()).collect();
                assert!(!all.is_empty());
                for (n, a) in all.iter().enumerate() {
                    let edge = 12.0 * scale;
                    assert!(a[0] >= -edge && a[2] <= w as f32 + edge, "{w}: {} {a:?}", c.big);
                    assert!(a[1] >= 0.0 && a[3] <= h as f32 + edge, "{w}x{h}: {} {a:?}", c.big);
                    for b in &all[n + 1..] {
                        // The room below a line is part of it, so a little is shared.
                        let shared = (a[2].min(b[2]) - a[0].max(b[0])).min(a[3].min(b[3]) - a[1].max(b[1]));
                        assert!(shared < 26.0 * scale, "{w}x{h}: {} {a:?} {b:?}", c.big);
                    }
                }
            }
        }
    }

    #[test]
    fn the_picture_is_whole_in_every_kind_of_look() {
        let r = november(&[("Diri", "Tulus", "")], &[(0, 3, 9, 200), (0, 30, 23, 200)]);
        let cards = cards(&r);
        for pixel in [false, true] {
            for i in 0..cards.len() {
                let png = poster::png(&r, &cards, i, pixel, |_, _| None).unwrap();
                let img = image::load_from_memory(&png).unwrap().to_rgb8();
                assert_eq!(img.dimensions(), (1080, 1920));
                // Its title is there, and at the foot whose app it is from.
                let white = |from: u32, to: u32| {
                    img.enumerate_pixels().any(|(_, y, p)| (from..to).contains(&y) && p.0.iter().all(|c| *c > 240))
                };
                assert!(white(0, 700) && white(1760, 1900), "{i}");
            }
        }
    }
}
