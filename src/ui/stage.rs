//! Where the pictures of a recap are played: it puts the words of a card into their places, and a thread paints one
//! frame after the other while the recap is open. `lights` is the painter.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, TryRecvError, channel},
    },
    time::{Duration, Instant},
};

use lights::{Cover, Play, Rgb, Scene, Shape, Show, Word, cover_side, tall};

use super::{
    App,
    images::{self, Pixels},
    letters::{Block, Letters},
    recaps::{Card, Kind},
};
use crate::{
    log, os,
    recap::Recap,
    tone::{Tone, lamp},
};

/// No more pictures a second than the eye wants. A processor that is too slow for so many gets more time for each.
const LEAST: Duration = Duration::from_micros(13_300);
/// Two pictures: one shows while the other is painted.
const PICTURES: usize = 2;
const WHITE: [Rgb; 2] = [[1.0; 3]; 2];

fn hex(c: u32) -> Rgb {
    [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0)
}

fn rgb(c: [u8; 3]) -> Rgb {
    c.map(|c| f32::from(c) / 255.0)
}

/// For songs whose cover's colour nobody knows, by their artist.
const PLAIN: [u32; 6] = [0xffab52, 0xff5478, 0x5aa9ff, 0xffd35c, 0x5fe0bd, 0xbf8bff];
const GENRES: [u32; 5] = [0xff9a5c, 0x62b0ff, 0xff6fae, 0xffd66b, 0x5fe6c4];

/// The sky of a card, from above down to the horizon, and the colour that its title goes over into.
fn sky(kind: &Kind) -> ([u32; 4], u32) {
    match kind {
        Kind::Intro | Kind::Month => ([0x150f3d, 0x5a1d68, 0xd23a55, 0xff9a4a], 0xffd9b0),
        Kind::Time(_) => ([0x120b34, 0x33208a, 0x9a3aa8, 0xff7d6e], 0xe3c4ff),
        Kind::Genres(_) => ([0x071a3e, 0x0c4a78, 0x5b3a94, 0xe2605e], 0xffcfae),
        Kind::Artist => ([0x1a0716, 0x5c1024, 0xc03a1c, 0xffb14e], 0xffd29a),
        Kind::Album => ([0x1b2450, 0x7a3258, 0xd9705c, 0xffd08a], 0xffd9a8),
        Kind::Song(..) | Kind::Again(_) => ([0x060d33, 0x123a86, 0x2f78c4, 0xffb57e], 0xbfe2ff),
        Kind::Days(_) => ([0x0b1030, 0x2a2a6c, 0x8a4a9a, 0xffa27a], 0xffd0c0),
        Kind::Night => ([0x05061c, 0x141046, 0x46206e, 0xc2486e], 0xffc4d2),
    }
}

/// The sky in the colours of a cover: its own in the middle, deeper above, and warm at the horizon.
fn dusk(t: Tone) -> ([Rgb; 4], Rgb) {
    let turn = |by: f32| Tone { hue: t.hue + by, ..t };
    let warm = Tone { hue: 1.15, strength: t.strength.max(0.6) };
    let all =
        [lamp(turn(-0.5), 0.17, 0.08), lamp(turn(-0.25), 0.36, 0.14), lamp(t, 0.57, 0.17), lamp(warm, 0.83, 0.13)];
    (all.map(rgb), rgb(lamp(t, 0.9, 0.07)))
}

/// The room for the pictures, in pixels, with so many to a pixel of the design; and what of it the system covers.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct View {
    pub w: usize,
    pub h: usize,
    pub scale: f32,
    pub head: f32,
    pub foot: f32,
}

pub(super) fn plays(r: &Recap) -> Vec<Play> {
    // The song and its video are one.
    let mut of = HashMap::new();
    for (i, t) in r.tracks.iter().enumerate() {
        t.own.iter().for_each(|s| _ = of.insert(*s, i as u32));
    }
    let colors: Vec<Rgb> = (r.songs.iter())
        .map(|s| {
            s.tone().filter(|t| t.strength > 0.15).map_or_else(
                || {
                    let mut h = DefaultHasher::new();
                    s.artist.hash(&mut h);
                    hex(PLAIN[(h.finish() % PLAIN.len() as u64) as usize])
                },
                |t| rgb(lamp(t, 0.78, 0.17)),
            )
        })
        .collect();
    let days = r.month.days() as f32;
    let play = |l: &crate::recap::Light| {
        let day = l.minute as f32 / 1440.0;
        Play {
            month: ((l.day - 1) as f32 + day) / days,
            day,
            song: of.get(&l.song).copied().unwrap_or(u32::MAX),
            color: colors[l.song],
        }
    };
    r.lights.iter().map(play).collect()
}

/// The points of a number, one unit high.
fn digits(text: &str, letters: &mut Letters) -> Vec<[f32; 2]> {
    let b = letters.write(text, true, 300.0, f32::MAX, 1);
    let on = |(i, m): (usize, &u8)| (*m > 120).then_some((i % b.w, i / b.w));
    let all: Vec<(usize, usize)> = b.mask.iter().enumerate().filter_map(on).collect();
    let ends = |v: &mut dyn Iterator<Item = usize>| v.fold((usize::MAX, 0), |e, v| (e.0.min(v), e.1.max(v)));
    let ((x0, x1), (y0, y1)) = (ends(&mut all.iter().map(|p| p.0)), ends(&mut all.iter().map(|p| p.1)));
    if all.is_empty() {
        return vec![];
    }
    let k = (1.75 / (y1 - y0 + 1) as f32).min(2.5 / (x1 - x0 + 1) as f32);
    let middle = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0);
    // Every other point of every other row is enough for all lights.
    let even = all.into_iter().filter(|(x, y)| x % 2 == 0 && y % 2 == 0);
    even.map(|(x, y)| [(x as f32 - middle.0) * k, (middle.1 - y as f32) * k]).collect()
}

/// Puts what is written into its places.
struct Desk<'a> {
    letters: &'a mut Letters,
    scale: f32,
    words: Vec<Word>,
}

impl Desk<'_> {
    fn write(&mut self, text: &str, large: bool, size: f32, width: f32, lines: usize) -> Block {
        self.letters.write(text, large, size * self.scale, width * self.scale, lines)
    }

    fn high(&self, b: &Block) -> f32 {
        b.h as f32 / self.scale
    }

    fn wide(&self, b: &Block) -> f32 {
        (b.w - 2 * b.pad) as f32 / self.scale
    }

    fn put(&mut self, b: Block, x: f32, y: f32, ink: [Rgb; 2], at: f32, lit: bool) {
        let x = (x * self.scale).round() as i32 - b.pad as i32;
        self.words.push(Word::new((x, (y * self.scale).round() as i32), b.w, b.mask, ink, at, lit));
    }
}

/// The picture of a card with its words, without its cover.
pub(super) fn scene(r: &Recap, card: &Card, last: bool, v: &View, letters: &mut Letters) -> Scene {
    let k = v.scale;
    let (w, h) = (v.w as f32 / k, v.h as f32 / k);
    let tall = tall((v.w, v.h), k);
    let shape = match &card.kind {
        Kind::Intro => Shape::Sunset,
        Kind::Time(n) => Shape::Time { digits: digits(n, letters) },
        Kind::Genres(all) => Shape::Genres(all.iter().zip(GENRES).map(|(share, c)| (hex(c), *share)).collect()),
        Kind::Artist => Shape::Artist,
        Kind::Album => Shape::Album,
        Kind::Song(song, plays) => Shape::Song { song: *song, plays: *plays },
        Kind::Again(plays) => Shape::Again { plays: *plays },
        Kind::Days(song) => Shape::Days { song: *song },
        Kind::Night => Shape::Night,
        Kind::Month => Shape::Month,
    };
    let own = card.cover.and_then(|c| r.songs[c].tone()).filter(|t| t.strength > 0.25);
    let own = own.filter(|_| !matches!(card.kind, Kind::Night)).map(dusk);
    let (sky, ink) = own.unwrap_or_else(|| {
        let (sky, ink) = sky(&card.kind);
        (sky.map(hex), hex(ink))
    });
    let ink = [[1.0; 3], ink];
    // When the title comes, and what stands before it.
    let (at, seconds) = match card.kind {
        Kind::Time(_) => (3.3, 11.0),
        Kind::Song(..) => (4.2, 13.0),
        Kind::Intro => (0.9, 8.5),
        Kind::Month => (0.9, 14.0),
        _ => (0.7, 9.5),
    };
    let early = if at > 2.0 { 0.3 } else { at - 0.2 };
    let line_at = |i: usize| at + 0.85 + i as f32 * 0.09;
    let mut d = Desk { letters, scale: k, words: vec![] };
    let (top, foot) = (v.head + if tall { 84.0 } else { 64.0 }, v.foot + if last { 84.0 } else { 24.0 });
    let genres = match &card.kind {
        Kind::Genres(shares) => Some(shares),
        _ => None,
    };
    let hero = matches!(card.kind, Kind::Intro);

    if hero && !tall {
        let (left, room) = (w * 0.06, w * 0.88);
        let y = (h * 0.11).max(top);
        let before = d.write(&card.before, true, (w * 0.04).clamp(30.0, 58.0), room * 0.5, 1);
        let after = d.write(&card.after, false, (w * 0.017).clamp(18.0, 23.0), (room * 0.44).min(420.0), 5);
        let title = d.letters.title(&card.big, room * k, h * 0.4 * k);
        let (head, side) = (d.high(&before), d.high(&after));
        let x = left + room - d.wide(&after);
        let title_y = y + head.max(side) + 4.0;
        // Both stand on the title.
        d.put(before, left, title_y - head - 4.0, ink, early, false);
        d.put(after, x, title_y - side - 8.0, WHITE, at + 0.7, false);
        d.put(title, left, title_y, ink, at, true);
    } else if let (Some(shares), false) = (genres, tall) {
        let (left, room) = (w * 0.065, w * 0.87);
        let mut y = (h * 0.13).max(top);
        let before = d.write(&card.before, false, (w * 0.02).clamp(20.0, 27.0), room, 2);
        let title = d.letters.title(&card.big, w * 0.6 * k, h * 0.34 * k);
        let high = d.high(&before);
        d.put(before, left, y, WHITE, early, false);
        y += high + 6.0;
        let high = d.high(&title);
        d.put(title, left, y, ink, at, true);
        y += high;
        if !card.after.is_empty() {
            let after = d.write(&card.after, false, (w * 0.0145).clamp(17.0, 20.0), 420.0, 3);
            d.put(after, left, y, WHITE, at + 0.7, false);
        }
        let wide = (room - 24.0 * 4.0) / 5.0;
        let size = (w * 0.062).clamp(48.0, 92.0).min(h * 0.14);
        for (i, ((name, much), c)) in card.lines.iter().zip(GENRES).enumerate().take(shares.len()) {
            let x = left + i as f32 * (wide + 24.0);
            let name = d.write(name, false, 19.0, wide, 2);
            let much = d.write(much, true, size, wide, 1);
            let bottom = h * 0.89 - v.foot;
            let y = bottom - size * 0.35 - 34.0;
            d.put(name, x, bottom - 34.0, WHITE, line_at(i), false);
            let c = hex(c).map(|c| 0.22 + 0.78 * c);
            d.put(much, x, y - size * 0.6, [c; 2], line_at(i), false);
        }
    } else {
        let (left, room) = if tall { (22.0, w - 44.0) } else { (w * 0.065, w * 0.385) };
        let side = if tall { room } else { room.min(430.0) };
        let (mut grows, mut rows) = (1.0f32, card.lines.len());
        // As much as there is room for: fewer lines first, and then a smaller title.
        loop {
            let mut blocks = vec![];
            let mut y = 0.0;
            if !card.before.is_empty() {
                let size = if hero {
                    42.0
                } else if tall {
                    20.0
                } else {
                    (w * 0.02).clamp(20.0, 27.0)
                };
                let b = d.write(&card.before, hero, size, room, 2);
                let high = d.high(&b);
                blocks.push((b, left, y, if hero { ink } else { WHITE }, early, false));
                y += high + if hero { 0.0 } else { 6.0 };
            }
            let most = h * if tall {
                0.2
            } else if card.lines.is_empty() {
                0.46
            } else {
                0.4
            };
            let title = d.letters.title(&card.big, room * k, most * grows * k);
            let high = d.high(&title);
            blocks.push((title, left, y, ink, at, true));
            y += high + 2.0;
            if !card.after.is_empty() {
                let size = if tall { 17.0 } else { (w * 0.0145).clamp(17.0, 20.0) };
                let b = d.write(&card.after, false, size, room.min(size * 21.0), 6);
                let high = d.high(&b);
                blocks.push((b, left, y, WHITE, at + 0.7, false));
                y += high;
            }
            y += if tall { 10.0 } else { 20.0 };
            for (i, (name, value)) in card.lines.iter().take(rows).enumerate() {
                let size = if tall { 27.0 } else { (w * 0.025).clamp(27.0, 36.0) };
                let color = genres.map_or(WHITE, |_| [hex(GENRES[i % 5]).map(|c| 0.22 + 0.78 * c); 2]);
                let value = d.write(value, true, size, side * 0.64, 2);
                let name = d.write(name, false, if tall { 17.0 } else { 18.0 }, side - d.wide(&value) - 18.0, 2);
                let high = d.high(&value).max(d.high(&name)) + 1.0;
                let (value_x, middle) = (left + side - d.wide(&value), y + high / 2.0);
                let (name_y, value_y) = (middle - d.high(&name) / 2.0, middle - d.high(&value) / 2.0);
                blocks.push((name, left, name_y, WHITE, line_at(i), false));
                blocks.push((value, value_x, value_y, color, line_at(i), false));
                y += high;
            }
            // On a tall screen the picture needs its part.
            let room = if tall && !last { h * 0.52 - v.foot * 0.5 } else { h - top - foot };
            let fits = y <= room;
            if !fits && rows > 2 {
                rows -= 1;
                continue;
            }
            if !fits && grows > 0.45 {
                grows *= 0.8;
                continue;
            }
            if !fits && rows > 0 {
                rows -= 1;
                continue;
            }
            let from = if tall { top } else { (h * 0.52 - y / 2.0).min(h - foot - y).max(top) };
            for (b, x, y, ink, at, lit) in blocks {
                d.put(b, x, from + y, ink, at, lit);
            }
            break;
        }
    }
    // The buttons, above and on the last card below, and the song that is heard.
    let mut clear = vec![
        [w - if tall { 304.0 } else { 240.0 }, v.head + 20.0, w, v.head + 68.0],
        [w * 0.6, h - v.foot - 20.0, w, h - v.foot],
    ];
    if last {
        clear.push([0.0, h - v.foot - 72.0, (w * 0.065).max(22.0) + 260.0, h - v.foot - 16.0]);
    }
    // Longer words need more time.
    let more = (card.after.chars().count() as f32 - 70.0).max(0.0) / 20.0;
    Scene {
        shape,
        sky,
        seconds: seconds + more,
        words: d.words,
        clear: clear.into_iter().map(|c| c.map(|v| v * k)).collect(),
        cover: None,
        last,
    }
}

/// A picture that is done, for the window to show.
pub(super) struct Frame {
    pub pixels: Pixels,
    pub card: usize,
    /// How far through the card it is, 0 to 1.
    pub way: f32,
    /// Seconds until the next one comes.
    pub left: f32,
}

pub(super) enum Say {
    /// The cards changed; the one that shows did not.
    Cards(Arc<Recap>, Arc<Vec<Card>>),
    Turn(usize),
    Room(View),
    Hold(bool),
    /// A picture that shows no more.
    Back(Pixels),
    Cover(usize, usize, Option<Pixels>),
}

/// The thread that paints, for as long as this is there.
pub(super) struct Stage(Sender<Say>);

struct Work {
    app: Arc<App>,
    heard: Receiver<Say>,
    say: Sender<Say>,
    recap: Arc<Recap>,
    cards: Arc<Vec<Card>>,
    letters: Letters,
    show: Show,
    at: usize,
    view: Option<View>,
    scene: Option<Scene>,
    /// By song, with the size they were asked for in.
    covers: HashMap<usize, (usize, Option<Pixels>)>,
    /// How many pictures may be painted before one comes back, and those that did.
    free: usize,
    back: Vec<Pixels>,
    held: bool,
    calm: bool,
    /// Something changed that must show, though nothing moves.
    news: bool,
}

impl Stage {
    pub fn open(
        app: Arc<App>,
        recap: Arc<Recap>,
        cards: Arc<Vec<Card>>,
        (pixel, calm): (bool, bool),
        shown: impl Fn(Frame) + Send + 'static,
    ) -> Stage {
        let (say, heard) = channel();
        let mine = say.clone();
        let run = move || {
            let work = Work {
                app,
                heard,
                say: mine,
                show: Show::new(&plays(&recap)),
                recap,
                cards,
                letters: Letters::new(pixel),
                at: 0,
                view: None,
                scene: None,
                covers: HashMap::new(),
                free: PICTURES,
                back: vec![],
                held: false,
                calm,
                news: false,
            };
            work.run(shown);
        };
        if let Err(e) = std::thread::Builder::new().name("recap".into()).spawn(run) {
            log::line(&format!("no thread for the recap: {e}"));
        }
        Stage(say)
    }

    pub fn say(&self, what: Say) {
        let _ = self.0.send(what);
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // The thread has a sender itself, so it is told; no card has this number.
        self.say(Say::Turn(usize::MAX));
    }
}

impl Work {
    fn run(mut self, shown: impl Fn(Frame)) {
        let mut last = Instant::now();
        let mut cost = Duration::ZERO;
        loop {
            let moves = self.scene.as_ref().is_some_and(|s| !self.held && !self.calm && !self.show.rests(s));
            let heard = if (moves || self.news) && self.free > 0 && self.scene.is_some() {
                self.heard.try_recv()
            } else {
                self.heard.recv().map_err(|_| TryRecvError::Disconnected)
            };
            match heard {
                Ok(Say::Turn(usize::MAX)) | Err(TryRecvError::Disconnected) => return,
                Ok(what) => {
                    self.hear(what);
                    continue;
                }
                Err(TryRecvError::Empty) => {}
            }
            let (Some(scene), Some(v)) = (&self.scene, self.view) else { continue };
            if moves {
                os::beat(last, LEAST.max(cost * 9 / 8));
            }
            let dt = if moves { last.elapsed().as_secs_f32().min(0.05) } else { 0.0 };
            last = Instant::now();
            let mut p = self.back.pop().unwrap_or_else(|| Pixels::new(v.w as u32, v.h as u32));
            if self.calm {
                self.show.still(scene, (v.w, v.h), v.scale, p.make_mut_bytes());
            } else {
                self.show.frame(scene, dt, (v.w, v.h), v.scale, p.make_mut_bytes());
            }
            // Slowly, for an even pace is smoother than one that follows each picture.
            cost = (cost * 31 + last.elapsed()) / 32;
            (self.news, self.free) = (false, self.free - 1);
            let way = if self.calm { 0.0 } else { self.show.way(scene) };
            shown(Frame { pixels: p, card: self.at, way, left: (1.0 - way) * scene.seconds });
        }
    }

    fn hear(&mut self, what: Say) {
        match what {
            Say::Cards(r, cards) => (self.recap, self.cards) = (r, cards),
            Say::Turn(i) => {
                self.at = i;
                self.set(true);
            }
            Say::Room(v) => {
                if self.view != Some(v) {
                    let first = self.view.replace(v).is_none();
                    self.back.clear();
                    self.set(first);
                }
            }
            Say::Hold(on) => self.held = on,
            Say::Back(p) => {
                self.free += 1;
                if self.view.is_some_and(|v| (p.width() as usize, p.height() as usize) == (v.w, v.h)) {
                    self.back.push(p);
                }
            }
            Say::Cover(song, px, p) => {
                if let Some(c) = self.covers.get_mut(&song).filter(|c| c.0 == px) {
                    c.1 = p;
                    self.lay_cover();
                }
            }
        }
    }

    /// Makes the scene of the card that shows; `turns` when it is another one than before.
    fn set(&mut self, turns: bool) {
        let Some(v) = self.view else { return };
        let Some(card) = self.cards.get(self.at) else { return };
        let mut old = self.scene.take();
        let to = scene(&self.recap, card, self.at + 1 == self.cards.len(), &v, &mut self.letters);
        self.scene = Some(to);
        self.news = true;
        self.fetch(&v);
        self.lay_cover();
        if let Some(to) = self.scene.as_ref().filter(|_| turns) {
            self.show.turn(old.as_mut(), to);
        }
    }

    /// Fetches the covers of this card and the next; others need not stay.
    fn fetch(&mut self, v: &View) {
        let near: Vec<(usize, usize)> = (self.cards.iter().skip(self.at).take(2))
            .filter_map(|c| Some((c.cover?, cover_side(&c.kind.like(), (v.w, v.h), v.scale))))
            .collect();
        self.covers.retain(|song, c| near.contains(&(*song, c.0)));
        for (song, px) in near {
            if self.covers.contains_key(&song) {
                continue;
            }
            self.covers.insert(song, (px, None));
            let (app, say, url) = (self.app.clone(), self.say.clone(), self.recap.songs[song].thumb.clone());
            let fetch = move || {
                let p = images::square(&app.http, &app.paths.covers(), &url, px as u32);
                let _ = say.send(Say::Cover(song, px, p));
            };
            if let Err(e) = std::thread::Builder::new().name("cover".into()).spawn(fetch) {
                log::line(&format!("no thread for a cover: {e}"));
            }
        }
    }

    fn lay_cover(&mut self) {
        let song = self.cards.get(self.at).and_then(|c| c.cover);
        let found = song.and_then(|s| self.covers.get(&s)).and_then(|c| c.1.as_ref());
        if let (Some(p), Some(s)) = (found, &mut self.scene) {
            s.cover = Some(Cover::new(p.width() as usize, p.as_bytes()));
            self.news = true;
        }
    }
}
