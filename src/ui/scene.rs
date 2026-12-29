//! Scenes that change with the song. `tools/record.py` of the repository `nadavoria-themes` records each
//! from its drawing: shapes, and where they are at some of 3840 moments. Between two of these they go
//! evenly from one to the next. Here they are painted at the window's size, in tiles, and as little of
//! that as possible: every few seconds a picture of how it will look is made, and what changes slowly
//! fades from one to the next. Only what moves so far that this would show is painted again and again,
//! between what lies under it and over it. A light theme has no such picture, but some that stand still
//! and are painted once for a size.

use std::{
    borrow::Cow,
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

use serde::{Deserialize, Deserializer, de::Error as _};
use slint::{Image, Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, Path, PathBuilder, PathSegment,
    Pixmap, PixmapPaint, Point, RadialGradient, Rect, Shader, SpreadMode, Stroke, StrokeDash, Transform,
};

use crate::{
    pack::{Art, Pack},
    theme::{Rgba, Theme, hex},
    tone::contrast,
};

/// Into so many moments a recording divides the song.
const MOMENTS: f32 = 3840.0;
/// From one picture of the slow changes to the next, about four seconds.
const SPAN: f32 = 64.0;
/// How much of it is over when the next one is made.
const DUE: f32 = 0.4;
/// What goes further than this in that time, in units of the scene, is painted as it moves.
const FAST: f32 = 2.2;
const TILE: u32 = 128;
/// The picture's part of a scene lies at its right end: 670 x 604 of 1200, which `column` pixels show.
const WIDE: f32 = 1200.0;
const PART: f32 = 670.0;
const HIGH: f32 = 604.0;
/// As wide as the progress lines and the player's ornament are drawn.
const BAR: f32 = 440.0;
const PANEL: f32 = 2600.0;
/// A band of the equalizer, as `ui/equalizer.slint` has it.
const FADER: (f32, f32) = (44.0, 192.0);
/// So far an ornament of a light theme rises above the player, as `ui/playbar.slint` has it.
pub const OVER: f32 = 24.0;
/// The drawings behind a light theme's window, and in its floating one.
const GROUND: (f32, f32) = (3840.0, 2160.0);
const FLOAT: (f32, f32) = (1200.0, 600.0);
/// In a window that is so wide or wider the halves go to and fro between the two others, for they would
/// show what lies in the middle of the drawing twice. From there on that piece is never stretched or
/// narrowed by more than a sixth; a little below it would be a quarter. Letters are no good in it.
/// Ornaments lie nearer to the edge, and what joins the drawing's own halves further in.
const TURNS: f32 = 1292.0;
const TURN: (f32, f32) = (456.0, 532.0);
/// Under words each part of a colour lies nearer to the ground's than this.
const QUIET: u8 = 40;
/// How well words can be read, at the least.
const READS: f32 = 4.5;

/// Nothing in a scene lies further away or is larger than this, however its groups move it; ours reach
/// 2600. A wide window makes it up to twenty times as large, and tiny-skia panics from some 100 million on.
const FAR: f32 = 10_000.0;
/// So many nanoseconds the progress line, a band of the equalizer, the player's ornament and the floating window's
/// drawing may take at their own size, as `Node::work` guesses them: the window waits for them. Then the
/// ground and the scene, which only hold back the next picture. Ours take up to 8, 4, 120, 280, 1,500
/// and 2,400 million.
const MAX_WORK: [f32; 6] = [20e6, 20e6, 160e6, 350e6, 20e9, 20e9];
/// So many dashes any drawing may have, as `Node::dashes` counts them; ours have up to 2 880.
const MAX_DASHES: f32 = 20_000.0;
/// So many points a shape may have, for the edges of all of them are in the memory at once; ours have up
/// to 30,241.
const MAX_POINTS: usize = 100_000;
/// So long one shape takes, each row that an edge goes through, and each pixel, or one that shines through
/// or is clipped; twice that in a gradient.
const SHAPE: f32 = 8000.0;
const EDGE: f32 = 200.0;
/// Each point of an outline that moves, and each pixel of a clip that a part copies.
const POINT: f32 = 300.0;
const COPY: f32 = 0.1;
const PIXEL: f32 = 3.0;
const BLEND: f32 = 20.0;
/// So many colours a gradient may have, for each pixel looks through them all; ours have up to 6.
const MAX_STOPS: usize = 16;

/// What stays, or what is there at some moments.
#[derive(Deserialize)]
#[serde(untagged)]
enum Track<T> {
    Keyed { t: Vec<u16>, v: Vec<Option<T>> },
    Always(T),
}

/// What can be on its way from one value to another.
trait Way: Clone {
    /// How many times the change can be seen, or nothing if no way leads from one to the other.
    fn far(&self, _to: &Self) -> Option<f32> {
        None
    }
    fn mix(&self, _to: &Self, _u: f32) -> Self {
        self.clone()
    }
}

/// Three quarters of a pixel, or this much of what else is told in numbers, cannot be seen in what moves.
const SMALL: f32 = 0.75;

fn mix(a: f32, b: f32, u: f32) -> f32 {
    a + (b - a) * u
}

impl Way for u8 {}
impl Way for usize {}
impl Way for String {}

impl Way for f32 {
    fn far(&self, to: &f32) -> Option<f32> {
        // Widths, lengths, and what goes from 0 to 1.
        Some((to - self).abs() / if self.max(*to) <= 1.0 { 0.02 } else { SMALL })
    }
    fn mix(&self, to: &f32, u: f32) -> f32 {
        mix(*self, *to, u)
    }
}

impl Way for Vec<f32> {
    fn far(&self, to: &Self) -> Option<f32> {
        let most = self.iter().zip(to).fold(0.0, |m: f32, (a, b)| m.max((a - b).abs()));
        (self.len() == to.len()).then_some(most / SMALL)
    }
    fn mix(&self, to: &Self, u: f32) -> Self {
        self.iter().zip(to).map(|(a, b)| mix(*a, *b, u)).collect()
    }
}

impl Way for [f32; 6] {
    fn far(&self, to: &Self) -> Option<f32> {
        // What turns or grows is some 60 large.
        let by = |i: usize| (to[i] - self[i]).abs() * if i < 4 { 60.0 } else { 1.0 };
        Some((0..6).map(by).fold(0.0, f32::max) / SMALL)
    }
    fn mix(&self, to: &Self, u: f32) -> Self {
        std::array::from_fn(|i| mix(self[i], to[i], u))
    }
}

impl<T> Track<T> {
    fn values(&self) -> impl Iterator<Item = &T> {
        let (always, keyed) = match self {
            Track::Always(v) => (Some(v), [].as_slice()),
            Track::Keyed { v, .. } => (None, v.as_slice()),
        };
        always.into_iter().chain(keyed.iter().flatten())
    }

    /// Whether the moments follow each other, each with its value, and all the values are `ok`.
    fn sound(&self, ok: impl Fn(&T) -> bool) -> bool {
        let follow = |t: &[u16], n: usize| !t.is_empty() && t.len() == n && t.is_sorted_by(|a, b| a < b);
        !matches!(self, Track::Keyed { t, v } if !follow(t, v.len())) && self.values().all(ok)
    }
}

fn sound<T>(track: &Option<Track<T>>, ok: impl Fn(&T) -> bool) -> bool {
    track.as_ref().is_none_or(|t| t.sound(ok))
}

impl<T: Way> Track<T> {
    /// With `rests` it moves only as soon as that can be seen.
    fn at(&self, now: f32, rests: bool) -> Option<Cow<'_, T>> {
        let (t, v) = match self {
            Track::Always(v) => return Some(Cow::Borrowed(v)),
            Track::Keyed { t, v } => (t, v),
        };
        let i = t.partition_point(|s| *s as f32 <= now).checked_sub(1)?;
        let a = v.get(i)?.as_ref()?;
        let Some((b, far)) = v.get(i + 1).and_then(Option::as_ref).and_then(|b| Some((b, a.far(b)?))) else {
            return Some(Cow::Borrowed(a));
        };
        let (from, long) = (t[i] as f32, (t[i + 1] - t[i]) as f32);
        let rest = rest(long, far);
        let now = if rests && rest > 0.0 { (now / rest).floor() * rest } else { now };
        let u = (now - from).max(0.0) / long;
        Some(if u > 0.0 { Cow::Owned(a.mix(b, u)) } else { Cow::Borrowed(a) })
    }

    /// When `at` will next give something else.
    fn until(&self, now: f32) -> f32 {
        let Track::Keyed { t, v } = self else { return f32::INFINITY };
        let next = t.partition_point(|s| *s as f32 <= now);
        let end = t.get(next).map_or(f32::INFINITY, |t| *t as f32);
        let pair = next.checked_sub(1).and_then(|i| Some((i, v.get(i)?.as_ref()?, v.get(next)?.as_ref()?)));
        match pair.and_then(|(i, a, b)| Some((i, a.far(b)?))) {
            Some((i, far)) => {
                let rest = rest((t[next] - t[i]) as f32, far);
                end.min(((now / rest).floor() + 1.0) * rest)
            }
            None => end,
        }
    }

    /// How far it goes in that time; endlessly far where it comes or goes at once.
    fn way(&self, from: f32, to: f32) -> f32 {
        let Track::Keyed { t, v } = self else { return 0.0 };
        let first = t.partition_point(|s| *s as f32 <= from).saturating_sub(1);
        let pairs = t.windows(2).zip(v.windows(2)).skip(first).take_while(|(t, _)| (t[0] as f32) < to);
        pairs
            .map(|(t, v)| {
                let (a, b) = (t[0] as f32, t[1] as f32);
                match v[0].as_ref().zip(v[1].as_ref()).and_then(|(a, b)| a.far(b)) {
                    Some(far) => far * SMALL * (b.min(to) - a.max(from)) / (b - a),
                    None if b <= to && (v[0].is_some() || v[1].is_some()) => f32::INFINITY,
                    None => 0.0,
                }
            })
            .sum()
    }
}

/// How long something may stay as it is that goes so far in that time. Halves of halves of SPAN, so
/// that much changes at once.
fn rest(long: f32, far: f32) -> f32 {
    (long / far).log2().round().exp2().min(SPAN)
}

fn until<T: Way>(track: &Option<Track<T>>, now: f32) -> f32 {
    track.as_ref().map_or(f32::INFINITY, |t| t.until(now))
}

fn at<T: Way>(track: &Option<Track<T>>, now: f32) -> Option<Cow<'_, T>> {
    track.as_ref()?.at(now, true)
}

fn way<T: Way>(track: &Option<Track<T>>, (from, to): (f32, f32)) -> f32 {
    track.as_ref().map_or(0.0, |t| t.way(from, to))
}

/// One shape, or a group with `k`. The names are those of the recording.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Node {
    k: Vec<Node>,
    hide: Option<Track<u8>>,
    m: Option<Track<[f32; 6]>>,
    o: Option<Track<f32>>,
    /// Its clip, by number.
    c: Option<Track<usize>>,
    d: Option<Track<Outline>>,
    f: Option<Track<Ink>>,
    /// The fill is by even and odd.
    e: Option<Track<u8>>,
    s: Option<Track<Ink>>,
    w: Option<Track<f32>>,
    cap: Option<Track<String>>,
    join: Option<Track<String>>,
    dash: Option<Track<Vec<f32>>>,
    off: Option<Track<f32>>,
}

impl Node {
    /// How much larger its own `m` makes it at most, and how far off that moves it.
    fn spread(&self) -> (f32, f32) {
        self.m.iter().flat_map(Track::values).fold((1.0, 0.0), |(grows, moves), m| {
            let grows = f32::max(grows, m[0].abs() + m[2].abs()).max(m[1].abs() + m[3].abs());
            (grows, f32::max(moves, m[4].abs()).max(m[5].abs()))
        })
    }

    /// How far its points lie off, and at least 1: a line at 0, 0 has its width, too.
    fn far(&self) -> f32 {
        let points = self.d.iter().flat_map(Track::values).flat_map(|d| &d.0).flat_map(|p| p.points());
        points.fold(1.0, |far, p| far.max(p.x.abs()).max(p.y.abs()))
    }

    fn paths(&self) -> impl Iterator<Item = &Path> {
        self.d.iter().flat_map(Track::values).flat_map(|d| &d.0)
    }

    /// How many dashes its own line has at most.
    fn dashes(&self) -> f32 {
        // Twice, for a closed line goes back as far at most. What moves is never longer than at both ends.
        let long = |p: &Path| p.points().windows(2).map(|p| p[0].distance(p[1])).sum::<f32>() * 2.0;
        let long = self.paths().map(long).fold(0.0, f32::max);
        // The groups do not matter: a line is cut before it is made larger.
        let dashes = |d: &Vec<f32>| d.len() as f32 * (1.0 + long / d.iter().sum::<f32>()) / 2.0;
        self.dash.iter().flat_map(Track::values).map(dashes).fold(0.0, f32::max)
    }

    fn all_dashes(&self) -> f32 {
        self.dashes() + self.k.iter().map(Node::all_dashes).sum::<f32>()
    }

    /// About how many nanoseconds it takes at most to paint it into a picture so `wide` and `high`, by what
    /// it covers and how far its edges go down. `clips` says it of each clip, and is nothing for one
    /// of these; `m` is how the groups around it turn and stretch it, without signs, and `pixel` what one takes.
    fn work(&self, scene: &Scene, clips: Option<&[f32]>, m: [f32; 4], (wide, high): (f32, f32), pixel: f32) -> f32 {
        let m = match &self.m {
            None => m,
            Some(own) => {
                let own = own.values().fold([0.0_f32; 4], |all, v| std::array::from_fn(|i| all[i].max(v[i].abs())));
                let [a, b, c, d] = own;
                [m[0] * a + m[2] * b, m[1] * a + m[3] * b, m[0] * c + m[2] * d, m[1] * c + m[3] * d]
            }
        };
        // Within a clip each shape and each layer has a copy of it.
        let copy = if pixel == BLEND && (self.k.is_empty() || self.layer()) { COPY * wide * high } else { 0.0 };
        let pixel = if self.c.is_some() { BLEND } else { pixel };
        let ink = |ink: &Option<Track<Ink>>| {
            let all = ink.iter().flat_map(Track::values).map(|i| match i {
                Ink::Flat([_, _, _, 255]) if self.o.is_none() => pixel,
                Ink::Flat(_) => BLEND,
                Ink::Gradient(i) => scene.gradients.get(*i).map_or(0.0, |g| 2.0 * BLEND + g.stops.len() as f32),
            });
            all.fold(0.0, f32::max)
        };
        let fill = if clips.is_some() { ink(&self.f) } else { PIXEL };
        let stroke = ink(&self.s);
        let line = self.w.iter().flat_map(Track::values).fold(1.0, |a: f32, w| a.max(*w));
        let (across, down) = (line * (m[0] + m[2]), line * (m[1] + m[3]));
        let dashes = self.dashes();
        let point = if matches!(self.d, Some(Track::Keyed { .. })) { POINT } else { 0.0 };
        let own = self.paths().map(|p| {
            let (b, n) = (p.bounds(), p.points().len() as f32);
            // What it covers with so much around it.
            let (w, h) = (m[0] * b.width() + m[2] * b.height(), m[1] * b.width() + m[3] * b.height());
            let area = |x: f32, y: f32| (w + x + 2.0).min(wide) * (h + y + 2.0).min(high);
            // How far it goes across and down; twice, as in `dashes`.
            let far = p.points().windows(2).map(|p| ((p[0].x - p[1].x).abs(), (p[0].y - p[1].y).abs()));
            let (goes, falls) = far.fold((0.0, 0.0), |(goes, falls), (x, y)| {
                let (x, y) = (m[0] * x + m[2] * y, m[1] * x + m[3] * y);
                (goes + (x + y) * 2.0, falls + (y + 1.0).min(high) * 2.0)
            });
            let thick = across.max(down) + 2.0;
            let line = area(across * 2.0, down * 2.0).min((goes + n * thick) * thick);
            // Both sides of a line, and its corners and ends.
            let sides = falls * 2.0 + (n + dashes) * (down + 1.0).min(high) * 4.0;
            let fill = if fill > 0.0 { fill * area(0.0, 0.0) + EDGE * falls } else { 0.0 };
            let stroke = if stroke > 0.0 { stroke * line + EDGE * sides } else { 0.0 };
            fill + stroke + point * n
        });
        let own = own.fold(0.0, f32::max);
        let clip =
            self.c.iter().flat_map(Track::values).filter_map(|c| clips?.get(*c)).fold(0.0, |a: f32, c| a.max(*c));
        // What is laid over the rest as one goes over the whole picture some times.
        let layer = if self.layer() { BLEND * 2.0 * wide * high } else { 0.0 };
        SHAPE
            + own
            + clip
            + layer
            + copy
            + self.k.iter().map(|k| k.work(scene, clips, m, (wide, high), pixel)).sum::<f32>()
    }

    /// See `Scene::sound`. The groups around it make it at most so much `larger` and move it so far `off`;
    /// `clips` says of each how far it reaches.
    fn sound(&self, scene: &Scene, clips: &[f32], larger: f32, off: f32) -> bool {
        let ink = |i: &Ink| !matches!(i, Ink::Gradient(i) if *i >= scene.gradients.len());
        let (grows, moves) = self.spread();
        let (off, larger) = (off + larger * moves, larger * grows);
        let near = |n: f32| larger * n + off <= FAR;
        near(self.far())
            && sound(&self.m, |_| true)
            && sound(&self.hide, |_| true)
            && sound(&self.e, |_| true)
            && sound(&self.cap, |_| true)
            && sound(&self.join, |_| true)
            && sound(&self.o, |o| o.is_finite())
            && sound(&self.off, |n| n.abs() <= FAR)
            && sound(&self.c, |c| clips.get(*c).is_some_and(|far| near(*far)))
            && sound(&self.f, ink)
            && sound(&self.s, ink)
            && sound(&self.w, |w| *w >= 0.0 && near(*w))
            // Dashes too small to see would be a million.
            && sound(&self.dash, |d| d.iter().all(|n| (0.0..=FAR).contains(n)) && d.iter().sum::<f32>() >= 1.0)
            && sound(&self.d, |d| d.0.as_ref().is_none_or(|p| p.points().len() <= MAX_POINTS))
            && self.k.iter().all(|k| k.sound(scene, clips, larger, off))
    }

    /// Whether it may have to be painted for itself first. The same at all times.
    fn layer(&self) -> bool {
        self.c.is_some() || self.o.is_some() && (!self.k.is_empty() || self.f.is_some() && self.s.is_some())
    }

    /// Whether it is as good to clip each of its parts, so that not all have to be painted for one.
    fn loose(&self) -> bool {
        self.c.is_some() && self.o.is_none() && !self.k.is_empty()
    }

    /// Says of each shape whether it moves fast in that time, and which it can only be painted with.
    /// `within` a clip that each part has for itself, or `inside` of what is painted as one.
    fn stir(&self, time: (f32, f32), above: f32, (within, inside): (bool, bool), out: &mut Vec<(bool, Shapes)>) {
        let moves = above + way(&self.m, time) + way(&self.hide, time);
        let first = out.len();
        if self.k.is_empty() {
            let own = way(&self.d, time) + way(&self.off, time) + way(&self.dash, time);
            out.push((moves + own > FAST, (first, first)));
        }
        let loose = self.loose() && !within && !inside;
        let one = self.layer() && !loose;
        self.k.iter().for_each(|k| k.stir(time, moves, (within || loose, inside || one), out));
        if one && !inside && out.len() > first {
            let all = (first, out.len() - 1);
            out[first..].iter_mut().for_each(|o| o.1 = all);
        }
    }

    /// When one of the `fast` shapes will next look different, if there is one here.
    fn until(&self, now: f32, fast: &mut std::slice::Iter<bool>) -> Option<f32> {
        let first = |a: Option<f32>, b: Option<f32>| a.zip(b).map(|(a, b)| a.min(b)).or(a).or(b);
        let own = if self.k.is_empty() {
            let own = [until(&self.d, now), until(&self.off, now), until(&self.dash, now), until(&self.w, now)];
            fast.next()?.then(|| own.into_iter().fold(f32::INFINITY, f32::min))
        } else {
            self.k.iter().fold(None, |all, k| first(all, k.until(now, fast)))
        };
        own.map(|own| own.min(until(&self.m, now)).min(until(&self.hide, now)))
    }
}

/// What of a line comes here. Where it is cut lies outside.
fn near(path: &Path, m: Transform, here: &Bounds) -> Option<Path> {
    use tiny_skia::PathSegment::*;
    let mut out = PathBuilder::new();
    let (mut first, mut last, mut second) = (Point::zero(), Point::zero(), None);
    // Whether the last piece was taken, so that the next goes on from it.
    let mut on = false;
    let mut take = |from: Point, s: PathSegment, on: &mut bool| {
        let by = match s {
            QuadTo(a, p) => [a, a, p],
            CubicTo(a, b, p) => [a, b, p],
            LineTo(p) | MoveTo(p) => [p; 3],
            Close => return,
        };
        let mut all = [from, by[0], by[1], by[2]];
        m.map_points(&mut all);
        let b = all.iter().fold(NOWHERE, |b, p| join(&b, &[p.x, p.y, p.x, p.y]));
        if !meet(&b, here) {
            *on = false;
            return;
        }
        if !*on {
            out.move_to(from.x, from.y);
        }
        *on = true;
        match s {
            QuadTo(a, p) => out.quad_to(a.x, a.y, p.x, p.y),
            CubicTo(a, b, p) => out.cubic_to(a.x, a.y, b.x, b.y, p.x, p.y),
            _ => out.line_to(by[2].x, by[2].y),
        }
    };
    for s in path.segments() {
        match s {
            MoveTo(p) => {
                (first, last, second, on) = (p, p, None, false);
                continue;
            }
            Close => {
                take(last, LineTo(first), &mut on);
                // Once more, for the corner where it began.
                if let Some(s) = second {
                    take(first, s, &mut on);
                }
                (last, on) = (first, false);
                continue;
            }
            _ => take(last, s, &mut on),
        }
        second = second.or(Some(s));
        last = match s {
            LineTo(p) | QuadTo(_, p) | CubicTo(_, _, p) => p,
            _ => last,
        };
    }
    out.finish()
}

/// Whether no part of the outline is near and it goes round all of it.
fn covers(path: &Path, m: Transform, here: &Bounds) -> bool {
    use tiny_skia::PathSegment::*;
    let to = |mut p: Point| {
        m.map_point(&mut p);
        p
    };
    let (mut first, mut last, mut round) = (Point::zero(), Point::zero(), 0);
    let mut ends = false;
    // Whether this piece keeps away; those at the right count how often it goes round.
    let mut away = |a: Point, by: &[Point]| {
        let b = by[by.len() - 1];
        let all = by.iter().fold([a.x, a.y, a.x, a.y], |o, p| join(&o, &[p.x, p.y, p.x, p.y]));
        if all[0] >= here[2] {
            round += i32::from(a.y <= here[1] && b.y > here[1]) - i32::from(b.y <= here[1] && a.y > here[1]);
        }
        all[0] >= here[2] || all[1] >= here[3] || all[2] <= here[0] || all[3] <= here[1]
    };
    for s in path.segments() {
        let by = match s {
            MoveTo(p) => {
                // A fill closes what is open.
                ends |= last != first && !away(last, &[first]);
                (first, last) = (to(p), to(p));
                continue;
            }
            LineTo(p) => vec![to(p)],
            QuadTo(a, p) => vec![to(a), to(p)],
            CubicTo(a, b, p) => vec![to(a), to(b), to(p)],
            Close => vec![first],
        };
        ends |= !away(last, &by);
        last = by[by.len() - 1];
        if ends {
            return false;
        }
    }
    (last == first || away(last, &[first])) && round % 2 != 0
}

/// `None` where there is nothing to see.
#[derive(Clone)]
struct Outline(Option<Path>);

impl<'de> Deserialize<'de> for Outline {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use svgtypes::SimplePathSegment::*;
        let text = String::deserialize(d)?;
        // An arc that is large beyond all measure would become endlessly many curves.
        if text.contains(['e', 'E']) || text.split(|c: char| !c.is_ascii_digit()).any(|n| n.len() > 7) {
            return Err(D::Error::custom("too large a number"));
        }
        let mut p = PathBuilder::new();
        for s in svgtypes::SimplifyingPathParser::from(text.as_str()) {
            match s.map_err(D::Error::custom)? {
                MoveTo { x, y } => p.move_to(x as f32, y as f32),
                LineTo { x, y } => p.line_to(x as f32, y as f32),
                CurveTo { x1, y1, x2, y2, x, y } => {
                    p.cubic_to(x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32)
                }
                Quadratic { x1, y1, x, y } => p.quad_to(x1 as f32, y1 as f32, x as f32, y as f32),
                ClosePath => p.close(),
            }
        }
        Ok(Outline(p.finish()))
    }
}

impl Way for Outline {
    fn far(&self, to: &Self) -> Option<f32> {
        let (a, b) = (self.0.as_ref()?, to.0.as_ref()?);
        let by = |(a, b): (&Point, &Point)| (a.x - b.x).abs().max((a.y - b.y).abs());
        (a.verbs() == b.verbs()).then(|| a.points().iter().zip(b.points()).map(by).fold(0.0, f32::max) / SMALL)
    }
    fn mix(&self, to: &Self, u: f32) -> Self {
        let (Some(a), Some(b)) = (&self.0, &to.0) else { return self.clone() };
        let mut p = PathBuilder::with_capacity(a.len(), a.points().len());
        let go = |a: Point, b: Point| (mix(a.x, b.x, u), mix(a.y, b.y, u));
        for both in a.segments().zip(b.segments()) {
            use tiny_skia::PathSegment::*;
            match both {
                (MoveTo(a), MoveTo(b)) => {
                    let a = go(a, b);
                    p.move_to(a.0, a.1);
                }
                (LineTo(a), LineTo(b)) => {
                    let a = go(a, b);
                    p.line_to(a.0, a.1);
                }
                (QuadTo(a, c), QuadTo(b, d)) => {
                    let (a, c) = (go(a, b), go(c, d));
                    p.quad_to(a.0, a.1, c.0, c.1);
                }
                (CubicTo(a, c, e), CubicTo(b, d, f)) => {
                    let (a, c, e) = (go(a, b), go(c, d), go(e, f));
                    p.cubic_to(a.0, a.1, c.0, c.1, e.0, e.1);
                }
                _ => p.close(),
            }
        }
        Outline(p.finish())
    }
}

#[derive(Deserialize, Hash, Clone)]
#[serde(untagged)]
enum Ink {
    /// By its number.
    Gradient(usize),
    Flat(#[serde(deserialize_with = "flat")] Rgba),
}

impl Way for Ink {
    fn far(&self, to: &Self) -> Option<f32> {
        let (Ink::Flat(a), Ink::Flat(b)) = (self, to) else { return None };
        Some(a.iter().zip(b).fold(0, |m, (a, b)| m.max(a.abs_diff(*b))) as f32 / 3.0)
    }
    fn mix(&self, to: &Self, u: f32) -> Self {
        let (Ink::Flat(a), Ink::Flat(b)) = (self, to) else { return self.clone() };
        Ink::Flat(std::array::from_fn(|i| mix(a[i] as f32, b[i] as f32, u).round() as u8))
    }
}

fn flat<'de, D: Deserializer<'de>>(d: D) -> Result<Rgba, D::Error> {
    crate::theme::color(&String::deserialize(d)?).ok_or_else(|| D::Error::custom("no colour"))
}

#[derive(Deserialize)]
struct Stop(f32, #[serde(deserialize_with = "flat")] Rgba);

/// From a point to a point, or round a middle.
#[derive(Deserialize)]
struct Gradient {
    at: Vec<f32>,
    m: [f32; 6],
    stops: Vec<Stop>,
}

#[derive(Deserialize)]
pub struct Scene {
    /// Nothing in a light theme, which has no picture beside the page.
    scene: Option<Node>,
    bar: Node,
    /// Older files have none.
    fader: Option<Node>,
    panel: Option<Node>,
    /// What stands still behind a light theme's window.
    ground: Option<Node>,
    /// What lies behind the floating lyrics.
    float: Option<Node>,
    clips: Vec<Vec<Node>>,
    gradients: Vec<Gradient>,
}

/// How a scene lies in the window; all in pixels of the screen.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct View {
    pub width: u32,
    pub height: u32,
    /// What the picture has at the right; 0 where there is room for the words only.
    pub column: f32,
    /// How much lies above the player.
    pub above: f32,
    pub scale: f32,
}

impl View {
    /// That of a light theme's ground: its lower right corner is the window's.
    fn corner(&self) -> Transform {
        let k = self.scale;
        Transform::from_row(k, 0.0, 0.0, k, self.width as f32 - GROUND.0 * k, self.height as f32 - GROUND.1 * k)
    }

    fn transform(&self) -> Transform {
        let (k, right) = if self.column > 0.0 { (self.column / PART, WIDE) } else { (self.scale, WIDE - PART - 10.0) };
        Transform::from_row(k, 0.0, 0.0, k, self.width as f32 - right * k, (self.above - HIGH * k) / 2.0)
    }

    pub fn tiles(&self) -> Vec<(u32, u32, u32, u32)> {
        let along = |n: u32| (0..n).step_by(TILE as usize).map(move |a| (a, TILE.min(n - a)));
        along(self.height).flat_map(|(y, h)| along(self.width).map(move |(x, w)| (x, y, w, h))).collect()
    }
}

/// Left, top, right, bottom.
type Bounds = [f32; 4];
const NOWHERE: Bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];

fn meet(a: &Bounds, b: &Bounds) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

fn area(b: &Bounds) -> f32 {
    (b[2] - b[0]) * (b[3] - b[1])
}

/// Joins what overlaps, or lies so near that one piece is less work than two.
fn apart(all: impl Iterator<Item = Bounds>) -> Vec<Bounds> {
    let mut out: Vec<Bounds> = vec![];
    for mut b in all.filter(|b| b[0] < b[2] && b[1] < b[3]) {
        while let Some((i, both)) = out.iter().enumerate().find_map(|(i, o)| {
            let both = [b[0].min(o[0]), b[1].min(o[1]), b[2].max(o[2]), b[3].max(o[3])];
            (area(&both) <= area(&b) + area(o) + 1000.0).then_some((i, both))
        }) {
            out.swap_remove(i);
            b = both;
        }
        out.push(b);
    }
    out
}

/// What a shape looked like and where, to find out what changed.
type Mark = (u64, Bounds);
/// From the first shape to the last; none lies between two of them that are not in it.
type Shapes = (usize, usize);

type Clip<'a> = (&'a [Node], Transform);

enum Op<'a> {
    Enter { clip: Option<Clip<'a>>, opacity: f32 },
    Leave,
    Draw { node: &'a Node, path: Cow<'a, Outline>, m: Transform, opacity: f32, bounds: Bounds },
}

/// A scene at one moment, laid out for one view.
struct Frame<'a> {
    scene: &'a Scene,
    now: f32,
    /// The time by which it has its colours.
    tint: f32,
    ops: Vec<Op<'a>>,
    marks: Vec<Mark>,
    /// What can only be painted together: which shapes, and up to which of `ops`.
    units: Vec<(Shapes, usize)>,
    deep: usize,
}

fn row(m: Option<Cow<[f32; 6]>>) -> Transform {
    m.map_or(Transform::identity(), |m| Transform::from_row(m[0], m[1], m[2], m[3], m[4], m[5]))
}

fn hash_outline(o: Option<&Cow<Outline>>, h: &mut DefaultHasher) {
    match o {
        Some(Cow::Borrowed(o)) => std::ptr::from_ref(*o).hash(h),
        Some(Cow::Owned(Outline(Some(p)))) => {
            p.points().iter().for_each(|p| (p.x.to_bits(), p.y.to_bits()).hash(h));
        }
        _ => {}
    }
}

impl<'a> Frame<'a> {
    fn new(scene: &'a Scene, root: Option<&'a Node>, (now, tint): (f32, f32), view: Transform) -> Self {
        let mut f = Frame { scene, now, tint, ops: vec![], marks: vec![], units: vec![], deep: 0 };
        if let Some(root) = root {
            f.walk(root, view, 0, true, None);
        }
        f
    }

    /// `within` is a clip that each part has for itself.
    fn walk(&mut self, n: &'a Node, m: Transform, above: u64, shown: bool, within: Option<Clip<'a>>) {
        let now = self.now;
        let shown = shown && at(&n.hide, now).is_none();
        if !shown {
            // Every shape has its mark, so that the marks of two moments lie side by side.
            if n.k.is_empty() {
                self.marks.push((0, NOWHERE));
            }
            return n.k.iter().for_each(|k| self.walk(k, m, above, false, None));
        }
        if within.is_some() && (n.k.is_empty() || n.layer()) {
            let first = self.enter(within, 1.0);
            self.walk(n, m, above, true, None);
            return self.leave(first);
        }
        let m = m.pre_concat(row(at(&n.m, now)));
        let tint = |t: &'a Option<Track<Ink>>| t.as_ref()?.at(self.tint, false);
        let opacity = n.o.as_ref().and_then(|o| o.at(self.tint, false)).map_or(1.0, |o| *o);
        let clip = at(&n.c, now).and_then(|c| self.scene.clips.get(*c));
        let mut h = DefaultHasher::new();
        let floats = |h: &mut DefaultHasher, f: &[f32]| f.iter().for_each(|f| f.to_bits().hash(h));
        above.hash(&mut h);
        floats(&mut h, &[m.sx, m.ky, m.kx, m.sy, m.tx, m.ty, opacity]);
        for c in clip.into_iter().flatten() {
            hash_outline(at(&c.d, now).as_ref(), &mut h);
            floats(&mut h, at(&c.m, now).as_deref().map_or(&[], |m| m));
        }
        let (fill, stroke) = (tint(&n.f), tint(&n.s));
        // Two paints over each other fade as one.
        let layer = n.layer();
        let clip = clip.map(|c| (c.as_slice(), m));
        if n.loose() && self.deep == 0 {
            let here = h.finish();
            return n.k.iter().for_each(|k| self.walk(k, m, here, true, clip));
        }
        let first = if layer { self.enter(clip, opacity) } else { self.marks.len() };
        if n.k.is_empty() {
            let outline = at(&n.d, now);
            hash_outline(outline.as_ref(), &mut h);
            let clear = |ink: &Option<Cow<Ink>>| ink.as_ref().is_none_or(|i| matches!(**i, Ink::Flat([_, _, _, 0])));
            let path = outline.filter(|o| o.0.is_some() && opacity > 0.0 && !(clear(&fill) && clear(&stroke)));
            let bounds =
                path.as_ref().and_then(|o| o.0.as_ref()).and_then(|p| p.bounds().transform(m)).map_or(NOWHERE, |b| {
                    let w = at(&n.w, now).map_or(0.0, |w| *w * m.get_scale().0.max(m.get_scale().1));
                    // A mitre reaches out further than half the line.
                    let more = 1.0 + w * if at(&n.join, now).is_none() && stroke.is_some() { 2.0 } else { 0.71 };
                    [b.left() - more, b.top() - more, b.right() + more, b.bottom() + more]
                });
            (fill, stroke, at(&n.e, now)).hash(&mut h);
            floats(&mut h, &[at(&n.w, now), at(&n.off, now)].map(|f| f.map_or(0.0, |f| *f)));
            floats(&mut h, at(&n.dash, now).as_deref().map_or(&[], |d| d));
            self.marks.push((h.finish(), bounds));
            if let Some(path) = path {
                self.ops.push(Op::Draw { node: n, path, m, opacity: if layer { 1.0 } else { opacity }, bounds });
                if self.deep == 0 {
                    self.units.push(((first, first), self.ops.len()));
                }
            }
        } else {
            let here = h.finish();
            n.k.iter().for_each(|k| self.walk(k, m, here, true, within));
        }
        if layer {
            self.leave(first);
        }
    }

    fn enter(&mut self, clip: Option<Clip<'a>>, opacity: f32) -> usize {
        self.deep += 1;
        self.ops.push(Op::Enter { clip, opacity });
        self.marks.len()
    }

    fn leave(&mut self, first: usize) {
        self.ops.push(Op::Leave);
        self.deep -= 1;
        if self.deep == 0 && self.marks.len() > first {
            self.units.push(((first, self.marks.len() - 1), self.ops.len()));
        }
    }

    /// What paints the shapes from `from` up to, not including, `to`.
    fn part(&self, from: usize, to: usize) -> &[Op<'a>] {
        let until = |shape: usize| {
            let n = self.units.partition_point(|u| u.0.0 < shape);
            n.checked_sub(1).map_or(0, |n| self.units[n].1)
        };
        let from = until(from);
        &self.ops[from..until(to).max(from)]
    }

    fn paint(&self, ink: &Ink, opacity: f32) -> Option<Paint<'static>> {
        let color = |c: &Rgba| {
            let mut c = Color::from_rgba8(c[0], c[1], c[2], c[3]);
            c.apply_opacity(opacity);
            c
        };
        let shader = match ink {
            Ink::Flat(c) => Shader::SolidColor(color(c)),
            Ink::Gradient(i) => {
                let g = self.scene.gradients.get(*i)?;
                let stops = g.stops.iter().map(|s| GradientStop::new(s.0, color(&s.1))).collect();
                let m = row(Some(Cow::Borrowed(&g.m)));
                match *g.at {
                    [x1, y1, x2, y2] => {
                        LinearGradient::new(Point::from_xy(x1, y1), Point::from_xy(x2, y2), stops, SpreadMode::Pad, m)?
                    }
                    [x, y, r] => {
                        let middle = Point::from_xy(x, y);
                        RadialGradient::new(middle, 0.0, middle, r, stops, SpreadMode::Pad, m)?
                    }
                    _ => return None,
                }
            }
        };
        Some(Paint { shader, anti_alias: true, ..Paint::default() })
    }

    fn mask(&self, shapes: &[Node], m: Transform, (w, h): (u32, u32)) -> Option<Mask> {
        let mut mask = Mask::new(w, h)?;
        for s in shapes.iter().filter(|s| at(&s.hide, self.now).is_none()) {
            if let Some(p) = at(&s.d, self.now).as_ref().and_then(|o| o.0.as_ref()) {
                mask.fill_path(p, self.rule(s), true, m.pre_concat(row(at(&s.m, self.now))));
            }
        }
        Some(mask)
    }

    fn rule(&self, n: &Node) -> FillRule {
        if at(&n.e, self.now).is_some() { FillRule::EvenOdd } else { FillRule::Winding }
    }

    /// Paints over `base` what of `ops` lies there; `base` has its upper left corner at `x`, `y`.
    fn draw(&self, base: Pixmap, x: f32, y: f32, ops: &[Op]) -> Option<Pixmap> {
        let (w, h) = (base.width(), base.height());
        let here = [x, y, x + w as f32, y + h as f32];
        let now = self.now;
        // The picture, and what will be laid over it as one; each with its clip.
        let mut layers = vec![(base, 1.0)];
        let mut clips: Vec<Option<Mask>> = vec![None];
        // The parts of a group come one after the other with the same clip, and each may have one in it.
        let mut lasts: [Option<(Clip, Option<Mask>)>; 2] = [None, None];
        let ops = &ops[self.lowest(ops, &here)..];
        for (i, op) in ops.iter().enumerate() {
            match op {
                Op::Enter { clip, opacity } => {
                    let last = &mut lasts[usize::from(clips.len() > 1)];
                    let mut mask = match clip {
                        Some((shapes, m)) if Self::seen(&ops[i..], &here) => match last {
                            Some(l) if std::ptr::eq(l.0.0, *shapes) && l.0.1 == *m => l.1.clone(),
                            _ => {
                                let mask = self.mask(shapes, m.post_translate(-x, -y), (w, h))?;
                                // Without one that hides nothing here it is much less work.
                                let mask = Some(mask).filter(|m| m.data().iter().any(|a| *a < 255));
                                *last = Some(((shapes, *m), mask.clone()));
                                mask
                            }
                        },
                        _ => None,
                    };
                    if let Some(outer) = clips.last()? {
                        match &mut mask {
                            Some(m) => {
                                let both = m.data_mut().iter_mut().zip(outer.data());
                                both.for_each(|(a, b)| *a = (*a as u16 * *b as u16 / 255) as u8);
                            }
                            None => mask = Some(outer.clone()),
                        }
                    }
                    clips.push(mask);
                    // An empty one stands for a layer that nothing lies in, or that needs none.
                    let size = if *opacity < 1.0 && Self::seen(&ops[i..], &here) { (w, h) } else { (1, 1) };
                    layers.push((Pixmap::new(size.0, size.1)?, *opacity));
                }
                Op::Leave => {
                    clips.pop();
                    let (over, opacity) = layers.pop()?;
                    if over.width() == w && opacity < 1.0 {
                        let how = PixmapPaint { opacity, ..PixmapPaint::default() };
                        let under = Self::top(&mut layers, w)?;
                        under.draw_pixmap(0, 0, over.as_ref(), &how, Transform::identity(), None);
                    }
                }
                Op::Draw { node: n, path, m, opacity, bounds } if meet(bounds, &here) => {
                    let (m, clip) = (m.post_translate(-x, -y), clips.last()?.as_ref());
                    let (to, Some(path)) = (Self::top(&mut layers, w)?, &path.0) else { continue };
                    if let Some(p) =
                        n.f.as_ref().and_then(|f| f.at(self.tint, false)).and_then(|f| self.paint(&f, *opacity))
                    {
                        to.fill_path(path, &p, self.rule(n), m, clip);
                    }
                    if let Some(p) =
                        n.s.as_ref().and_then(|s| s.at(self.tint, false)).and_then(|s| self.paint(&s, *opacity))
                    {
                        let named = |t| at(t, now).map_or_else(String::new, |s: Cow<_>| String::clone(&s));
                        let dash = at(&n.dash, now);
                        let stroke = Stroke {
                            width: at(&n.w, now).map_or(1.0, |w| *w),
                            line_cap: match named(&n.cap).as_str() {
                                "round" => LineCap::Round,
                                "square" => LineCap::Square,
                                _ => LineCap::Butt,
                            },
                            line_join: match named(&n.join).as_str() {
                                "round" => LineJoin::Round,
                                "bevel" => LineJoin::Bevel,
                                _ => LineJoin::Miter,
                            },
                            dash: dash
                                .and_then(|d| StrokeDash::new(d.into_owned(), at(&n.off, now).map_or(0.0, |o| *o))),
                            ..Stroke::default()
                        };
                        // A sharp corner goes out by twice the width.
                        let wide = stroke.width * m.get_scale().0.max(m.get_scale().1) * 2.0 + 2.0;
                        let all = [-wide, -wide, w as f32 + wide, h as f32 + wide];
                        let near = if stroke.dash.is_none() { near(path, m, &all) } else { Some(path.clone()) };
                        if let Some(path) = near {
                            to.stroke_path(&path, &p, &stroke, m, clip);
                        }
                    }
                }
                Op::Draw { .. } => {}
            }
        }
        layers.pop().map(|l| l.0)
    }

    /// The first that can be seen here: the last that hides all under it, if there is one.
    fn lowest(&self, ops: &[Op], here: &Bounds) -> usize {
        let (mut deep, mut lowest) = (0, 0);
        for (i, op) in ops.iter().enumerate() {
            match op {
                Op::Enter { .. } => deep += 1,
                Op::Leave => deep -= 1,
                Op::Draw { node, path, m, opacity, bounds } => {
                    let flat = || node.f.as_ref()?.at(self.tint, false);
                    if deep == 0
                        && *opacity >= 1.0
                        && join(bounds, here) == *bounds
                        && flat().is_some_and(|f| matches!(*f, Ink::Flat([_, _, _, 255])))
                        && path.0.as_ref().is_some_and(|p| covers(p, *m, here))
                    {
                        lowest = i;
                    }
                }
            }
        }
        lowest
    }

    /// The layer that takes the paint: the last that is a real one.
    fn top(layers: &mut [(Pixmap, f32)], w: u32) -> Option<&mut Pixmap> {
        let real = layers.iter().enumerate().rposition(|(i, l)| i == 0 || l.1 < 1.0 && l.0.width() == w)?;
        Some(&mut layers[real].0)
    }

    fn seen_any(ops: &[Op], here: &Bounds) -> bool {
        ops.iter().any(|o| matches!(o, Op::Draw { bounds, .. } if meet(bounds, here)))
    }

    /// Whether something of the group that `ops` begins with lies here.
    fn seen(ops: &[Op], here: &Bounds) -> bool {
        let mut deep = 0;
        for op in ops {
            match op {
                Op::Enter { .. } => deep += 1,
                Op::Leave => deep -= 1,
                Op::Draw { bounds, .. } if meet(bounds, here) => return true,
                Op::Draw { .. } => {}
            }
            if deep == 0 {
                break;
            }
        }
        false
    }
}

impl Scene {
    /// Whether nothing in it could stop the painter, which asks no more: no number is out of reach, no
    /// clip or gradient is missing, the moments follow each other, and what the window paints is small.
    pub fn sound(&self) -> bool {
        let some = [&self.fader, &self.scene, &self.panel, &self.ground, &self.float].into_iter().flatten();
        let shapes = some.clone().chain([&self.bar]).chain(self.clips.iter().flatten());
        let reach = |n: &Node| n.spread().0 * n.far() + n.spread().1;
        let clips: Vec<f32> = self.clips.iter().map(|c| c.iter().map(reach).fold(1.0, f32::max)).collect();
        let gradient = |g: &Gradient| {
            let m = g.m.iter().chain(&g.at).all(|n| n.abs() <= FAR);
            m && matches!(g.at.len(), 3 | 4)
                && (1..=MAX_STOPS).contains(&g.stops.len())
                && g.stops.iter().all(|s| s.0.is_finite())
        };
        let drawings = || some.clone().chain([&self.bar]);
        self.gradients.iter().all(gradient)
            && shapes.into_iter().all(|n| n.sound(self, &clips, 1.0, 0.0))
            && drawings().all(|n| n.all_dashes() <= MAX_DASHES)
            && self.works().iter().zip(MAX_WORK).all(|(w, most)| *w <= most)
    }

    /// How long each drawing takes, in the order of `MAX_WORK`.
    fn works(&self) -> [f32; 6] {
        const AS_IS: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
        let of = |n: Option<&Node>, size: (f32, f32)| {
            let clip = |c: &Vec<Node>| c.iter().map(|n| n.work(self, None, AS_IS, size, PIXEL)).sum::<f32>();
            let clips: Vec<f32> = self.clips.iter().map(clip).collect();
            n.map_or(0.0, |n| n.work(self, Some(&clips), AS_IS, size, PIXEL))
        };
        [
            of(Some(&self.bar), (460.0, 34.0)),
            of(self.fader.as_ref(), FADER),
            of(self.panel.as_ref(), (PANEL, 88.0 + OVER)),
            of(self.float.as_ref(), FLOAT),
            of(self.ground.as_ref(), GROUND),
            of(self.scene.as_ref(), (WIDE, HIGH)),
        ]
    }

    /// Whether it has no picture that changes beside the page.
    pub fn light(&self) -> bool {
        self.scene.is_none()
    }

    /// Paints the parts of a drawing over `all`.
    fn image(&self, root: &Node, now: f32, mut all: Pixmap, parts: &[(Transform, u32, u32)]) -> Option<Pixmap> {
        let h = all.height();
        for (m, from, to) in parts.iter().filter(|p| p.2 > p.1) {
            let part = {
                let f = Frame::new(self, Some(root), (now, now), *m);
                f.draw(Pixmap::new(to - from, h)?, *from as f32, 0.0, &f.ops)?
            };
            all.draw_pixmap(*from as i32, 0, part.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        Some(all)
    }

    /// The progress line for a song that is `at` far, over `width` pixels. It lies 10 of its units further
    /// to the left and is 460 x 34 of them large, with its middle at 20.
    pub fn bar(&self, at: f32, width: f32) -> Image {
        let k = width / BAR;
        let (w, h) = ((460.0 * k).ceil() as u32, (34.0 * k).ceil() as u32);
        let m = Transform::from_row(k, 0.0, 0.0, k, 10.0 * k, 20.0 * k);
        let bar = Pixmap::new(w, h).and_then(|p| self.image(&self.bar, moment(at), p, &[(m, 0, w)]));
        Image::from_rgba8_premultiplied(to_buffer(bar))
    }

    pub fn has_fader(&self) -> bool {
        self.fader.is_some()
    }

    /// A band of the equalizer, from its lowest place at 0 to its highest at 1. The drawing begins 12 of its
    /// units above that one, and its middle is at 0.
    pub fn fader(&self, at: f32, scale: f32) -> Image {
        let Some(fader) = &self.fader else { return Image::default() };
        let (w, h) = ((FADER.0 * scale).ceil() as u32, (FADER.1 * scale).ceil() as u32);
        let m = Transform::from_row(scale, 0.0, 0.0, scale, FADER.0 / 2.0 * scale, 12.0 * scale);
        let fader = Pixmap::new(w, h).and_then(|p| self.image(fader, moment(at), p, &[(m, 0, w)]));
        Image::from_rgba8_premultiplied(to_buffer(fader))
    }

    /// The ornament of the player: its left half from the left end of the drawing, the other from the right.
    /// The image is `over` higher than the player, for what rises above it.
    pub fn panel(&self, width: u32, height: u32, radius: f32, scale: f32, over: f32) -> SharedPixelBuffer<Rgba8Pixel> {
        let Some(panel) = &self.panel else { return SharedPixelBuffer::new(0, 0) };
        let image = Pixmap::new(width, height + over as u32)
            .and_then(|p| self.image(panel, 0.0, p, &halves(width, PANEL, scale, over)));
        to_buffer(image.and_then(|mut i| {
            let mut mask = Mask::new(i.width(), i.height())?;
            let player = round(width as f32, height as f32, radius)?;
            mask.fill_path(&player, FillRule::Winding, true, Transform::from_translate(0.0, over));
            // Above the player nothing is cut off.
            mask.data_mut()[..(width * over as u32) as usize].fill(255);
            i.apply_mask(&mask);
            Some(i)
        }))
    }

    /// What lies behind the floating lyrics, over `color`; like the player's ornament from both ends, and
    /// from the lower edge up.
    pub fn float(&self, width: u32, height: u32, scale: f32, color: Rgba) -> Picture {
        let Some(float) = &self.float else { return Picture::new(0, 0) };
        let halves = halves(width, FLOAT.0, scale, height as f32 - FLOAT.1 * scale);
        let image = |w: u32, parts: &[_]| self.image(float, 0.0, ground_of(color, w, height)?, parts);
        let image = if (width as f32) < TURNS * scale {
            image(width, &halves)
        } else {
            to_and_fro(width, scale, halves, image)
        };
        image.map_or_else(|| Picture::new(0, 0), |p| picture(&p))
    }

    /// What stands still behind the window, over `color`; an empty picture where there is no such drawing.
    pub fn ground(&self, view: &View, color: Rgba) -> Picture {
        if self.ground.is_none() {
            return Picture::new(0, 0);
        }
        let mut all = Picture::new(view.width, view.height);
        self.pieces(self.ground.as_ref(), 0.0, view, view.corner(), color, |(x, y, ..), p| {
            put(&mut all, p, x as usize, y as usize);
        });
        all
    }

    /// Paints a drawing as it fills the window, tile by tile.
    fn pieces(
        &self,
        root: Option<&Node>,
        now: f32,
        view: &View,
        m: Transform,
        color: Rgba,
        mut take: impl FnMut(Place, &Pixmap),
    ) {
        let f = Frame::new(self, root, (now, now), m);
        for t in view.tiles() {
            if let Some(p) = ground_of(color, t.2, t.3).and_then(|p| f.draw(p, t.0 as f32, t.1 as f32, &f.ops)) {
                take(t, &p);
            }
        }
    }

    /// Where the picture behind the page is too loud for the words over it.
    fn loud(&self, color: Rgba) -> Option<String> {
        let sizes = [(900, 640, 390.0), (1000, 1300, 412.0), (1920, 1000, 826.0), (700, 600, 0.0)];
        for (width, height, column) in sizes {
            let column = if self.light() { 0.0 } else { column };
            let view = View { width, height, column, above: height as f32 - 116.0, scale: 1.0 };
            let (root, m, what, low, times) = match &self.scene {
                Some(s) => (Some(s), view.transform(), "scene", height, &[0.0, 0.25, 0.5, 0.75, 1.0][..]),
                None => (self.ground.as_ref(), view.corner(), "ground", view.above as u32, &[0.0][..]),
            };
            let words = width - column as u32;
            for at in times {
                let mut found = None;
                self.pieces(root, moment(*at), &view, m, color, |(x, y, w, _), p| {
                    for (i, c) in p.pixels().iter().enumerate() {
                        let (x, y, c) = (x + i as u32 % w, y + i as u32 / w, [c.red(), c.green(), c.blue()]);
                        let here = found.is_none() && x < words && y < low;
                        if here && c.iter().zip(&color).any(|(c, g)| c.abs_diff(*g) >= QUIET) {
                            let (x, y) = ((x as f32 - m.tx) / m.sx, (y as f32 - m.ty) / m.sy);
                            found = Some(format!(
                                "“{what}” is too loud under the words: {} at {x:.0}, {y:.0} of the drawing.",
                                hex([c[0], c[1], c[2], 255])
                            ));
                        }
                    }
                });
                if found.is_some() {
                    return found;
                }
            }
        }
        None
    }

    /// Where the words of the floating window cannot be read.
    fn faint(&self, look: &Theme) -> Option<String> {
        // The window's edges are free.
        const EDGE: u32 = 12;
        for (width, height) in [(320, 56), (380, 150), (700, 300)] {
            for (i, c) in self.float(width, height, 1.0, look.background).as_slice().iter().enumerate() {
                let (x, y, c) = (i as u32 % width, i as u32 / width, [c.r, c.g, c.b, 255]);
                let inside = (EDGE..width - EDGE).contains(&x) && (EDGE..height - EDGE).contains(&y);
                let hidden = [(look.text, "text"), (look.dim, "dim")].into_iter().find(|w| contrast(w.0, c) < READS);
                if let Some((_, words)) = hidden.filter(|_| inside) {
                    let x = if x < width / 2 { x } else { x + FLOAT.0 as u32 - width };
                    let y = y + FLOAT.1 as u32 - height;
                    return Some(format!("“float” hides “{words}”: {} at {x}, {y} of the drawing.", hex(c)));
                }
            }
        }
        None
    }
}

/// What is wrong with a theme for people to read; empty when all is well.
pub fn faults(p: &Pack) -> Vec<String> {
    let l = &p.look;
    let mut all = vec![];
    for (ink, name) in [(l.text, "text"), (l.dim, "dim")] {
        for (under, ground) in [(l.background, "background"), (l.surface, "surface")] {
            let c = contrast(ink, under);
            if c < READS {
                all.push(format!("“{name}” is hard to read on “{ground}”: {c:.2}:1, and it needs {READS}:1."));
            }
        }
    }
    if let Art::Drawn(s) = &p.art {
        all.extend(s.loud(l.background));
        all.extend(s.faint(l));
    }
    all
}

/// Where the two halves of a drawing go that is `long`: one from the left, one from the right.
fn halves(width: u32, long: f32, scale: f32, down: f32) -> [(Transform, u32, u32); 2] {
    let left = Transform::from_scale(scale, scale).post_translate(0.0, down);
    let right = left.post_translate(width as f32 - long * scale, 0.0);
    [(left, 0, width / 2), (right, width / 2, width)]
}

/// What `image` paints for a wide floating window: the ends as they are, and between them a piece of each
/// half, again and again, every other time turned round. The piece is stretched a little, so that the last
/// one ends where the halves meet.
fn to_and_fro(
    width: u32,
    scale: f32,
    [(left, _, half), (right, ..)]: [(Transform, u32, u32); 2],
    image: impl Fn(u32, &[(Transform, u32, u32)]) -> Option<Pixmap>,
) -> Option<Pixmap> {
    let (first, long) = ((TURN.0 * scale).round(), (TURN.1 - TURN.0) * scale);
    let room = width as f32 / 2.0 - first;
    let turns = (room / long).round().max(1.0);
    let by = room / turns / long;
    // So far from the window's edge, on both sides.
    let at = |i: u32| (first + room / turns * i as f32).round() as u32;
    let wide = (room / turns).ceil() as u32 + 1;
    let across = |from: f32, to: f32| Transform::from_row(by, 0.0, 0.0, 1.0, to - from * by, 0.0);
    let a = left.post_concat(across(first, 0.0));
    let b = right.post_concat(across(width as f32 - first, wide as f32 * 2.0));
    let piece = image(wide * 2, &[(a, 0, wide), (b, wide, wide * 2)])?;
    let mut all = image(width, &[(left, 0, first as u32), (right, width - first as u32, width)])?;
    let rows = all.pixels_mut().chunks_mut(width as usize).zip(piece.pixels().chunks(wide as usize * 2));
    for (to, from) in rows {
        for i in 0..turns as u32 {
            let ends = (at(i), if i + 1 < turns as u32 { at(i + 1) } else { width - half });
            for x in ends.0..ends.1 {
                let n = (if i % 2 == 0 { x - ends.0 } else { ends.1 - 1 - x }) as usize;
                if x < half {
                    to[x as usize] = from[n];
                }
                to[(width - 1 - x) as usize] = from[from.len() - 1 - n];
            }
        }
    }
    Some(all)
}

pub fn moment(at: f32) -> f32 {
    at.clamp(0.0, 1.0) * MOMENTS
}

fn round(w: f32, h: f32, r: f32) -> Option<Path> {
    let (r, mut p) = (r.min(w / 2.0).min(h / 2.0), PathBuilder::new());
    if r <= 0.0 {
        return Some(PathBuilder::from_rect(Rect::from_xywh(0.0, 0.0, w, h)?));
    }
    // So far from the corner lie the handles of a quarter of a circle.
    let c = r * 0.4477;
    p.move_to(r, 0.0);
    p.line_to(w - r, 0.0);
    p.cubic_to(w - c, 0.0, w, c, w, r);
    p.line_to(w, h - r);
    p.cubic_to(w, h - c, w - c, h, w - r, h);
    p.line_to(r, h);
    p.cubic_to(c, h, 0.0, h - c, 0.0, h - r);
    p.line_to(0.0, r);
    p.cubic_to(0.0, c, c, 0.0, r, 0.0);
    p.close();
    p.finish()
}

fn to_buffer(p: Option<Pixmap>) -> SharedPixelBuffer<Rgba8Pixel> {
    p.map_or_else(
        || SharedPixelBuffer::new(0, 0),
        |p| SharedPixelBuffer::clone_from_slice(p.data(), p.width(), p.height()),
    )
}

type Picture = SharedPixelBuffer<Rgb8Pixel>;

/// A tile at the begin and at the end of a span, without what moves fast there.
#[derive(Clone)]
struct Slab {
    begin: Picture,
    end: Picture,
    /// Which shapes are painted as they move, from the lowest up, and what lies over each of them.
    fast: Vec<(Shapes, Over)>,
    /// In how many steps it fades.
    steps: u32,
}

/// The begin and the end of it, if there is something.
type Over = Option<(Arc<Pixmap>, Arc<Pixmap>)>;
/// So many layers a tile may have; each is a picture to keep and to lay over the others.
const LAYERS: usize = 4;

/// All that is made ahead for a piece of the song.
pub struct Span {
    /// What it was made for.
    of: (usize, View, Rgba),
    number: u32,
    fast: Vec<bool>,
    slabs: Vec<Slab>,
}

impl Span {
    fn number(now: f32) -> u32 {
        ((now / SPAN) as u32).min((MOMENTS / SPAN) as u32 - 1)
    }

    /// `before` is the span that ends where this one begins.
    fn new(scene: &Scene, view: &View, ground: Rgba, number: u32, before: Option<&Span>, threads: usize) -> Span {
        let time = (number as f32 * SPAN, (number + 1) as f32 * SPAN);
        let frame = |now: f32| Frame::new(scene, scene.scene.as_ref(), (now, now), view.transform());
        let (first, last) = (frame(time.0), frame(time.1));
        let mut stirred = vec![];
        scene.scene.iter().for_each(|s| s.stir(time, 0.0, (false, false), &mut stirred));
        // Where the fast ones come by.
        let mut paths: Vec<(Shapes, Bounds)> = vec![];
        if stirred.iter().any(|s| s.0) {
            let mut was: Vec<Bounds> = first.marks.iter().map(|m| m.1).collect();
            for i in 1..=8 {
                let marks = frame(time.0 + SPAN * i as f32 / 8.0).marks;
                for ((was, m), s) in was.iter_mut().zip(marks).zip(&stirred).filter(|(_, s)| s.0) {
                    paths.push((s.1, join(was, &m.1)));
                    *was = m.1;
                }
            }
        }
        let changed: Vec<(usize, Bounds)> = (0..first.marks.len())
            .filter(|i| first.marks[*i].0 != last.marks[*i].0)
            .map(|i| (i, join(&first.marks[i].1, &last.marks[i].1)))
            .collect();
        let between = |from: usize, to: usize, here: &Bounds| {
            [&first, &last].iter().any(|f| Frame::seen_any(f.part(from, to), here))
        };
        let slab = |(i, place): (usize, Place)| -> Option<Slab> {
            let here = bounds(place);
            let mut fast: Vec<Shapes> = paths.iter().filter(|p| meet(&p.1, &here)).map(|p| p.0).collect();
            fast.sort_unstable();
            // Together what nothing lies between, and what would be one layer too many.
            let mut runs: Vec<Shapes> = vec![];
            for f in fast {
                match runs.last_mut() {
                    Some(r) if f.0 <= r.1 || !between(r.1 + 1, f.0, &here) => r.1 = r.1.max(f.1),
                    _ => runs.push(f),
                }
            }
            while runs.len() > LAYERS {
                let near = (1..runs.len()).min_by_key(|i| runs[*i].0 - runs[i - 1].1)?;
                runs[near - 1].1 = runs.remove(near).1;
            }
            let under = |f: &Frame| {
                let ops = f.part(0, runs.first().map_or(usize::MAX, |r| r.0));
                Some(picture(&f.draw(ground_of(ground, place.2, place.3)?, here[0], here[1], ops)?))
            };
            // What lies over the run of that number, up to the next.
            let over = |f: &Frame, n: usize| {
                let ops = f.part(runs[n].1 + 1, runs.get(n + 1).map_or(usize::MAX, |r| r.0));
                Some(Arc::new(f.draw(Pixmap::new(place.2, place.3)?, here[0], here[1], ops)?))
            };
            let changes = |from: usize, to: usize| {
                changed.iter().any(|(i, b)| (from..to).contains(i) && !stirred[*i].0 && meet(b, &here))
            };
            let old = before.and_then(|b| b.slabs.get(i)).filter(|s| s.fast.iter().map(|f| &f.0).eq(&runs));
            let begin = old.map(|s| s.end.clone()).or_else(|| under(&first))?;
            let still = !changes(0, runs.first().map_or(usize::MAX, |r| r.0));
            let end = if still { begin.clone() } else { under(&last)? };
            let mut fast = vec![];
            for (n, run) in runs.iter().enumerate() {
                let (from, to) = (run.1 + 1, runs.get(n + 1).map_or(usize::MAX, |r| r.0));
                let pair = if between(from, to, &here) {
                    let a = match old.and_then(|s| s.fast[n].1.as_ref()) {
                        Some(o) => o.1.clone(),
                        None => over(&first, n)?,
                    };
                    let b = if changes(from, to) { over(&last, n)? } else { a.clone() };
                    Some((a, b))
                } else {
                    None
                };
                fast.push((*run, pair));
            }
            // How many of the bytes change by how much.
            let mut changes_by = [0usize; 256];
            let mut count = |a: &[u8], b: &[u8]| {
                if !std::ptr::eq(a, b) {
                    a.iter().zip(b).for_each(|(a, b)| changes_by[a.abs_diff(*b) as usize] += 1);
                }
            };
            count(begin.as_bytes(), end.as_bytes());
            fast.iter().filter_map(|f| f.1.as_ref()).for_each(|o| count(o.0.data(), o.1.data()));
            let more_than = |far: usize| changes_by[far + 1..].iter().sum::<usize>();
            let some = changes_by.iter().sum::<usize>() / 20;
            let steps = match more_than(0) {
                0 if runs.iter().any(|r| changes(r.0, r.1 + 1)) => 4,
                0 => 1,
                // Three of 255 at once cannot be told, nor half a pixel at the edges.
                _ if more_than(12) > some => 8,
                _ if more_than(6) > 0 => 4,
                _ => 2,
            };
            Some(Slab { begin, end, fast, steps })
        };
        let places: Vec<_> = view.tiles().into_iter().enumerate().collect();
        let slabs = if threads < 2 {
            places.into_iter().filter_map(slab).collect()
        } else {
            std::thread::scope(|s| {
                let share = places.len().div_ceil(threads).max(1);
                let slab = &slab;
                let all: Vec<_> = places
                    .chunks(share)
                    .map(|c| s.spawn(move || c.iter().copied().filter_map(slab).collect::<Vec<_>>()))
                    .collect();
                all.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
            })
        };
        let of = (std::ptr::from_ref(scene) as usize, *view, ground);
        Span { of, number, fast: stirred.into_iter().map(|s| s.0).collect(), slabs }
    }
}

type Place = (u32, u32, u32, u32);

fn bounds((x, y, w, h): Place) -> Bounds {
    [x as f32, y as f32, (x + w) as f32, (y + h) as f32]
}

fn join(a: &Bounds, b: &Bounds) -> Bounds {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

fn ground_of(c: Rgba, w: u32, h: u32) -> Option<Pixmap> {
    let mut p = Pixmap::new(w, h)?;
    p.fill(Color::from_rgba8(c[0], c[1], c[2], 255));
    Some(p)
}

fn picture(p: &Pixmap) -> Picture {
    let mut out = Picture::new(p.width(), p.height());
    for (to, p) in out.make_mut_slice().iter_mut().zip(p.pixels()) {
        *to = Rgb8Pixel { r: p.red(), g: p.green(), b: p.blue() };
    }
    out
}

/// What of a scene the window shows.
pub struct Shown {
    scene: Arc<Scene>,
    view: View,
    ground: Rgba,
    now: f32,
    /// Until then it looks the same.
    until: f32,
    span: Arc<Span>,
    marks: Vec<Mark>,
    /// The step of each tile, and how it looks.
    steps: Vec<u32>,
    pub tiles: Vec<Picture>,
    /// Whether something goes so far from picture to picture that more of them can be told.
    pub hurries: bool,
}

impl Shown {
    pub fn new(scene: Arc<Scene>, view: View, ground: Rgba, now: f32) -> Shown {
        let span = Arc::new(Span::new(&scene, &view, ground, Span::number(now), None, threads()));
        let tiles: Vec<_> = span.slabs.iter().map(|s| s.begin.clone()).collect();
        let steps = vec![u32::MAX; tiles.len()];
        let mut s =
            Shown { scene, view, ground, now: -1.0, until: 0.0, span, marks: vec![], steps, tiles, hurries: false };
        s.go(now, None);
        s
    }

    pub fn is(&self, scene: &Arc<Scene>, view: &View) -> bool {
        Arc::ptr_eq(&self.scene, scene) && self.view == *view
    }

    /// Whether it looks then as it does now.
    pub fn lasts(&self, now: f32) -> bool {
        (self.now..self.until.max(self.now + f32::EPSILON)).contains(&now)
    }

    /// What makes the next span, once that is due.
    pub fn next(&self) -> Option<impl FnOnce() -> Arc<Span> + Send + use<>> {
        let number = self.span.number + 1;
        let due = self.now / SPAN - self.span.number as f32 > DUE && number < (MOMENTS / SPAN) as u32;
        let (scene, view, ground, span) = (self.scene.clone(), self.view, self.ground, self.span.clone());
        due.then_some(move || Arc::new(Span::new(&scene, &view, ground, number, Some(&span), 1)))
    }

    /// Whether `next` has made what follows here.
    pub fn follows(&self, next: &Span) -> bool {
        next.of == self.span.of && next.number == self.span.number + 1
    }

    /// Goes on to `now`, and says which tiles changed.
    pub fn go(&mut self, now: f32, next: Option<Arc<Span>>) -> Vec<usize> {
        let number = Span::number(now);
        if number != self.span.number {
            let old = self.span.clone();
            self.span = next.filter(|n| n.number == number).unwrap_or_else(|| {
                let before = Some(&*old).filter(|o| o.number + 1 == number);
                Arc::new(Span::new(&self.scene, &self.view, self.ground, number, before, threads()))
            });
            self.steps.fill(u32::MAX);
        }
        self.now = now;
        let span = self.span.clone();
        let far = now / SPAN - number as f32;
        let tint = (number as f32 + (far * 8.0).floor() / 8.0) * SPAN;
        let frame = span
            .fast
            .contains(&true)
            .then(|| Frame::new(&self.scene, self.scene.scene.as_ref(), (now, tint), self.view.transform()));
        // Which of the fast ones are where, and what they leave and take.
        let (mut there, mut moved) = (vec![], vec![]);
        self.hurries = false;
        for (i, m) in frame.iter().flat_map(|f| f.marks.iter().enumerate()).filter(|(i, _)| span.fast[*i]) {
            there.push((i, m.1));
            match self.marks.get(i) {
                Some(old) if old.0 == m.0 => {}
                old => {
                    let old = old.map_or(NOWHERE, |o| o.1);
                    // Both sides go the same way, or it only grows.
                    let goes = |i: usize| {
                        (m.1[i] - old[i] > 2.0) == (m.1[i + 2] - old[i + 2] > 2.0)
                            && (m.1[i] - old[i]).abs().min((m.1[i + 2] - old[i + 2]).abs()) > 2.0
                    };
                    self.hurries |= old != NOWHERE && m.1 != NOWHERE && (goes(0) || goes(1));
                    moved.extend([m.1, old]);
                }
            }
        }
        let mut changed = vec![];
        for (i, place) in self.view.tiles().into_iter().enumerate() {
            let (Some(slab), here) = (span.slabs.get(i), bounds(place)) else { continue };
            let step = ((far * slab.steps as f32) as u32).min(slab.steps);
            let pieces = if self.steps[i] != step {
                // A new span begins as the last one ended.
                if slab.steps == 1 && slab.fast.is_empty() && same(&self.tiles[i], &slab.begin) {
                    self.steps[i] = step;
                    continue;
                }
                vec![here]
            } else {
                apart(moved.iter().filter(|b| meet(b, &here)).map(|b| {
                    let low = |i: usize| b[i].floor().max(here[i]);
                    let high = |i: usize| b[i].ceil().min(here[i]);
                    [low(0), low(1), high(2), high(3)]
                }))
            };
            if pieces.is_empty() {
                continue;
            }
            self.steps[i] = step;
            if slab.steps == 1 && slab.fast.is_empty() && moved.is_empty() {
                self.tiles[i] = slab.begin.clone();
                changed.push(i);
                continue;
            }
            // One that came by between the looks of `Span::new` is in none of its pictures.
            let lost =
                there.iter().any(|(n, b)| meet(b, &here) && !slab.fast.iter().any(|f| (f.0.0..=f.0.1).contains(n)));
            if slab.fast.is_empty() && !lost {
                self.tiles[i] = slab.fade(step);
                changed.push(i);
                continue;
            }
            let mut differs = false;
            for b in pieces {
                let done = match &frame {
                    Some(f) if lost => ground_of(self.ground, (b[2] - b[0]) as u32, (b[3] - b[1]) as u32)
                        .and_then(|p| f.draw(p, b[0], b[1], &f.ops)),
                    f => slab.piece(f.as_ref(), step, place, &b),
                };
                if let Some(done) = done {
                    differs |= put(
                        &mut self.tiles[i],
                        &done,
                        (b[0] as u32 - place.0) as usize,
                        (b[1] as u32 - place.1) as usize,
                    );
                }
            }
            if differs {
                changed.push(i);
            }
        }
        // The next one is due before the end; see `next`.
        let due = if far < DUE { (number as f32 + DUE) * SPAN + 0.1 } else { f32::INFINITY };
        let steps =
            span.slabs.iter().map(|s| s.steps).max().unwrap_or(1).max(if frame.is_some() { 8 } else { 1 }) as f32;
        let step = (number as f32 + ((far * steps).floor() + 1.0) / steps) * SPAN;
        let root = self.scene.scene.as_ref();
        let fast = root.and_then(|s| s.until(now, &mut span.fast.iter())).unwrap_or(f32::INFINITY);
        self.until = due.min(step).min(fast);
        if let Some(f) = frame {
            self.marks = f.marks;
        }
        changed
    }
}

fn same(a: &Picture, b: &Picture) -> bool {
    std::ptr::eq(a.as_slice(), b.as_slice())
}

/// Whether that changes anything. The window paints only what does.
fn put(to: &mut Picture, from: &Pixmap, left: usize, top: usize) -> bool {
    let (wide, w) = (to.width() as usize, from.width() as usize);
    let as_is = |p: &tiny_skia::PremultipliedColorU8| Rgb8Pixel { r: p.red(), g: p.green(), b: p.blue() };
    let rows = to.as_slice().chunks(wide).skip(top).zip(from.pixels().chunks(w));
    if rows.into_iter().all(|(to, from)| to[left..].iter().zip(from).all(|(to, p)| *to == as_is(p))) {
        return false;
    }
    let rows = to.make_mut_slice().chunks_mut(wide).skip(top);
    for (to, from) in rows.zip(from.pixels().chunks(w)) {
        to[left..].iter_mut().zip(from).for_each(|(to, p)| *to = as_is(p));
    }
    true
}

/// Between two pictures of one size; `u` goes from 0 to 256.
pub fn fade(from: &Picture, to: &Picture, u: u16) -> Picture {
    let mut out = Picture::new(from.width(), from.height());
    let both = from.as_bytes().iter().zip(to.as_bytes());
    for (to, (a, b)) in out.make_mut_bytes().iter_mut().zip(both) {
        *to = ((*a as u16 * (256 - u) + *b as u16 * u) >> 8) as u8;
    }
    out
}

impl Slab {
    /// All of it at that step, where nothing moves.
    fn fade(&self, step: u32) -> Picture {
        fade(&self.begin, &self.end, (step * 256 / self.steps) as u16)
    }

    /// How a piece of it looks at that step.
    fn piece(&self, frame: Option<&Frame>, step: u32, (x, y, wide, _): Place, b: &Bounds) -> Option<Pixmap> {
        let (w, h) = ((b[2] - b[0]) as usize, (b[3] - b[1]) as usize);
        let u = (step * 256 / self.steps) as u16;
        let fade = |a: u8, b: u8| ((a as u16 * (256 - u) + b as u16 * u) >> 8) as u8;
        let first = (b[1] as usize - y as usize) * wide as usize + b[0] as usize - x as usize;
        let rows = || (0..h).map(|r| first + r * wide as usize).map(|r| r..r + w);
        let mut out = Pixmap::new(w as u32, h as u32)?;
        let (begin, end) = (self.begin.as_slice(), self.end.as_slice());
        for (to, r) in out.data_mut().chunks_exact_mut(w * 4).zip(rows()) {
            for ((to, a), b) in to.as_chunks_mut::<4>().0.iter_mut().zip(&begin[r.clone()]).zip(&end[r]) {
                to.copy_from_slice(&[fade(a.r, b.r), fade(a.g, b.g), fade(a.b, b.b), 255]);
            }
        }
        for (fast, over) in &self.fast {
            if let Some(f) = frame {
                out = f.draw(out, b[0], b[1], f.part(fast.0, fast.1 + 1))?;
            }
            let Some((begin, end)) = over else { continue };
            for (to, r) in out.data_mut().chunks_exact_mut(w * 4).zip(rows()) {
                let r = r.start * 4..r.end * 4;
                let over = begin.data()[r.clone()].as_chunks::<4>().0.iter().zip(end.data()[r].as_chunks::<4>().0);
                for (to, (a, b)) in to.as_chunks_mut::<4>().0.iter_mut().zip(over) {
                    // Most of it is empty, or does not change.
                    let over = if a == b { *a } else { [0, 1, 2, 3].map(|i| fade(a[i], b[i])) };
                    let left = 255 - over[3] as u16;
                    if left < 255 {
                        for i in 0..3 {
                            to[i] = (over[i] as u16 + (to[i] as u16 * left + 127) / 255).min(255) as u8;
                        }
                    }
                }
            }
        }
        Some(out)
    }
}

/// A whole new picture is painted by a few threads.
fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2)).min(4)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::{
        pack::{self, Art},
        theme,
    };

    const VIEW: View = View { width: 900, height: 640, column: 390.0, above: 520.0, scale: 1.0 };

    /// The heavy themes: each scene with the look it is made for.
    fn scenes() -> Vec<(String, Arc<Scene>, theme::Theme)> {
        macro_rules! files {
            ($($name:literal)*) => {
                [$(include_bytes!(concat!("../../TESTDATA/themes/", $name, ".theme")).as_slice(),)*]
            };
        }
        let all = files!("batik" "papercut" "blueprint" "atlas" "terrarium").map(|f| pack::read(f).unwrap());
        let scene = |art| if let Art::Drawn(s) = art { s } else { panic!("not drawn") };
        all.into_iter().map(|p| (p.id, scene(p.art), p.look)).collect()
    }

    /// All of it at once, as it should look.
    fn whole(s: &Scene, view: &View, now: f32, ground: Rgba) -> Vec<Picture> {
        let mut all = vec![];
        s.pieces(s.scene.as_ref(), now, view, view.transform(), ground, |_, p| all.push(picture(p)));
        all
    }

    #[test]
    fn going_on_looks_like_painting_all_of_it() {
        for (name, s, _) in scenes() {
            assert!(s.sound(), "{name}");
            let mut shown = Shown::new(s.clone(), VIEW, [9, 9, 9, 255], 0.0);
            let (mut few, mut lasts) = (0, 0);
            for part in [0.0, 640.0, 1280.0, 2560.0, 3200.0, 3776.0] {
                let mut next = None;
                for now in (0..=80).map(|i| (part + i as f32 * 0.8).min(MOMENTS)) {
                    if next.is_none() {
                        next = shown.next().map(|n| n());
                    }
                    let follows = next.take_if(|n| Span::number(now) == n.number);
                    let changed = shown.go(now, follows).len();
                    few += usize::from(changed < shown.tiles.len());
                    // Nothing is missed while it is said to last.
                    let soon = (now + shown.until.min(now + 4.0)) / 2.0;
                    if soon > now && shown.lasts(soon) {
                        let was = shown.tiles.clone();
                        shown.go(soon, None);
                        assert!(
                            was.iter().zip(&shown.tiles).all(|(a, b)| a.as_bytes() == b.as_bytes()),
                            "{name}: {now}"
                        );
                        lasts += 1;
                    }
                }
                // Only a fade can look otherwise, and not by much: most of it is the same.
                let far: Vec<u8> = shown
                    .tiles
                    .iter()
                    .zip(whole(&s, &VIEW, shown.now, [9, 9, 9, 255]))
                    .flat_map(|(a, b)| {
                        let d = a.as_bytes().iter().zip(b.as_bytes()).map(|(a, b)| a.abs_diff(*b));
                        d.collect::<Vec<_>>()
                    })
                    .collect();
                let off = far.iter().filter(|d| **d > 24).count() as f32 / far.len() as f32;
                assert!(off < 0.002, "{name}: {off} of it is wrong at {}", shown.now);
            }
            assert!(lasts > 100, "{name}: lasts {lasts}");
            assert!(few > 300, "{name}: paints all of it {few}");
        }
    }

    #[test]
    fn what_hides_a_tile() {
        let round = |r: f32| PathBuilder::from_circle(0.0, 0.0, r).unwrap();
        let here = [-10.0, -10.0, 10.0, 10.0];
        let m = Transform::identity();
        assert!(covers(&round(20.0), m, &here));
        assert!(!covers(&round(12.0), m, &here));
        assert!(!covers(&round(20.0), m.post_translate(100.0, 0.0), &here));
        // A ring leaves its middle open.
        let mut ring = PathBuilder::new();
        ring.push_path(&round(200.0));
        ring.push_path(&round(100.0));
        assert!(!covers(&ring.finish().unwrap(), m, &here));
    }

    #[test]
    fn between_two_moments_all_moves_evenly() {
        let t: Track<f32> = serde_json::from_str(r#"{"t":[0,100,110,200],"v":[null,10,20,null]}"#).unwrap();
        let at = |now: f32| t.at(now, true).map(|v| *v);
        assert_eq!(
            [at(50.0), at(100.0), at(105.0), at(110.0), at(150.0), at(200.0)],
            [None, Some(10.0), Some(15.0), Some(20.0), Some(20.0), None]
        );
        assert_eq!((t.way(102.0, 107.0), t.way(110.0, 199.0), t.way(110.0, 200.0)), (5.0, 0.0, f32::INFINITY));
        // What is too small to see waits.
        assert_eq!(at(105.1), at(105.0));
        let d = |a: &str| serde_json::from_str::<Outline>(&format!("\"{a}\"")).unwrap();
        assert!(d("M0 0L9 9").far(&d("M0 0Q1 1 9 9")).is_none());
        let half = d("M0 0L8 8Z").mix(&d("M2 0L10 4Z"), 0.5).0.unwrap();
        assert_eq!(half.points(), [Point::from_xy(1.0, 0.0), Point::from_xy(9.0, 6.0)]);
    }

    #[test]
    fn a_scene_fills_every_window_and_leaves_the_words_quiet() {
        for (name, s, look) in scenes() {
            for at in [0.0, 0.5, 1.0] {
                assert_eq!(s.bar(at, 440.0).size().width, 460, "{name}");
                let fader = s.fader(at, 1.5).to_rgba8_premultiplied().unwrap();
                // The point lies in the middle, 12 from an end.
                let y = ((180.0 - at * 168.0) * 1.5) as usize;
                assert_eq!((fader.width(), fader.height()), (66, 288), "{name}");
                assert!(fader.as_slice()[y * 66 + 33].a > 200, "{name}: no point at {at}");
            }
            assert_eq!(faults(&pack(s, look)), Vec::<String>::new(), "{name}");
        }
    }

    #[test]
    fn a_theme_from_before_the_equalizer_has_no_fader() {
        let old: Scene = serde_json::from_str(r#"{"bar":{"d":"M0 0H9"},"clips":[],"gradients":[]}"#).unwrap();
        assert!(old.sound() && !old.has_fader());
        assert_eq!(old.fader(0.5, 1.0).size().width, 0);
    }

    fn pack(scene: Arc<Scene>, look: theme::Theme) -> Pack {
        Pack { id: "a".into(), name: "A".into(), heavy: false, look, art: Art::Drawn(scene) }
    }

    /// A light theme with these drawings.
    fn light(ground: Value, panel: Value, float: Value) -> Arc<Scene> {
        let all = json!({"bar": {}, "panel": panel, "ground": ground, "float": float, "clips": [], "gradients": []});
        let s: Scene = serde_json::from_value(all).unwrap();
        assert!(s.light() && s.sound());
        Arc::new(s)
    }

    fn view(width: u32, height: u32, scale: f32) -> View {
        View { width, height, column: 0.0, above: height as f32 - 116.0 * scale, scale }
    }

    const WHITE: Rgb8Pixel = Rgb8Pixel { r: 255, g: 255, b: 255 };
    const NINE: Rgb8Pixel = Rgb8Pixel { r: 9, g: 9, b: 9 };

    #[test]
    fn a_light_ground_reaches_every_edge() {
        let s = light(json!({"d": "M1 1H3839V2159H1Z", "s": "#fff", "w": 2}), json!({}), json!({}));
        let at = |w: u32, h: u32, scale: f32, x: u32, y: u32| {
            let p = s.ground(&view(w, h, scale), [9, 9, 9, 255]);
            assert_eq!((p.width(), p.height()), (w, h));
            p.as_slice()[(y * w + x) as usize]
        };
        for (w, h) in [(760, 700), (1344, 892), (3840, 2160)] {
            for scale in [1.0, 1.5] {
                let p = s.ground(&view(w, h, scale), [9, 9, 9, 255]);
                let p = |x: u32, y: u32| p.as_slice()[(y * w + x) as usize];
                assert!((0..h).all(|y| p(w - 1, y) == WHITE), "{w} x {h}, {scale}");
                assert!((0..w).all(|x| p(x, h - 1) == WHITE), "{w} x {h}, {scale}");
                assert_eq!(p(w - 5, h - 5), NINE);
            }
        }
        // A larger window has its colour around it.
        assert_eq!([at(4000, 2200, 1.0, 159, 99), at(4000, 2200, 1.0, 160, 100)], [NINE, WHITE]);
        // One without a ground has nothing to keep.
        let s = serde_json::from_str::<Scene>(r#"{"bar": {}, "clips": [], "gradients": []}"#).unwrap();
        assert_eq!(s.ground(&view(760, 700, 1.0), [9; 4]).width(), 0);
        assert_eq!(s.float(380, 150, 1.0, [9; 4]).width(), 0);
    }

    #[test]
    fn an_ornament_keeps_its_size() {
        // At both ends, and on the player at its left end one that rises above it.
        let panel = json!({"d": "M0 40H10V50H0ZM2590 40H2600V50H2590ZM0 -24H10V-14H0Z", "f": "#fff"});
        let float = json!({"d": "M0 590H10V600H0ZM1190 590H1200V600H1190Z", "f": "#fff"});
        let s = light(json!({}), panel, float);
        for width in [320, 700, 2600] {
            for (scale, long) in [(1.0, 10), (1.5, 15)] {
                let px = |n: f32| (n * scale) as u32;
                let ends = |p: SharedPixelBuffer<Rgba8Pixel>, y: u32| {
                    assert_eq!(p.width(), width);
                    let row = &p.as_slice()[(y * width) as usize..][..width as usize];
                    let on = |p: &&Rgba8Pixel| (p.r, p.a) == (255, 255);
                    let (left, right) = (row.iter().take_while(on).count(), row.iter().rev().take_while(on).count());
                    (left, right)
                };
                let panel = || s.panel(width, px(88.0), px(24.0) as f32, scale, px(24.0) as f32);
                assert_eq!(panel().height(), px(112.0));
                assert_eq!(ends(panel(), px(24.0 + 45.0)), (long, long), "{width}, {scale}");
                assert_eq!(ends(panel(), 0), (long, 0), "{width}, {scale}");
                let float = s.float(width, px(150.0), scale, [9, 9, 9, 255]);
                let float = Image::from_rgb8(float).to_rgba8().unwrap();
                assert_eq!(ends(float, px(145.0)), (long, long), "{width}, {scale}");
            }
        }
    }

    #[test]
    fn a_wide_floating_window_has_ornaments_at_its_ends_only() {
        let float = json!({"d": "M0 0H80V600H0ZM1120 0H1200V600H1120ZM80 590H1120V600H80Z", "f": "#fff"});
        let s = light(json!({}), json!({}), float);
        for width in [700, 1000, 1141, 1291, 1292, 1950, 2400, 3001, 3741, 8000] {
            for (scale, long) in [(1.0, 80), (1.25, 100)] {
                let p = s.float(width, 150, scale, [9, 9, 9, 255]);
                let rows: Vec<_> = p.as_slice().chunks(width as usize).collect();
                assert!(rows[149].iter().all(|p| *p == WHITE), "{width}, {scale}");
                let ends = |x: usize| x < long || x >= width as usize - long;
                assert!(rows[9].iter().enumerate().all(|(x, p)| (*p == WHITE) == ends(x)), "{width}, {scale}");
            }
        }
    }

    #[test]
    fn a_quiet_ground_passes_and_a_loud_one_is_named() {
        let own = pack::read(include_bytes!("../../TESTDATA/themes/papercut-light.theme")).unwrap();
        let Art::Drawn(s) = &own.art else { panic!("not drawn") };
        assert!(s.light() && s.ground.is_some() && s.float.is_some());
        assert_eq!(faults(&own), Vec::<String>::new());
        let look = theme::Theme::default;
        let block = |x: i32, y: i32| json!({"d": format!("M{x} {y}h20v20h-20Z"), "f": "#fff"});
        // Too near to the quieter words only.
        let gray = json!({"d": "M100 570h20v20h-20Z", "f": "#686868"});
        let all = faults(&pack(light(json!({}), json!({}), gray), look()));
        assert!(all.len() == 1 && all[0].contains("“dim”"), "{all:?}");
        let named = |ground, float, what: &str| {
            let all = faults(&pack(light(ground, json!({}), float), look()));
            assert!(all.len() == 1 && all[0].contains(what), "{what}: {all:?}");
        };
        named(block(3400, 1700), json!({}), "ground");
        named(json!({}), block(100, 570), "float");
        // Behind the player and along the edges anything may lie.
        let edges = json!({"d": "M0 0H1200V600H0ZM12 0V588H1188V0Z", "f": "#fff", "e": 1});
        assert_eq!(faults(&pack(light(block(3400, 2100), json!({}), edges), look())), Vec::<String>::new());
        let pale = theme::Theme { dim: look().surface, ..look() };
        let all = faults(&pack(light(json!({}), json!({}), json!(null)), pale));
        assert!(all.len() == 2 && all.iter().all(|f| f.contains("“dim”")), "{all:?}");
    }

    /// `cargo test --release speed -- --ignored --nocapture`
    #[test]
    #[ignore = "measures"]
    fn speed() {
        for (name, s, _) in scenes() {
            let view = View { width: 1920, height: 1080, column: 826.0, above: 964.0, scale: 1.0 };
            let began = std::time::Instant::now();
            let mut shown = Shown::new(s, view, [0; 4], 0.0);
            let first = began.elapsed();
            // Twelve seconds at six places of a song of four minutes, 20 times a second. One thread.
            let (mut most, mut tiles, mut shares, mut ahead) = (std::time::Duration::ZERO, 0, vec![], 0.0);
            for part in 0..6 {
                let (mut here, mut next) = (std::time::Duration::ZERO, None);
                for i in 0..=240 {
                    let now = part as f32 * 640.0 + i as f32 * 0.8;
                    let one = std::time::Instant::now();
                    if i > 0 && next.is_none() {
                        next = shown.next().map(|n| n());
                        ahead += one.elapsed().as_secs_f32() / 72.0 * 100.0;
                    }
                    let mid = std::time::Instant::now();
                    let n = shown.go(now, next.take_if(|n| Span::number(now) == n.number)).len();
                    // The first of each place is a jump.
                    if i > 0 {
                        (here, most, tiles) = (here + one.elapsed(), most.max(mid.elapsed()), tiles + n);
                    }
                }
                shares.push(format!("{:.1}%", here.as_secs_f32() / 12.0 * 100.0));
            }
            println!(
                "{name}: first {first:?}, {shares:?} of a core, {ahead:.1}% ahead, at most {most:?}, {:.0} tiles a second",
                tiles as f32 / 72.0
            );
        }
    }
}
