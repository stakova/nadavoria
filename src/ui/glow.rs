//! The month as a record: its groove runs inwards from the first day to the last, a turn for each, with midnight at
//! the top. Each song leaves a light in its cover's colour where it was played, which fades behind it.

use std::collections::HashSet;

use slint::{Rgba8Pixel, SharedPixelBuffer};

use super::images::Pixels;
use crate::{
    recap::Recap,
    theme::{Rgba, Theme},
    tone,
};

pub type Picture = SharedPixelBuffer<Rgba8Pixel>;

/// Where the rings begin and end, and the label within them, as shares of the record's radius.
const OUTER: f32 = 0.965;
const INNER: f32 = 0.44;
pub const LABEL: f32 = 0.375;
/// The turn is told in half minutes.
const TURN: usize = 2880;
/// So long, in minutes, until a light has lost two thirds of itself.
const FADES: f32 = 75.0;
/// Half minutes on each side that a colour runs into.
const SOFT: usize = 2;
/// What is left of the lights that a card is not about.
const ASIDE: f32 = 0.15;
/// How far the light of a ring falls on those beside it.
const NEAR: i32 = 3;

/// What of the month shines, and what lies in the middle.
#[derive(Clone, Default)]
pub struct Shine {
    /// The songs whose lights shine, or all.
    pub own: Option<HashSet<usize>>,
    /// Only those after midnight.
    pub night: bool,
    /// The last day, or all.
    pub until: Option<u32>,
    /// A cover for the label, which is plain without one.
    pub cover: Option<Pixels>,
}

/// The colours of the record on a theme's ground.
#[derive(Clone, PartialEq, Debug)]
pub struct Paint {
    /// The ground is dark, so lights are light.
    dark: bool,
    groove: [f32; 3],
    body: Rgba,
    /// For songs whose cover's colour nobody knows.
    plain: [f32; 3],
    /// Pixel art: nothing is half there.
    pub blocks: bool,
}

fn floats(c: Rgba) -> [f32; 3] {
    [c[0], c[1], c[2]].map(f32::from)
}

impl Paint {
    pub fn of(t: &Theme) -> Paint {
        let light = |c: Rgba| floats(c).iter().sum::<f32>();
        let dark = light(t.background) < light(t.text);
        let [r, g, b, _] = if dark { t.background_end } else { t.surface };
        Paint {
            dark,
            groove: floats(t.text),
            body: [r, g, b, if dark { 150 } else { 170 }],
            plain: floats(t.accent),
            blocks: t.pixel_art,
        }
    }

    fn colour(&self, tone: Option<tone::Tone>) -> [f32; 3] {
        let (l, chroma) = if self.dark { (0.72, 0.19) } else { (0.6, 0.19) };
        tone.map_or(self.plain, |t| tone::lamp(t, l, chroma).map(f32::from))
    }
}

/// The light on the rings, red, green, blue and how much, for each half minute of each day.
fn lights(r: &Recap, paint: &Paint, shine: &Shine) -> Vec<[f32; 4]> {
    let days = r.month.days() as usize;
    let mut out = vec![[0.0f32; 4]; days * TURN];
    let fade = (-0.5 / FADES).exp();
    let (mut at, mut left, mut color) = (0, 0.0f32, [0.0; 3]);
    let mut go = |at: &mut usize, left: &mut f32, color: [f32; 3], to: usize| {
        while *at < to.min(out.len()) && *left > 0.012 {
            out[*at] = [color[0], color[1], color[2], *left];
            *left *= fade;
            *at += 1;
        }
    };
    for l in &r.lights {
        let begins = (l.day as usize - 1) * TURN + l.minute as usize * 2;
        go(&mut at, &mut left, color, begins);
        let lit = shine.own.as_ref().is_none_or(|own| own.contains(&l.song)) && (!shine.night || l.minute < 5 * 60);
        color = paint.colour(r.songs[l.song].tone());
        let full = if lit { 1.0 } else { ASIDE };
        // As long as it was heard; two songs in a row do not overlap.
        let ends = (begins + (l.heard as usize).div_ceil(30)).min(days * TURN);
        out_fill(&mut go, begins, ends, color, full);
        (at, left) = (ends, full * 0.6);
    }
    go(&mut at, &mut left, color, usize::MAX);
    if !paint.blocks { soft(&out) } else { out }
}

/// Lets each colour run into the next one along the groove.
fn soft(all: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let mut sum = [0.0f32; 4];
    let mut take = |i: usize, sign: f32| {
        if let Some([r, g, b, much]) = all.get(i) {
            for (s, c) in sum.iter_mut().zip([r * much, g * much, b * much, *much]) {
                *s += c * sign;
            }
        }
        sum
    };
    (0..SOFT).for_each(|i| _ = take(i, 1.0));
    let one = |i: usize| {
        let [r, g, b, much] = take(i + SOFT, 1.0);
        if i >= SOFT {
            take(i - SOFT, -1.0);
        }
        if much < 0.01 { [0.0; 4] } else { [r / much, g / much, b / much, much / (2 * SOFT + 1) as f32] }
    };
    (0..all.len()).map(one).collect()
}

/// Lights a stretch evenly.
fn out_fill(
    go: &mut impl FnMut(&mut usize, &mut f32, [f32; 3], usize),
    from: usize,
    to: usize,
    color: [f32; 3],
    full: f32,
) {
    for i in from..to {
        go(&mut { i }, &mut { full }, color, i + 1);
    }
}

/// Paints the record `side` pixels wide.
pub fn record(r: &Recap, side: u32, paint: &Paint, shine: &Shine) -> Picture {
    let mut out = Picture::new(side, side);
    let days = r.month.days() as i32;
    let (radius, label) = (side as f32 / 2.0, side as f32 / 2.0 * LABEL);
    let pitch = radius * (OUTER - INNER) / (days + 1) as f32;
    let lights = lights(r, paint, shine);
    let last = r.last_day() as i32;
    let until = shine.until.map_or(days, |d| d as i32);
    let cover = shine.cover.as_ref().map(|c| (c.as_slice(), c.width() as f32));
    let edge = |d: f32| (d + 0.5).clamp(0.0, 1.0);
    let body = floats(paint.body);
    let blocks = paint.blocks;
    for (i, p) in out.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((i as u32 % side) as f32 + 0.5 - radius, (i as u32 / side) as f32 + 0.5 - radius);
        let from_middle = x.hypot(y);
        if from_middle > radius {
            continue;
        }
        // Colour and how much of it, one over the other.
        let mut c = body;
        let mut a = f32::from(paint.body[3]) / 255.0 * if blocks { 1.0 } else { edge(radius - 0.5 - from_middle) };
        let mut over = |color: [f32; 3], much: f32| {
            let sum = much + a * (1.0 - much);
            if sum > 0.0 {
                c = std::array::from_fn(|k| (color[k] * much + c[k] * a * (1.0 - much)) / sum);
            }
            a = sum;
        };
        // The groove of a day ends where that of the next one begins.
        let turn = (x.atan2(-y) / std::f32::consts::TAU).rem_euclid(1.0);
        let ring = (radius * OUTER - from_middle) / pitch - 0.5 - turn;
        if ring > -3.5 && ring < days as f32 + 2.5 {
            let day = ring.round() as i32;
            let off = ring - day as f32;
            if (0..days).contains(&day) {
                let quiet = if day < last && day < until { 0.12 } else { 0.05 };
                let line = if blocks { f32::from(off.abs() < 0.3) } else { (1.0 - off.abs() * 2.4).max(0.0) };
                over(paint.groove, quiet * line);
            }
            let at = ((turn * TURN as f32) as usize).min(TURN - 1);
            for d in (day - NEAR).max(0)..=(day + NEAR).min(days - 1).min(until - 1) {
                let [red, green, blue, much] = lights[d as usize * TURN + at];
                if much == 0.0 {
                    continue;
                }
                let off = ring - d as f32;
                let light = [red, green, blue];
                if blocks {
                    over(light, f32::from(off.abs() <= 0.5) * (much * 4.0).round() / 4.0);
                    continue;
                }
                // Its glow, and the thread itself, which is hotter while the song plays.
                over(light, much * 0.34 * (-(off / 1.5).powi(2)).exp());
                let hot = if paint.dark { 0.22 * much * much } else { 0.0 };
                over(light.map(|c| c + (255.0 - c) * hot), much * (-(off / 0.38).powi(2)).exp());
            }
        }
        let much = if blocks { f32::from(from_middle < label) } else { edge(label - from_middle) };
        if much > 0.0 {
            let on_label = |v: f32, side: f32| (((v / label + 1.0) / 2.0 * side) as usize).min(side as usize - 1);
            over(
                cover.map_or(paint.plain, |(c, side)| {
                    let p = c[on_label(y, side) * side as usize + on_label(x, side)];
                    [p.r, p.g, p.b].map(f32::from)
                }),
                much,
            );
            // The hole.
            let hole = label * 0.055;
            over(body, if blocks { f32::from(from_middle < hole.max(1.0)) } else { edge(hole - from_middle) });
        }
        *p = Rgba8Pixel {
            r: (c[0] * a + 0.5) as u8,
            g: (c[1] * a + 0.5) as u8,
            b: (c[2] * a + 0.5) as u8,
            a: (a * 255.0 + 0.5) as u8,
        };
    }
    out
}
