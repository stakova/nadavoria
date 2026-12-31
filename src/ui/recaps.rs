//! The recap of a month in the window: what its cards say, the record that goes with each, and where it is found.

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use slint::{ComponentHandle, Global, Image, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};

use super::{
    App, Ui,
    glow::{self, LABEL, Paint, Picture, Shine},
    images, later, poster, spawn,
    views::Loaded,
};
use crate::{
    Backend, RecapCard, RecapLine,
    genres::AT_ONCE,
    model::{Card as Link, CardKind, Item, Shelf},
    os,
    plays::{self, Month},
    recap::{Earlier, Moment, NAME, NAMED, Recap, Top, enough},
    tone::{self, Tone},
};

/// How the pages call a month; its key follows.
pub(super) const LINK: &str = "recap:";
/// The record is painted no larger, and shown larger where it has to be.
const MOST: u32 = 1100;
/// A day of the record as it grows on the first card.
const DAY: Duration = Duration::from_millis(42);
/// The window has faded out what it showed.
const GONE: Duration = Duration::from_millis(900);
/// Small pictures of months that stay.
const SMALL: usize = 40;
/// The first page comes first, and what is new in the app.
const SOON: Duration = Duration::from_secs(6);

#[derive(Default, Debug, PartialEq)]
struct Line {
    name: String,
    about: String,
    thumb: String,
    round: bool,
    share: f32,
}

/// What a card says, and which lights go with it.
#[derive(Default, Debug, PartialEq)]
struct Card {
    before: String,
    big: String,
    after: String,
    lines: Vec<Line>,
    labels: bool,
    /// The song whose cover is its picture, and whether that is a sleeve, not the label.
    cover: Option<usize>,
    sleeve: bool,
    own: Option<HashSet<usize>>,
    night: bool,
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

fn label(what: &str, value: impl Into<String>) -> Line {
    Line { name: value.into(), about: what.into(), ..Line::default() }
}

fn cards(r: &Recap) -> Vec<Card> {
    let month = r.month.name();
    let thumb = |t: &Top| r.songs[t.cover].thumb.clone();
    let after_first = |all: &[Top]| all.iter().skip(1).take(NAMED - 1).cloned().collect::<Vec<_>>();
    let own = |t: &Top| Some(t.own.clone());

    let mut begins = String::from("Each turn is a day, from midnight to midnight, and each light a song.");
    if let Some(day) = r.since {
        begins += &format!(" It begins on {}, when Nadavoria began to remember.", r.month.day(day));
    }
    if r.today.is_some() {
        begins += &format!(" {month} is not over, so there is more to come.");
    }
    let mut out = vec![Card { big: format!("Your {month} {NAME}"), after: begins, ..Card::default() }];

    let (h, m) = (r.seconds / 3600, r.seconds / 60 % 60);
    let big = if h > 0 { many(h as usize, "hour") } else { many(m.max(1) as usize, "minute") };
    let and = if h > 0 && m > 0 { format!("and {}. ", many(m as usize, "minute")) } else { String::new() };
    let days = format!("on {} of {} days", r.days, r.last_day());
    let hour = |h: u32| format!("{:02}:00", h % 24);
    let mut lines = vec![
        label("Longest day", format!("{}, {}", r.month.day(r.best_day.0), spent(r.best_day.1))),
        label("Your hours", format!("{} to {}", hour(r.best_hour), hour(r.best_hour + 3))),
    ];
    if let Some(before) = r.before.filter(|b| *b > 0) {
        let (more, less) = (r.seconds.saturating_sub(before), before.saturating_sub(r.seconds));
        let how = match (more / 60, less / 60) {
            (0, 0) => "As long as",
            (0, _) => &format!("{} less than", spent(less)),
            _ => &format!("{} more than", spent(more)),
        };
        lines.push(label("Change", format!("{how} {}", r.month.previous().name())));
    }
    out.push(Card {
        before: "You listened for".into(),
        big,
        after: format!("{and}{} of {}, {days}.", many(r.lights.len(), "play"), many(r.song_count, "song")),
        lines,
        labels: true,
        ..Card::default()
    });

    if let Some((name, share, own)) = r.genres.first() {
        let most = share.max(0.01);
        let others = r.genres.iter().skip(1).take(NAMED - 1);
        let line = |(n, s, _): &(String, f32, _)| Line {
            name: n.clone(),
            about: percent(*s),
            share: s / most,
            ..Line::default()
        };
        let unknown = if r.unknown >= 0.01 {
            format!(" For {} nobody could tell the genre.", percent(r.unknown))
        } else {
            String::new()
        };
        out.push(Card {
            before: "Your month sounded like".into(),
            big: name.clone(),
            after: format!("{} of your time.{unknown}", percent(*share)),
            lines: others.map(line).collect(),
            own: Some(own.clone()),
            ..Card::default()
        });
    }
    if let Some(t) = r.artists.first() {
        let line =
            |t: Top| Line { thumb: thumb(&t), about: spent(t.seconds), name: t.name, round: true, ..Line::default() };
        out.push(Card {
            before: "Nobody was with you longer than".into(),
            big: t.name.clone(),
            after: format!("{}, {} of {}.", spent(t.seconds), many(t.plays, "play"), many(t.songs, "song")),
            lines: after_first(&r.artists).into_iter().map(line).collect(),
            cover: Some(t.cover),
            own: own(t),
            ..Card::default()
        });
    }
    if let Some(t) = r.albums.first() {
        out.push(Card {
            before: "The album you lived in".into(),
            big: short(&t.name).into(),
            after: format!("By {}. {}, {} of it.", t.artist, spent(t.seconds), many(t.songs, "song")),
            cover: Some(t.cover),
            sleeve: true,
            own: own(t),
            ..Card::default()
        });
    }
    if let Some(t) = r.tracks.first() {
        let line = |t: Top| Line {
            thumb: thumb(&t),
            about: many(t.plays, "play"),
            name: short(&t.name).into(),
            ..Line::default()
        };
        out.push(Card {
            before: if t.plays > 2 { "You kept going back to" } else { "The song of the month" }.into(),
            big: short(&t.name).into(),
            after: format!("By {}. {}, {}.", t.artist, many(t.plays, "play"), spent(t.seconds)),
            lines: after_first(&r.tracks).into_iter().map(line).collect(),
            cover: Some(t.cover),
            own: own(t),
            ..Card::default()
        });
    }
    for m in &r.moments {
        let of = |t: &Top| Card { big: short(&t.name).into(), cover: Some(t.cover), own: own(t), ..Card::default() };
        out.push(match m {
            Moment::Repeat { song, day, times } => Card {
                before: format!("{}, on repeat", r.month.day(*day)),
                after: format!("By {}. {times} times in one day.", song.artist),
                ..of(song)
            },
            Moment::Night { artist, seconds } => Card {
                before: "After midnight you turned to".into(),
                after: format!("{} between midnight and five.", spent(*seconds)),
                night: true,
                ..of(artist)
            },
            Moment::Found { artist, day } => Card {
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
                before: "Loved, then let go".into(),
                after: format!(
                    "By {}. {}, and none after {}.",
                    song.artist,
                    many(song.plays, "play"),
                    r.month.day(*last)
                ),
                ..of(song)
            },
        });
    }

    out.push(Card {
        big: if r.today.is_some() { format!("Your {month} so far") } else { format!("That was {month}") },
        lines: facts(r).into_iter().map(|(what, value)| label(what, value)).collect(),
        labels: true,
        ..Card::default()
    });
    out
}

/// The month in a few words, for the last card and the picture.
pub(super) fn facts(r: &Recap) -> Vec<(&'static str, String)> {
    let mut out = vec![("Time", spent(r.seconds))];
    let top = |all: &[Top]| all.first().map(|t| short(&t.name).to_string());
    out.extend(r.genres.first().map(|g| ("Genre", g.0.clone())));
    out.extend(top(&r.artists).map(|n| ("Artist", n)));
    out.extend(top(&r.albums).map(|n| ("Album", n)));
    out.extend(top(&r.tracks).map(|n| ("Song", n)));
    out
}

impl Card {
    fn shown(&self, r: &Recap, i: usize, count: usize) -> RecapCard {
        let lines = self.lines.iter().map(|l| RecapLine {
            name: l.name.as_str().into(),
            about: l.about.as_str().into(),
            thumb: l.thumb.as_str().into(),
            round: l.round,
            share: l.share,
        });
        let long = self.big.split_whitespace().max_by_key(|w| w.chars().count()).unwrap_or_default();
        let sleeve = self.cover.filter(|_| self.sleeve).map(|c| &*r.songs[c].thumb).unwrap_or_default();
        RecapCard {
            before: self.before.as_str().into(),
            big: self.big.as_str().into(),
            long: long.into(),
            after: self.after.as_str().into(),
            lines: ModelRc::new(VecModel::from_iter(lines)),
            labels: self.labels,
            sleeve: sleeve.into(),
            sun: self.label().is_none(),
            place: if i == 0 { 0 } else { 1 + i32::from(i + 1 == count) },
            sunk: if i + 1 == count { 0.0 } else { i.saturating_sub(1) as f32 / (count.max(5) - 3) as f32 },
        }
    }

    fn label(&self) -> Option<usize> {
        self.cover.filter(|_| !self.sleeve)
    }

    /// Cards with the same lights have the same picture.
    fn key(&self) -> String {
        if self.own.is_none() { String::new() } else { format!("{}\n{}", self.before, self.big) }
    }
}

/// The recap that is open, and the small pictures of all.
#[derive(Default)]
pub(super) struct Shown {
    recap: Option<Arc<Recap>>,
    cards: Vec<Card>,
    model: Rc<VecModel<RecapCard>>,
    /// Of the record, in pixels.
    side: u32,
    paint: Option<Paint>,
    pictures: HashMap<String, Image>,
    asked: HashSet<String>,
    /// The record was seen growing.
    grown: bool,
    /// The colour that the window takes meanwhile.
    pub tone: Option<Tone>,
    /// Rises when what is on its way is not wanted any more.
    visit: Arc<AtomicU64>,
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
    let large = glow::record(r, side * k, paint, &Shine::default());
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
        w.set_cards(ModelRc::from(self.recaps.borrow().model.clone()));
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
        on!(on_sized, |ui, side| {
            let scale = ui.window.window().scale_factor();
            let fine = if ui.dress.borrow().own.pixel_art { 0.5 } else { scale };
            ui.sized((side * fine).round().clamp(1.0, MOST as f32) as u32);
        });
        on!(on_close, |ui| ui.close_recap());
        on!(on_save, |ui| ui.save_recap());
        on!(on_look, |ui| {
            let month = ui.recaps.borrow().offered;
            ui.offered();
            month.into_iter().for_each(|m| ui.open_recap(m));
        });
        on!(on_later, |ui| ui.offered());
        on!(on_set_on, |ui, on| {
            ui.app.plays.set_on(on);
            ui.change(|s| s.recap = on);
        });
        on!(on_set_genres, |ui, on| ui.change(|s| s.genres = on));
        on!(on_forget, |ui| {
            let done = ui.app.plays.forget();
            ui.app.genres.forget();
            let mut s = ui.recaps.borrow_mut();
            (s.small, s.offered) = (HashMap::new(), None);
            let w = crate::Recap::get(&ui.window);
            w.set_offered(SharedString::new());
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
                w.set_note(SharedString::new());
                w.set_record(Image::default());
                {
                    let mut s = ui.recaps.borrow_mut();
                    let s = &mut *s;
                    (s.pictures, s.asked, s.grown) = Default::default();
                    s.recap = Some(r.clone());
                    s.tone = ui.tone_of(&r, None);
                    let own = &ui.dress.borrow().own;
                    s.paint = Some(Paint::of(&s.tone.map_or_else(|| own.clone(), |t| tone::tinted(own, t))));
                }
                ui.put_cards();
                ui.recolor(false);
                w.set_open(true);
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
                    ui.recaps.borrow_mut().recap = Some(Arc::new(r));
                    ui.put_cards();
                }
            },
        );
    }

    /// Shows the cards of the recap. Those that are there stay, so that what shows does not come in again.
    fn put_cards(&self) {
        let mut s = self.recaps.borrow_mut();
        let Some(r) = s.recap.clone() else { return };
        s.cards = cards(&r);
        let shown: Vec<_> = s.cards.iter().enumerate().map(|(i, c)| c.shown(&r, i, s.cards.len())).collect();
        while s.model.row_count() > shown.len() {
            s.model.remove(s.model.row_count() - 1);
        }
        for (i, c) in shown.into_iter().enumerate() {
            if i < s.model.row_count() { s.model.set_row_data(i, c) } else { s.model.push(c) }
        }
    }

    /// The colour of a card's cover, or that of the month's song. Pixel art and drawn themes keep theirs.
    fn tone_of(&self, r: &Recap, cover: Option<usize>) -> Option<Tone> {
        let d = self.dress.borrow();
        let fixed = d.own.pixel_art || d.scene.is_some();
        let colourful = |t: &Tone| t.strength > 0.25;
        cover.and_then(|s| r.songs[s].tone()).filter(colourful).or_else(|| month_tone(r)).filter(|_| !fixed)
    }

    /// Another card shows.
    fn turned(self: &Rc<Self>, i: usize) {
        {
            let mut s = self.recaps.borrow_mut();
            let Some((r, c)) = s.recap.clone().zip(s.cards.get(i)) else { return };
            s.tone = self.tone_of(&r, c.cover);
        }
        self.recolor(false);
        self.press(i);
        self.press(i + 1);
    }

    /// The record has this size now.
    fn sized(self: &Rc<Self>, side: u32) {
        let first = {
            let mut s = self.recaps.borrow_mut();
            if s.side != side {
                s.side = side;
                (s.pictures, s.asked) = Default::default();
            }
            !std::mem::replace(&mut s.grown, true)
        };
        let w = crate::Recap::get(&self.window);
        if first && !super::Look::get(&self.window).get_still() {
            self.grow();
        } else {
            self.press(w.get_at() as usize);
        }
    }

    /// Lets the record of the first card grow, day by day.
    fn grow(self: &Rc<Self>) {
        let s = self.recaps.borrow();
        let (Some(r), Some(paint)) = (s.recap.clone(), s.paint.clone()) else { return };
        let (side, now, visit) = (s.side, s.visit.load(Relaxed), s.visit.clone());
        drop(s);
        crate::Recap::get(&self.window).set_grows(true);
        let work = move || {
            for day in 0..=r.last_day() {
                let began = Instant::now();
                let p = glow::record(&r, side, &paint, &Shine { until: Some(day), ..Shine::default() });
                if visit.load(Relaxed) != now {
                    return;
                }
                later(move |ui| ui.grew(p, side));
                std::thread::sleep(DAY.saturating_sub(began.elapsed()));
            }
        };
        spawn(work, |ui, ()| {
            crate::Recap::get(&ui.window).set_grows(false);
            let at = crate::Recap::get(&ui.window).get_at() as usize;
            ui.press(at);
            ui.press(at + 1);
        });
    }

    fn grew(&self, p: Picture, side: u32) {
        let w = crate::Recap::get(&self.window);
        // Somebody went on already.
        if w.get_open() && w.get_at() == 0 && self.recaps.borrow().side == side {
            w.set_record(Image::from_rgba8_premultiplied(p));
        }
    }

    /// Shows the record of a card, once it is painted.
    fn press(self: &Rc<Self>, i: usize) {
        let w = crate::Recap::get(&self.window);
        let mut s = self.recaps.borrow_mut();
        let s = &mut *s;
        let (Some(r), Some(paint), Some(card)) = (s.recap.clone(), s.paint.clone(), s.cards.get(i)) else { return };
        let (key, side) = (card.key(), s.side);
        if let Some(p) = s.pictures.get(&key) {
            // The first one is still growing.
            if w.get_at() as usize == i && !(i == 0 && w.get_grows()) {
                w.set_record(p.clone());
            }
            return;
        }
        if side == 0 || !s.asked.insert(key.clone()) {
            return;
        }
        let (own, night, cover) = (card.own.clone(), card.night, card.label().map(|c| r.songs[c].thumb.clone()));
        let (app, now) = (self.app.clone(), s.visit.load(Relaxed));
        spawn(
            move || {
                let px = ((side as f32 * LABEL) as u32).max(8);
                let cover = cover.and_then(|url| images::square(&app.http, &app.paths.covers(), &url, px));
                glow::record(&r, side, &paint, &Shine { own, night, until: None, cover })
            },
            move |ui, p| {
                let at = crate::Recap::get(&ui.window).get_at() as usize;
                {
                    let mut s = ui.recaps.borrow_mut();
                    let s = &mut *s;
                    if s.visit.load(Relaxed) != now || s.side != side {
                        return;
                    }
                    s.asked.remove(&key);
                    // Only those around the one that shows stay.
                    let near: Vec<String> = s.cards.iter().skip(at.saturating_sub(1)).take(3).map(Card::key).collect();
                    s.pictures.retain(|k, _| near.contains(k));
                    s.pictures.insert(key.clone(), Image::from_rgba8_premultiplied(p));
                    if s.cards.get(at).map(Card::key).as_ref() != Some(&key) {
                        return;
                    }
                }
                ui.press(at);
            },
        );
    }

    fn close_recap(self: &Rc<Self>) {
        let w = crate::Recap::get(&self.window);
        if !w.get_open() {
            return;
        }
        w.set_open(false);
        {
            let mut s = self.recaps.borrow_mut();
            s.visit.fetch_add(1, Relaxed);
            s.tone = None;
        }
        self.recolor(false);
        self.window.invoke_take_keys();
        // Once it is out of sight, nothing of it stays.
        Timer::single_shot(GONE, || {
            later(|ui| {
                let w = crate::Recap::get(&ui.window);
                if !w.get_open() {
                    w.set_record(Image::default());
                    let mut s = ui.recaps.borrow_mut();
                    s.model.set_vec(vec![]);
                    (s.recap, s.pictures, s.asked) = Default::default();
                    s.cards.clear();
                }
            })
        });
    }

    fn save_recap(self: &Rc<Self>) {
        let (r, own) = (self.recaps.borrow().recap.clone(), self.dress.borrow().own.clone());
        let Some(r) = r else { return };
        let w = crate::Recap::get(&self.window);
        w.set_saving(true);
        w.set_note(SharedString::new());
        let theme = self.tone_of(&r, None).map_or_else(|| own.clone(), |t| tone::tinted(&own, t));
        let app = self.app.clone();
        spawn(
            move || {
                let url = r.artists.first().map(|t| r.songs[t.cover].thumb.clone()).unwrap_or_default();
                let px = if theme.pixel_art { poster::COVER / 4 } else { poster::COVER };
                let cover = images::square(&app.http, &app.paths.covers(), &url, px);
                let png = poster::png(&r, &theme, &Shine { cover, ..Shine::default() })?;
                os::keep_picture(&format!("{NAME} {}.png", r.month.key()), &png)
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
    use super::*;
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
        assert_eq!(big, ["Your November Afterglow", "3 minutes", "Tulus", "Diri", "That was November"]);
        assert_eq!(cards[1].after, "1 play of 1 song, on 1 of 30 days.");
        assert_eq!(cards[3].before, "The song of the month");
        assert!(cards[2].lines.is_empty() && cards[3].lines.is_empty());
        let what: Vec<&str> = facts(&r).iter().map(|f| f.0).collect();
        assert_eq!(what, ["Time", "Artist", "Song"]);
    }

    #[test]
    fn a_play_shines_on_the_record_and_others_step_back() {
        let r = november(&[("Diri", "Tulus", "")], &[(0, 3, 9, 200)]);
        let paint = Paint::of(&crate::theme::Theme::default());
        let light = |shine: &Shine| -> u64 {
            let p = glow::record(&r, 300, &paint, shine);
            assert_eq!(p.as_slice()[0].a, 0);
            p.as_slice().iter().map(|p| u64::from(p.r) + u64::from(p.g) + u64::from(p.b)).sum()
        };
        let (all, aside) = (light(&Shine::default()), light(&Shine { own: Some([].into()), ..Shine::default() }));
        let before = light(&Shine { until: Some(0), ..Shine::default() });
        assert!(all > aside && aside > before, "{all} {aside} {before}");
    }

    #[test]
    fn the_picture_is_whole_in_every_kind_of_look() {
        let long = "いつまでも終わらない夏の夜に、君と聴いた歌をもう一度だけ聴かせてほしい という とても長い題名";
        let r = november(&[(long, "Tulus", "")], &[(0, 3, 9, 200), (0, 30, 23, 200)]);
        for pixel_art in [false, true] {
            let theme = crate::theme::Theme { pixel_art, ..Default::default() };
            let png = poster::png(&r, &theme, &Shine::default()).unwrap();
            let img = image::load_from_memory(&png).unwrap().to_rgb8();
            assert_eq!(img.dimensions(), (1080, 1920));
            // Something is written below the record.
            let first = *img.get_pixel(20, 1500);
            assert!((88..900).any(|x| img.get_pixel(x, 1215)[0].abs_diff(first[0]) > 80));
        }
    }
}
