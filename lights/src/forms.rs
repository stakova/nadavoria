//! What the lights form: for every picture, where each of them stands at a time, and how it shines.

use std::f32::consts::{PI, TAU};

use crate::{
    Camera, Light, N, Rgb, cos, fade,
    paint::{Cover, mix, sm},
    sin,
};

/// A light with rays, and a glint that lies on water. Those from 0 to 3 go from a point to a disc.
pub(crate) const STAR_KIND: u8 = 4;
pub(crate) const GLINT: u8 = 5;

/// The mosaic of an album has so many tiles on each side.
pub(crate) const TILES: usize = 48;
/// The lights of a sun or a moon; the others are the sea below it.
const BALL: usize = 2100;
const SUN: [Rgb; 4] = [[1.0, 0.24, 0.35], [1.0, 0.416, 0.227], [1.0, 0.63, 0.24], [1.0, 0.85, 0.467]];
const DAY: [Rgb; 8] = [
    [0.357, 0.42, 1.0],
    [0.784, 0.42, 1.0],
    [1.0, 0.5, 0.66],
    [1.0, 0.784, 0.38],
    [1.0, 0.886, 0.54],
    [1.0, 0.6, 0.29],
    [1.0, 0.353, 0.47],
    [0.545, 0.42, 1.0],
];

/// What a card shows.
#[derive(Clone, Debug)]
pub enum Shape {
    /// A sun that sinks into the sea.
    Sunset,
    /// The hours as a number, of points one unit high, and then a tower for each hour of the day.
    Time { digits: Vec<[f32; 2]> },
    /// A sheet of silk for each genre: its colour, and its share.
    Genres(Vec<(Rgb, f32)>),
    /// Rays around the picture of an artist.
    Artist,
    /// A cover made of lights, which then becomes the real one.
    Album,
    /// The month with one song lit; the camera goes into one of its lights, and finds the cover.
    Song { song: u32, plays: usize },
    /// Only that cover.
    Again { plays: usize },
    /// The month with one song lit.
    Days { song: u32 },
    /// A moon over the sea.
    Night,
    /// The whole month, played once more by a hand of light.
    Month,
}

#[derive(Default)]
pub(crate) struct Out {
    pub at: [f32; 3],
    pub color: Rgb,
    pub bright: f32,
    pub size: f32,
    pub kind: u8,
}

/// Which lights go first.
#[derive(Clone, Copy)]
pub(crate) enum Order {
    Chance,
    Other,
    Tower,
    Tile,
    Late,
}

impl Order {
    #[inline(always)]
    pub fn of(self, l: &Light) -> f32 {
        match self {
            Order::Chance => l.w,
            Order::Other => l.q,
            Order::Tower => 1.0 - (l.of_hour as f32 / 700.0).min(1.0),
            Order::Tile if l.n < TILES * TILES => (l.n % TILES + l.n / TILES) as f32 / (2 * TILES) as f32,
            Order::Tile => l.w,
            Order::Late => 1.0 - l.month,
        }
    }
}

enum What {
    Sunset,
    Number(Vec<[f32; 2]>),
    Towers { top: [f32; 24], step: f32 },
    Silk(Vec<Sheet>),
    Rays,
    Mosaic(Vec<Rgb>),
    Disc { only: Option<u32>, spin: f32, hand: bool, crowd: [f32; 24] },
    Spokes(usize),
    Moon,
}

struct Sheet {
    color: Rgb,
    share: f32,
    /// The first of its lights, and how they lie in it.
    from: usize,
    rows: usize,
    cols: usize,
    middle: f32,
}

pub(crate) struct Form {
    what: What,
    camera: Camera,
    /// Where on a tall screen the middle is.
    tall: (f32, f32),
    pub seconds: f32,
    pub spread: f32,
    pub order: Order,
    pub arc: f32,
    /// It begins at full speed.
    pub quick: bool,
    /// The lights stay as they are, and only the camera goes.
    pub keep: bool,
    /// The camera is somewhere else at once, and nobody sees it.
    pub rebase: bool,
}

const STAND: Camera = Camera { d: 3.2, pitch: 0.0, yaw: 0.0, up: 0.0, follow: 0.0, x: 0.705, y: 0.52, sway: 0.0 };

fn ramp(all: &[Rgb], x: f32) -> Rgb {
    let x = x.clamp(0.0, 1.0) * (all.len() - 1) as f32;
    let i = (x as usize).min(all.len() - 2);
    let u = x - i as f32;
    std::array::from_fn(|k| mix(all[i][k], all[i + 1][k], u))
}

fn twinkle(l: &Light, time: f32) -> f32 {
    0.5 + 0.5 * sin(time * l.speed + l.twinkle)
}

/// Lights on the water, which glitter below what shines over it.
fn sea(l: &Light, time: f32, far: f32, near_color: Rgb, color: Rgb, o: &mut Out) {
    let (j, all) = (l.n - BALL, N - BALL);
    let cols = 60;
    let u = ((j / cols) as f32 + 0.5) / (all / cols) as f32;
    let z = 2.35 - 8.5 * (1.0 - u).max(0.0).powf(1.7);
    let x = (((j % cols) as f32 + 0.5 + (l.q - 0.5) * 0.9) / cols as f32 * 2.0 - 1.0) * (3.2 - z) * 0.98;
    let w = sin(x * 2.1 + time * 0.9 + z) * 0.035 + sin(z * 3.4 - time * 1.5 + x * 0.6) * 0.03;
    let d = x / (0.34 + 0.11 * (3.2 - z));
    let p = fade((d * d).min(16.0));
    let g = twinkle(l, time * 1.5).powi(5);
    o.at = [x, -0.5 + w, z];
    o.color = if p > 0.35 { near_color } else { color };
    o.bright = (0.1 + p * 0.5 + g * (0.25 + 1.5 * p)) * sm(-6.4, -3.5, z) * (1.0 - sm(1.5, 2.3, z) * 0.7) * far;
    (o.size, o.kind) = (0.8 + g * 0.9 * p, GLINT);
}

impl Form {
    pub fn stages(s: &Shape) -> usize {
        match s {
            Shape::Time { .. } => 2,
            Shape::Song { .. } => 3,
            _ => 1,
        }
    }

    /// When a stage begins, if there is one.
    pub fn begins(s: &Shape, stage: usize) -> Option<f32> {
        match (s, stage) {
            (Shape::Time { .. }, 1) => Some(3.1),
            (Shape::Song { .. }, 1) => Some(1.55),
            (Shape::Song { .. }, 2) => Some(3.5),
            _ => None,
        }
    }

    pub fn of(s: &Shape, stage: usize, per_hour: &[usize; 24], cover: Option<&Cover>) -> Form {
        let form = |what, seconds, spread, order, arc, camera| Form {
            what,
            camera,
            tall: (0.5, 0.72),
            seconds,
            spread,
            order,
            arc,
            quick: false,
            keep: false,
            rebase: false,
        };
        let deg = PI / 180.0;
        // Where many come together each is dimmer, or all would be white.
        let crowd = per_hour.map(|n| (N as f32 / 14.0 / n.max(1) as f32).sqrt().clamp(0.4, 1.0));
        let disc = |only| What::Disc { only: Some(only), spin: 0.045, hand: false, crowd };
        let spokes = |plays: usize| {
            // A few plays have more spokes each, or there would be no ring.
            let n = plays.clamp(1, 110);
            form(What::Spokes(n * 36_usize.div_ceil(n)), 2.2, 0.1, Order::Chance, 0.0, Camera { sway: 0.8, ..STAND })
        };
        match s {
            Shape::Sunset => Form {
                tall: (0.5, 0.7),
                quick: true,
                ..form(What::Sunset, 3.0, 0.4, Order::Chance, 0.5, Camera { x: 0.5, y: 0.72, ..STAND })
            },
            Shape::Time { digits } if stage == 0 => {
                let camera = Camera { d: 2.7, x: 0.6, yaw: -0.18, sway: 0.5, ..STAND };
                let digits = if digits.is_empty() { vec![[0.0; 2]] } else { digits.clone() };
                form(What::Number(digits), 1.8, 0.4, Order::Chance, 0.7, camera)
            }
            Shape::Time { .. } => {
                let top = per_hour.map(|n| n as f32 / 15.0);
                let step = 0.62 / top.iter().fold(8.0, |a: f32, b| a.max(*b));
                let camera = Camera { d: 3.15, pitch: 24.0 * deg, up: 0.2, ..STAND };
                form(What::Towers { top, step }, 2.0, 0.45, Order::Tower, 0.25, camera)
            }
            Shape::Genres(all) => {
                let sum = all.iter().map(|g| g.1).sum::<f32>().max(0.001);
                let mut from = 0;
                let mut sheets = vec![];
                for (i, (color, share)) in all.iter().enumerate() {
                    let share = share / sum;
                    let count = if i + 1 == all.len() { N - from } else { ((share * N as f32) as usize).min(N - from) };
                    let rows = (6.0 + share * 17.0).round() as usize;
                    let middle = [-0.1, 0.52, -0.62, 0.86, -0.98][i % 5];
                    sheets.push(Sheet { color: *color, share, from, rows, cols: count.div_ceil(rows).max(1), middle });
                    from += count;
                }
                let camera = Camera { d: 2.9, yaw: 0.22, x: 0.52, y: 0.5, ..STAND };
                Form { tall: (0.5, 0.7), ..form(What::Silk(sheets), 2.2, 0.3, Order::Other, 0.35, camera) }
            }
            Shape::Artist => form(What::Rays, 2.1, 0.4, Order::Chance, 0.5, Camera { d: 3.3, yaw: 0.12, ..STAND }),
            Shape::Album => {
                let tiles = cover.map_or_else(
                    || (0..TILES * TILES).map(|i| ramp(&SUN, (i / TILES) as f32 / TILES as f32)).collect(),
                    |c| c.tiles.clone(),
                );
                form(What::Mosaic(tiles), 1.9, 0.55, Order::Tile, 0.6, Camera { sway: 1.5, ..STAND })
            }
            Shape::Song { song, .. } if stage == 0 => {
                form(disc(*song), 1.7, 0.25, Order::Other, 0.35, Camera { pitch: 62.0 * deg, ..STAND })
            }
            Shape::Song { song, .. } if stage == 1 => Form {
                keep: true,
                ..form(
                    disc(*song),
                    1.95,
                    0.0,
                    Order::Other,
                    0.0,
                    Camera { pitch: 36.0 * deg, d: 0.13, follow: 1.0, ..STAND },
                )
            },
            Shape::Song { plays, .. } => Form { rebase: true, quick: true, ..spokes(*plays) },
            Shape::Again { plays } => spokes(*plays),
            Shape::Days { song } => {
                let camera = Camera { pitch: 58.0 * deg, d: 3.15, sway: 0.5, ..STAND };
                form(disc(*song), 2.2, 0.4, Order::Late, 0.5, camera)
            }
            Shape::Night => {
                Form { tall: (0.5, 0.74), ..form(What::Moon, 2.3, 0.4, Order::Chance, 0.5, Camera { y: 0.7, ..STAND }) }
            }
            Shape::Month => Form {
                tall: (0.5, 0.77),
                ..form(
                    What::Disc { only: None, spin: 0.02, hand: true, crowd },
                    2.6,
                    0.45,
                    Order::Late,
                    0.6,
                    Camera { pitch: 54.0 * deg, d: 3.15, sway: 0.5, ..STAND },
                )
            },
        }
    }

    pub fn camera(&self, tall: bool) -> Camera {
        let (x, y) = if tall { self.tall } else { (self.camera.x, self.camera.y) };
        Camera { x, y, ..self.camera }
    }

    /// The light that the camera goes to: a play of the song, best one of an evening in the middle of the month.
    pub fn star(&self, lights: &[Light]) -> Option<usize> {
        let What::Disc { only: Some(only), .. } = self.what else { return None };
        let far = |l: &Light| (l.month - 0.4).abs() + (l.day - 0.85).abs();
        let of = lights.iter().enumerate().filter(|(_, l)| l.song == only && l.trail == 0);
        of.min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map(|l| l.0)
    }

    /// Where a light is `t` seconds into the card.
    #[inline(always)]
    pub fn place(&self, l: &Light, star: bool, time: f32, t: f32, o: &mut Out) {
        o.kind = 0;
        match &self.what {
            What::Sunset => {
                if l.n >= BALL {
                    return sea(l, time, 1.0, SUN[2], SUN[0], o);
                }
                if l.n > 1800 {
                    // Arches of fire over its edge.
                    let j = (l.n - 1800) as f32;
                    let arch = (l.n - 1800) % 7;
                    let k = arch as f32;
                    let u = (j / 300.0 + time * 0.05 * (1.0 + k * 0.12)) % 1.0;
                    let b = 0.35 + k * 0.36 + sin(time * 0.1 + k) * 0.08;
                    let a = b + (u - 0.5) * (0.13 + 0.05 * (arch % 3) as f32) * 2.0;
                    let up = sin(u * PI);
                    let r = 1.02 + up * (0.2 + 0.09 * (arch * 5 % 4) as f32);
                    o.at = [cos(a) * r, sin(a) * r - 0.05, -0.9];
                    o.color = SUN[1 + arch % 3];
                    (o.bright, o.size) = (0.55 * up + 0.1, 0.9);
                    return;
                }
                let y = 1.0 - 2.0 * (l.n as f32 + 0.5) / 1800.0;
                let r = (1.0 - y * y).max(0.0).sqrt();
                let a = l.n as f32 * 2.399_963 % TAU + time * 0.07;
                let (x, z) = (cos(a) * r, sin(a) * r);
                let n = sin(x * 5.0 + time * 0.8) * sin(y * 6.0 - time * 0.6) * sin(z * 5.0 + time * 0.5);
                let r = 1.0 + n * 0.035;
                o.at = [x * r, y * r - 0.05, z.abs() * r * 0.7 - 0.9];
                o.color = ramp(&SUN, y * 0.55 + 0.5 + n * 0.4);
                o.bright = (0.3 + 0.55 * (n + 0.35).max(0.0) + l.mag * 0.12) * sm(-0.02, 0.03, y * r - 0.05);
                o.size = 1.05 + n * 0.6;
            }
            What::Number(points) => {
                let p = points[l.n * points.len() / N];
                let w = sin(p[0] * 3.0 - time * 1.8 + p[1] * 1.5);
                o.at = [
                    p[0] * 1.02 + (l.q - 0.5) * 0.018,
                    p[1] * 1.02 + (l.r - 0.5) * 0.018,
                    w * 0.09 + (l.w - 0.5) * 0.1,
                ];
                o.color = ramp(&DAY, p[0] * 0.42 + 0.5 + w * 0.06);
                o.bright = 0.08 + 0.13 * w * w + l.rare * 1.1;
                o.size = 0.82 + l.rare * 1.4;
                o.kind = if l.rare > 0.8 && l.trail == 0 { STAR_KIND } else { 0 };
            }
            What::Towers { top, step } => {
                let hour = l.hour as f32;
                let turn = |c: usize| (hour + 0.12 + 0.76 * ((c % 5) as f32 + 0.5) / 5.0) / 24.0 * TAU + time * 0.12;
                let color = ramp(&DAY, hour / 23.0);
                if l.trail == 6 {
                    // Sparks that rise from it.
                    let u = (l.q + time * 0.042 * l.speed) % 1.0;
                    let a = turn(l.of_hour) - 2.1 + sin(time + l.twinkle) * 0.05 * u;
                    let r = 0.86 + (l.w - 0.5) * 0.2;
                    o.at = [sin(a) * r, -0.2 + u * 1.55 * (0.4 + top[l.hour] * step), -cos(a) * r];
                    o.color = color;
                    (o.bright, o.size) = (0.75 * sin(u * PI) * (0.4 + l.w), 0.95);
                    return;
                }
                let (c, level) = (l.of_hour % 15, (l.of_hour / 15) as f32);
                let a = turn(c) - 2.1;
                let r = 0.76 + (c / 5) as f32 * 0.085;
                let beat = sin(time * 2.2 - hour * 0.55).max(0.0).powi(4);
                let edge = level > top[l.hour] - 2.0;
                let high = level / top[l.hour].max(1.0);
                o.at = [sin(a) * r, level * step * (1.0 + 0.06 * beat) - 0.2, -cos(a) * r];
                o.color = color;
                o.bright = (0.08 + 0.17 * high * high + if edge { 0.4 } else { 0.0 }) * (1.0 + beat * 0.5);
                o.size = if edge { 1.25 } else { 0.9 };
            }
            What::Silk(sheets) => {
                let i = sheets.iter().rposition(|s| s.from <= l.n).unwrap_or(0);
                let Some(s) = sheets.get(i) else { return };
                let (j, g) = (l.n - s.from, i as f32);
                let u = ((j / s.rows) as f32 + 0.5) / s.cols as f32;
                let v = ((j % s.rows) as f32 + 0.5) / s.rows as f32 - 0.5;
                let x = u * 6.4 - 3.4;
                let turn = sin(x * 0.9 + time * 0.35 + g * 1.9) * 1.5 + time * 0.16 + g;
                let middle =
                    s.middle + sin(x * 1.05 + time * 0.45 + g * 1.7) * 0.27 + sin(x * 2.3 - time * 0.32 + g) * 0.07;
                let high = 0.16 + s.share * 1.15;
                let (up, deep) = (cos(turn), sin(turn));
                // Light that runs along it.
                let run = (u - time * 0.11 - g * 0.23).rem_euclid(1.0);
                let run = fade(run * 4.0);
                o.at = [x, middle + v * high * up, v * high * deep * 1.6 + sin(x * 1.2 + g * 2.0 + time * 0.3) * 0.5];
                o.color = s.color;
                let hem = if v.abs() > 0.465 { 0.3 } else { 0.0 };
                o.bright = 0.17 + 0.32 * (1.0 - up.abs()) + 0.42 * run + hem + l.rare * 0.9;
                o.size = 0.85 + run * 0.6;
            }
            What::Rays => {
                if l.n % 5 == 4 {
                    o.at = [(l.q - 0.5) * 9.0, (l.w - 0.5) * 6.0, -2.0 - l.r * 4.0];
                    o.color = l.play;
                    (o.bright, o.size) = (0.2 + 0.6 * twinkle(l, time).powi(3), 0.95);
                    return;
                }
                let ray = l.n % 90;
                let a = ray as f32 / 90.0 * TAU;
                let long = 0.22
                    + 0.95 * (0.5 + 0.5 * sin(a * 3.0 + time * 0.21 + 1.0)) * (0.5 + 0.5 * sin(a * 7.0 - time * 0.33))
                    + 0.25 * (ray * 37 % 11) as f32 / 11.0;
                let u = (l.q + time * 0.045 * (0.6 + 0.5 * (ray * 13 % 7) as f32 / 7.0)) % 1.0;
                let r = 0.8 + u * long * 1.25;
                let a = a + sin(u * 2.6 + a * 4.0 + time * 0.4) * 0.13 * u + (l.w - 0.5) * 0.045;
                o.at = [cos(a) * r, sin(a) * r, -0.15 + (l.r - 0.5) * 0.5 * u];
                o.color = ramp(&[[1.0, 0.93, 0.78], [1.0, 0.66, 0.28], [1.0, 0.3, 0.2], [0.8, 0.15, 0.4]], u * 1.05);
                o.bright = (0.62 * (1.0 - u) * (1.0 - 0.3 * u) + 0.06) * (0.55 + l.mag * 0.5);
                o.size = 1.2 - 0.35 * u + l.rare;
                o.kind = if l.rare > 0.8 && l.trail == 0 { STAR_KIND } else { 0 };
            }
            What::Mosaic(tiles) => {
                const G: f32 = TILES as f32;
                if l.n < TILES * TILES {
                    let (x, y, c) = ((l.n % TILES) as f32, (l.n / TILES) as f32, tiles[l.n]);
                    let k = 1.0 - sm(2.3, 3.4, t);
                    let w = sin((x + y) * 0.16 - t * 5.0);
                    let up = (c[0] + c[1] + c[2]) / 3.0;
                    o.at = [(x + 0.5) / G * 1.76 - 0.88, 0.88 - (y + 0.5) / G * 1.76, (up * 0.55 + w * 0.07) * k];
                    o.color = c;
                    (o.bright, o.size) = ((0.3 + 0.2 * w * k) * (1.0 - sm(2.8, 3.5, t)), 1.45);
                    return;
                }
                // Lights that drift off its edges, in the colours that they have there.
                let u = (l.q + time * 0.03 * l.speed) % 1.0;
                let p = l.w * 2.0 - 1.0;
                let q = 0.9 + u * 1.25;
                let (x, y) = [(p, 1.0), (1.0, -p), (-p, -1.0), (-1.0, p)][l.n % 4];
                let tile = |v: f32| ((v.clamp(0.0, 0.99) * G) as usize).min(TILES - 1);
                o.at =
                    [x * q + sin(time + l.twinkle) * 0.04, y * q + cos(time * 0.8 + l.twinkle) * 0.04, -0.1 - u * 0.8];
                o.color = tiles[tile((1.0 - y) / 2.0) * TILES + tile((x + 1.0) / 2.0)];
                o.bright = 1.3 * (1.0 - u) * (1.0 - 0.4 * u) * (u * 9.0).min(1.0) * l.big;
                o.size = 1.0 + l.rare;
                o.kind = if l.rare > 0.75 && l.trail == 0 { STAR_KIND } else { 0 };
            }
            What::Disc { only, spin, hand, crowd } => {
                let a0 = l.day * TAU;
                let a = a0 + time * spin;
                let r = 1.2 - 0.84 * l.month;
                let lit = only.is_none_or(|s| s == l.song);
                let f = if *hand { fade((time * 0.8 - a0).rem_euclid(TAU) * 2.6) } else { 0.0 };
                o.at = [sin(a) * r, (l.q - 0.5) * 0.05 + f * 0.1 * (0.4 + l.w), -cos(a) * r];
                o.color = l.play;
                let base = match (lit, only) {
                    (true, Some(_)) => 1.25,
                    (true, None) => 0.2,
                    _ => 0.1,
                };
                let head = if *hand && l.trail == 0 { 1.5 } else { 1.0 };
                // The hours lie closer together here than anywhere.
                o.bright = base * head * l.mag * (1.0 + f * 2.2) * crowd[l.hour].powi(2);
                o.size = if lit && only.is_some() { 1.35 } else { 1.0 } * l.big * (1.0 + f * 0.35);
                o.kind = if l.rare > 0.72 && l.trail == 0 && lit { STAR_KIND } else { 0 };
            }
            What::Spokes(spokes) => {
                if star {
                    o.at = [0.0; 3];
                    o.color = [1.0, 0.86, 0.66];
                    (o.bright, o.size) = (1.5 * (1.0 - sm(3.6, 4.4, t)), 2.0);
                    return;
                }
                const LONG: usize = 34;
                // As many lights as 65 spokes have, so that few of them are thick.
                if l.n < 65 * LONG {
                    let s = l.n % spokes;
                    let j = l.n / spokes * (LONG - 1) / (65 * LONG / spokes - 1).max(1);
                    let (i, wide) = (s as f32, if *spokes < 65 { (l.q - 0.5) * 1.6 / *spokes as f32 } else { 0.0 });
                    let a = i / *spokes as f32 * TAU + time * 0.05 + wide;
                    let beat = (sin(i * 1.7 + time * 2.1) * sin(i * 0.61 - time * 1.3)).abs();
                    let high = 0.16 + 0.62 * beat + 0.12 * sin(time * 4.4 + i * 0.2).powi(2);
                    let j = j.min(LONG - 1);
                    let v = j as f32 / (LONG - 1) as f32;
                    let r = 1.1 + v * high;
                    o.at = [cos(a) * r, sin(a) * r, -0.25 + v * 0.25];
                    o.color = ramp(&[[0.5, 0.78, 1.0], [1.0, 0.86, 0.62], [1.0, 0.52, 0.42]], v);
                    let end = j == LONG - 1;
                    o.bright = (0.2 + 0.75 * v * v * v) * 1.1 + if end { 0.8 } else { 0.0 };
                    o.size = if end { 1.7 } else { 0.85 };
                    return;
                }
                o.at = [(l.q - 0.5) * 10.0, (l.w - 0.5) * 6.6, -1.5 - l.r * 5.0];
                o.color = l.play;
                (o.bright, o.size) = (0.15 + 0.8 * twinkle(l, time).powi(3), 1.1 + l.rare * 1.5);
                o.kind = if l.rare > 0.7 && l.trail == 0 { STAR_KIND } else { 0 };
            }
            What::Moon => {
                if l.n >= BALL {
                    return sea(l, time, 0.95, [1.0, 0.83, 0.86], [0.62, 0.42, 1.0], o);
                }
                let y = 1.0 - 2.0 * (l.n as f32 + 0.5) / BALL as f32;
                let r = (1.0 - y * y).max(0.0).sqrt();
                let a = l.n as f32 * 2.399_963 % TAU + time * 0.05;
                let (x, z) = (cos(a) * r, sin(a) * r);
                let d = x * 0.74 + y * 0.4 - z * 0.1;
                let spots = sin(x * 7.0 + 2.0) * sin(y * 8.0 + 1.0) * sin(z * 7.0);
                o.at = [x * 0.72, y * 0.72 + 0.5, z * 0.72 - 1.0];
                o.color = [1.0, 0.8 + 0.14 * d, 0.84 + 0.1 * d];
                o.bright = (sm(0.12, 0.85, d) * (0.42 + spots * 0.5) + 0.03) * sm(-0.01, 0.03, y * 0.72 + 0.5);
                o.size = 1.1;
            }
        }
    }
}
