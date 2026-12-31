//! Puts it on the pixels, three bytes each: the sky with the glow of the lights, their stamps, letters and covers.

use crate::{Chance, Rgb, Scene, Shape, fade, forms::GLINT, forms::STAR_KIND, forms::TILES, sin};

/// The sky and the glow have one point for so many pixels.
const CELL: usize = 8;
/// Bytes that are painted at once: eight pixels.
const RUN: usize = CELL * 3;
const NOISE: usize = 64;
/// A stamp may be so much brighter than its light.
const BRIGHT: f32 = 1.5;

#[inline(always)]
pub(crate) fn mix(a: f32, b: f32, u: f32) -> f32 {
    a + (b - a) * u
}
/// From 0 to 1 between `a` and `b`, softly at both ends.
#[inline(always)]
pub(crate) fn sm(a: f32, b: f32, x: f32) -> f32 {
    let x = ((x - a) / (b - a)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
fn blend(a: Rgb, b: Rgb, u: f32) -> Rgb {
    std::array::from_fn(|i| mix(a[i], b[i], u))
}

/// What the sky does behind a picture: how much it billows, how bright a sun stands in it and how high, and whether
/// water lies below.
struct Air {
    flow: f32,
    sun: f32,
    sea: f32,
    up: f32,
}

fn air(s: &Shape) -> Air {
    let (flow, sun, sea, up) = match s {
        Shape::Sunset => (0.34, 1.0, 1.0, 0.0),
        Shape::Time { .. } | Shape::Days { .. } => (0.8, 0.0, 0.0, 0.0),
        Shape::Genres(_) => (1.0, 0.0, 0.0, 0.0),
        Shape::Artist => (0.75, 0.55, 0.0, 0.0),
        Shape::Album => (0.95, 0.3, 0.0, 0.0),
        Shape::Song { .. } | Shape::Again { .. } => (0.85, 0.0, 0.0, 0.0),
        Shape::Night => (0.5, 0.3, 1.0, -0.4),
        Shape::Month => (0.8, 0.12, 0.0, 0.0),
    };
    Air { flow, sun, sea, up }
}

struct Mote {
    x: f32,
    y: f32,
    size: f32,
    speed: f32,
    phase: f32,
    near: bool,
}

pub(crate) struct Sky {
    /// Points in a row, and rows.
    wide: usize,
    high: usize,
    noise: Vec<f32>,
    rough: Vec<Rgb>,
    sky: Vec<f32>,
    glow: Vec<f32>,
    blur: Vec<f32>,
    sum: Vec<u16>,
    grain: Vec<u16>,
    /// How bright a light may be in front of the words there.
    quiet: Vec<f32>,
    look: Option<([Rgb; 4], Air)>,
    /// Darker where the words are.
    zone: [f32; 4],
    turn: usize,
    motes: Vec<Mote>,
}

impl Sky {
    pub fn new() -> Sky {
        let mut c = Chance(77);
        let noise = (0..NOISE * NOISE).map(|_| c.next()).collect();
        let grain = (0..4096).flat_map(|_| [(c.next() * 700.0) as u16; 3]).collect();
        let motes = (0..180).map(|i| {
            let near = i < 22;
            let size = if near { c.next() * 30.0 + 16.0 } else { c.next() * 3.0 + 3.0 };
            Mote { x: c.next(), y: c.next(), size, speed: c.next() * 0.018 + 0.006, phase: c.next() * 9.0, near }
        });
        Sky {
            wide: 0,
            high: 0,
            noise,
            rough: vec![],
            sky: vec![],
            glow: vec![],
            blur: vec![],
            sum: vec![],
            grain,
            quiet: vec![],
            look: None,
            zone: [0.0; 4],
            turn: 0,
            motes: motes.collect(),
        }
    }

    fn zone(s: &Scene, (w, h): (usize, usize)) -> [f32; 4] {
        let none = [f32::MAX, f32::MAX, 0.0, 0.0];
        let mut z = s
            .words
            .iter()
            .map(Word::bounds)
            .fold(none, |z, b| [z[0].min(b[0]), z[1].min(b[1]), z[2].max(b[2]), z[3].max(b[3])]);
        if z == none {
            return [-1e4, -1e4, -1e4, -1e4];
        }
        match s.shape {
            Shape::Sunset if w > h => z = [0.0, 0.0, w as f32, z[3]],
            Shape::Genres(_) if w > h => z[2] = z[2].min(w as f32 * 0.6),
            _ => {}
        }
        z
    }

    /// At once as the card wants it.
    pub fn settle(&mut self, s: &Scene, size: (usize, usize)) {
        self.look = Some((s.sky, air(&s.shape)));
        self.zone = Self::zone(s, size);
        self.turn = 0;
    }

    pub fn go(&mut self, s: &Scene, dt: f32, size: (usize, usize), t: f32) {
        let (wide, high) = (size.0 / CELL + 2, size.1 / CELL + 2);
        if (self.wide, self.high) != (wide, high) {
            (self.wide, self.high, self.turn) = (wide, high, 0);
            let n = wide * high * 3;
            self.sky = vec![0.0; n];
            self.glow = vec![0.0; n];
            self.blur = vec![0.0; n];
            self.sum = vec![0; n];
            self.quiet = vec![1.0; wide * high];
            self.zone = Self::zone(s, size);
        }
        let to = air(&s.shape);
        let (look, now) = self.look.get_or_insert_with(|| (s.sky, air(&s.shape)));
        let k = 1.0 - (-dt * 1.8).exp();
        for (c, to) in look.iter_mut().zip(&s.sky) {
            *c = blend(*c, *to, k);
        }
        for (v, to) in
            [&mut now.flow, &mut now.sun, &mut now.sea, &mut now.up].into_iter().zip([to.flow, to.sun, to.sea, to.up])
        {
            *v = mix(*v, to, k);
        }
        let k = 1.0 - (-dt * 3.0).exp();
        for (v, to) in self.zone.iter_mut().zip(Self::zone(s, size)) {
            *v = mix(*v, to, k);
        }
        if self.turn.is_multiple_of(3) {
            self.hush(s, t);
        }
    }

    /// No light stands in front of small words, and those in front of large ones are dimmer.
    fn hush(&mut self, s: &Scene, t: f32) {
        self.quiet.fill(1.0);
        let words = s.words.iter().map(|w| (w.bounds(), w.lit, w.at)).chain(s.clear.iter().map(|b| (*b, false, -9.0)));
        for (b, lit, at) in words {
            let (far_x, far_y) = if lit { (1.0, 1.0) } else { (56.0, 34.0) };
            let there = if lit { sm(at, at + 0.8, t) * 0.5 } else { sm(at - 0.5, at + 0.3, t) };
            if there <= 0.0 {
                continue;
            }
            let cell = |v: f32, most: usize| ((v / CELL as f32) as usize).min(most);
            for y in cell(b[1] - far_y, self.high)..cell(b[3] + far_y + CELL as f32, self.high) {
                for x in cell(b[0] - far_x, self.wide)..cell(b[2] + far_x + CELL as f32, self.wide) {
                    let (px, py) = ((x * CELL) as f32, (y * CELL) as f32);
                    let dx = (b[0] - px).max(px - b[2]).max(0.0) / far_x;
                    let dy = (b[1] - py).max(py - b[3]).max(0.0) / far_y;
                    let d = dx.max(dy).min(1.0);
                    let to = if lit { 0.0 } else { 0.04 + 0.96 * d * d };
                    let q = &mut self.quiet[y * self.wide + x];
                    *q = q.min(mix(1.0, to, there));
                }
            }
        }
    }

    #[inline(always)]
    pub fn quiet(&self, x: f32, y: f32) -> f32 {
        let (x, y) = ((x / CELL as f32 + 0.5) as usize, (y / CELL as f32 + 0.5) as usize);
        self.quiet[y.min(self.high - 1) * self.wide + x.min(self.wide - 1)]
    }

    pub fn dark(&mut self) {
        self.glow.fill(0.0);
    }

    /// The light that a light throws on the sky around it.
    #[inline(always)]
    pub fn glow(&mut self, x: f32, y: f32, r: f32, color: Rgb) {
        let (x, y) = (x / CELL as f32, y / CELL as f32);
        if x < 0.0 || y < 0.0 {
            return;
        }
        let (i, j) = (x as usize, y as usize);
        if i + 1 >= self.wide || j + 1 >= self.high {
            return;
        }
        let (fx, fy) = (x - i as f32, y - j as f32);
        let wide = (r * (1.6 / CELL as f32)).clamp(1.5, 5.0);
        let k = 0.45 * wide * wide;
        let at = (j * self.wide + i) * 3;
        for (at, k) in [
            (at, k * (1.0 - fx) * (1.0 - fy)),
            (at + 3, k * fx * (1.0 - fy)),
            (at + self.wide * 3, k * (1.0 - fx) * fy),
            (at + self.wide * 3 + 3, k * fx * fy),
        ] {
            if let Some(p) = self.glow.get_mut(at..at + 3) {
                p[0] += color[0] * k;
                p[1] += color[1] * k;
                p[2] += color[2] * k;
            }
        }
    }

    /// One large soft light.
    pub fn shine(&mut self, (x, y): (f32, f32), r: f32, color: Rgb) {
        if color.iter().all(|c| *c < 0.004) {
            return;
        }
        let (cx, cy, r) = (x / CELL as f32, y / CELL as f32, r / CELL as f32);
        let ends =
            |c: f32, most: usize| ((c - r).max(0.0) as usize).min(most)..((c + r + 1.0).max(0.0) as usize).min(most);
        for y in ends(cy, self.high) {
            for x in ends(cx, self.wide) {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)) / (r * r);
                if d < 1.0 {
                    let k = (fade(d * 9.0) * 0.9 + fade(d * 60.0)) * (1.0 - d);
                    let at = (y * self.wide + x) * 3;
                    self.glow[at..at + 3].iter_mut().zip(color).for_each(|(p, c)| *p += c * k);
                }
            }
        }
    }

    /// Dust in the air, some of it so near that it is out of focus.
    pub fn dust(&self, time: f32, middle: f32, k: f32, tall: bool, to: &mut Vec<Stamp>) {
        let Some((look, _)) = &self.look else { return };
        let (w, h) = (((self.wide - 2) * CELL) as f32, ((self.high - 2) * CELL) as f32);
        let tint = blend([1.0; 3], look[3], 0.6);
        for m in &self.motes {
            let y = (m.y - time * m.speed).rem_euclid(1.0);
            let side = (middle - 0.5) * if m.near { 0.35 } else { 0.08 };
            let x = (m.x + sin(time * 0.13 + m.phase) * 0.03 - side).rem_euclid(1.0);
            let beat = sin(time * 0.7 + m.phase * 3.0);
            let g = if m.near { 0.1 } else { 0.32 } * (0.4 + 0.6 * beat * beat) * sm(0.0, 0.1, y) * sm(1.0, 0.9, y);
            let g = g * self.quiet(x * w, y * h);
            let r = m.size * k * if tall { 0.7 } else { 1.0 };
            to.push(Stamp { x: x * w, y: y * h, r, kind: if m.near { 3 } else { 0 }, color: tint.map(|c| c * g) });
        }
    }

    #[inline(always)]
    fn noise(&self, x: f32, y: f32) -> f32 {
        let (x, y) = (x + 512.0, y + 512.0);
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = (x - i as f32, y - j as f32);
        let (fx, fy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
        let n = |i: usize, j: usize| self.noise[j % NOISE * NOISE + i % NOISE];
        mix(mix(n(i, j), n(i + 1, j), fx), mix(n(i, j + 1), n(i + 1, j + 1), fx), fy)
    }

    fn cloud(&self, x: f32, y: f32) -> f32 {
        self.noise(x, y) * 0.55
            + self.noise(x * 2.1 + 7.0, y * 2.1 + 7.0) * 0.28
            + self.noise(x * 4.3 + 3.0, y * 4.3 + 3.0) * 0.17
    }

    /// The sky alone. It changes slowly, so every third frame does, and each other point of each other row.
    fn air(&mut self, time: f32, (mx, my): (f32, f32), unit: f32, horizon: f32) {
        let Some((look, air)) = self.look.take() else { return };
        let (rw, rh) = (self.wide / 2 + 2, self.high / 2 + 2);
        let (w, h) = (((self.wide - 2) * CELL) as f32, ((self.high - 2) * CELL) as f32);
        let mut rough = std::mem::take(&mut self.rough);
        rough.clear();
        let base = mix(1.25, horizon / h, air.sea).max(0.05);
        let step = (CELL * 2) as f32;
        let ground = 0.3 + 0.55 * air.flow;
        for j in 0..rh {
            let gy = j as f32 * step;
            let y = gy / h / base;
            let below = sm(0.985, 1.015, y) * air.sea;
            let yy = mix(y, 2.0 - y, below);
            let high = yy.max(0.0).powf(1.7) * 0.86;
            let vy = (gy - my) / unit;
            let wy = mix(vy, 2.0 * (horizon - my) / unit - vy, below) * 0.9;
            let ripple = below * sin(gy * 0.16 + time * 2.0) * 0.05;
            for i in 0..rw {
                let gx = i as f32 * step;
                let vx = (gx - mx) / unit;
                let wx = vx * 0.55 + ripple;
                let a = self.cloud(wx * 1.1 + time * 0.05, wy * 1.1 + time * 0.02);
                let b = self.cloud(wx * 1.5 + a * 1.8 - time * 0.04 + 5.0, wy * 1.5 + a * 1.3 + time * 0.03 + 5.0);
                let x = (high + (b - 0.5) * air.flow * 1.15).clamp(0.0, 1.0) * 3.0;
                let k = (x as usize).min(2);
                let mut c = blend(look[k], look[k + 1], x - k as f32);
                let light = mix(1.0, 0.5 + 0.95 * sm(0.34, 0.78, b), ground);
                let d = vx * vx + (vy - air.up) * (vy - air.up);
                let (near, far) = (fade((d * 1.1).min(16.0)) * 0.75, fade((d.sqrt() * 1.15).min(16.0)) * 0.5);
                let out_x = (self.zone[0] - gx).max(gx - self.zone[2]).max(0.0) / (w * 0.09);
                let out_y = (self.zone[1] - gy).max(gy - self.zone[3]).max(0.0) / (w * 0.09);
                let words = mix(0.6, 1.0, sm(0.0, 1.6, (out_x * out_x + out_y * out_y).sqrt()));
                let (ex, ey) = (gx / w - 0.5, gy / h - 0.5);
                let all = 0.86 * mix(1.0, 0.5, below) * words * (1.0 - (ex * ex + ey * ey) * 0.75);
                for (n, c) in c.iter_mut().enumerate() {
                    *c = (*c * light + air.sun * (look[3][n] * near + look[2][n] * far)) * all;
                }
                rough.push(c);
            }
        }
        for y in 0..self.high {
            let (j, fy) = (y / 2, (y % 2) as f32 * 0.5);
            for (x, p) in self.sky[y * self.wide * 3..][..self.wide * 3].as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let (i, fx) = (x / 2, (x % 2) as f32 * 0.5);
                let at = j * rw + i;
                *p = blend(blend(rough[at], rough[at + 1], fx), blend(rough[at + rw], rough[at + rw + 1], fx), fy);
            }
        }
        self.rough = rough;
        self.look = Some((look, air));
    }

    /// Spreads the glow by the same weights to each side, first along the rows and then across them.
    fn spread(&mut self) {
        const W: [f32; 7] = [0.142, 0.133, 0.111, 0.083, 0.055, 0.032, 0.015];
        let row = self.wide * 3;
        const SIDE: usize = 6 * 3;
        // With the outermost points once more beyond the edges.
        let mut from = vec![0.0; row + 2 * SIDE];
        for (line, to) in self.glow.chunks_exact(row).zip(self.blur.chunks_exact_mut(row)) {
            from[SIDE..SIDE + row].copy_from_slice(line);
            for i in 0..SIDE {
                (from[i], from[SIDE + row + i]) = (line[i % 3], line[row - 3 + i % 3]);
            }
            to.fill(0.0);
            for (k, w) in W.iter().enumerate() {
                let (a, b) = (&from[SIDE - 3 * k..][..row], &from[SIDE + 3 * k..][..row]);
                let w = if k == 0 { w * 0.5 } else { *w };
                for ((t, a), b) in to.iter_mut().zip(a).zip(b) {
                    *t += (a + b) * w;
                }
            }
        }
        self.glow.fill(0.0);
        for (y, to) in self.glow.chunks_exact_mut(row).enumerate() {
            for (k, w) in W.iter().enumerate() {
                let w = if k == 0 { w * 0.5 } else { *w };
                let (a, b) = (y.saturating_sub(k), (y + k).min(self.high - 1));
                for ((t, a), b) in to.iter_mut().zip(&self.blur[a * row..][..row]).zip(&self.blur[b * row..][..row]) {
                    *t += (a + b) * w;
                }
            }
        }
        std::mem::swap(&mut self.glow, &mut self.blur);
    }

    /// The sky and the glow over it, onto every pixel.
    pub fn paint(&mut self, time: f32, middle: (f32, f32), unit: f32, horizon: f32, w: usize, out: &mut [u8]) {
        if self.turn.is_multiple_of(3) {
            self.air(time, middle, unit, horizon);
        }
        self.turn += 1;
        self.spread();
        for ((s, sky), glow) in self.sum.iter_mut().zip(&self.sky).zip(&self.blur) {
            // Between nothing and the most, so it fits.
            *s = ((sky + glow) * 1008.0).clamp(0.0, 1008.0) as i32 as u16;
        }
        let row = self.wide * 3;
        let mut line = vec![0u16; row];
        for (y, to) in out.chunks_exact_mut(w * 3).enumerate() {
            let (j, fy) = (y / CELL, (y % CELL) as u16);
            let (a, b) = (&self.sum[j * row..][..row], &self.sum[(j + 1) * row..][..row]);
            for ((l, a), b) in line.iter_mut().zip(a).zip(b) {
                *l = a * (CELL as u16 - fy) + b * fy;
            }
            // Fine noise, or the slow changes would show as stripes.
            let from = (y * 911 + self.turn * 77) % 512 * 3;
            let grain = self.grain[from..].as_chunks::<RUN>().0;
            let (whole, rest) = to.as_chunks_mut::<RUN>();
            for (i, to) in whole.iter_mut().enumerate() {
                cell(&line[i * 3..][..6], &grain[i % 400], to);
            }
            if !rest.is_empty() {
                let mut last = [0; RUN];
                cell(&line[whole.len() * 3..][..6], &grain[0], &mut last);
                rest.copy_from_slice(&last[..rest.len()]);
            }
        }
    }
}

/// Eight pixels between two points.
#[inline(always)]
fn cell(ends: &[u16], grain: &[u16; RUN], to: &mut [u8; RUN]) {
    const TO: [u16; RUN] = {
        let mut a = [0; RUN];
        let mut i = 0;
        while i < RUN {
            a[i] = (i / 3) as u16;
            i += 1;
        }
        a
    };
    let a: [u16; RUN] = std::array::from_fn(|i| ends[i % 3]);
    let b: [u16; RUN] = std::array::from_fn(|i| ends[3 + i % 3]);
    for i in 0..RUN {
        to[i] = ((a[i] * (CELL as u16 - TO[i]) + b[i] * TO[i] + grain[i]) >> 8) as u8;
    }
}

/// How out of focus a light is, from a point to a disc.
pub(crate) fn disc(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 3.0 + 0.5) as u8
}

pub(crate) struct Stamp {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub kind: u8,
    pub color: Rgb,
}

/// How bright a light is around its middle.
struct Mark {
    /// Pixels from its left and upper edge to the middle.
    left: i32,
    top: i32,
    /// Runs of eight pixels in a row.
    runs: usize,
    bytes: Vec<u8>,
}

const KINDS: usize = 6;
const SIZES: usize = 45;
const STEP: f32 = 1.1;
const LEAST: f32 = 1.2;
/// A small one is made for each quarter of a pixel that it may stand at, or it would jerk as it drifts.
const PARTS: usize = 4;

#[derive(Default)]
pub(crate) struct Stamps {
    scale: f32,
    marks: Vec<Option<Mark>>,
    /// The size for each quarter of a pixel of the radius.
    sizes: Vec<u8>,
    /// Those of a frame; kept for its room.
    pub list: Vec<Stamp>,
}

impl Mark {
    fn new(kind: u8, r: f32, (sx, sy): (f32, f32)) -> Mark {
        let shine = |x: f32, y: f32| {
            let (x, y) = (x / r, y / r);
            let d = x * x + y * y;
            match kind {
                GLINT => {
                    let d = x * x + y * y * 20.0;
                    (fade((d * 7.0).min(16.0)) * 1.1 + 0.3 * fade((d * 30.0).min(16.0))) * (1.0 - d).max(0.0)
                }
                STAR_KIND => {
                    let (a, b) = (x.abs(), y.abs());
                    let ray = |a: f32, b: f32| (-b * 26.0).exp() * (-a * 2.1).exp();
                    let rays = (ray(a, b) + ray(b, a)) * 0.8 * (1.0 - a.max(b) / 1.7).max(0.0);
                    (-d * 16.0).exp()
                        + 0.24 * (-d * 3.4).exp() * (1.0 - d / 2.9).max(0.0)
                        + rays
                        + 0.4 * (-d * 50.0).exp()
                }
                _ => {
                    let b = f32::from(kind) / 3.0;
                    let point = (-d * 20.0).exp() + 0.2 * (-d * 4.0).exp() * (1.0 - d) + 0.3 * (-d * 60.0).exp();
                    // It ends sooner than its last faint light, which the glow gives back.
                    let point = (point - 0.07).max(0.0) * 1.05;
                    let far = d.sqrt();
                    let disc = sm(1.0, 0.9, far) * (0.2 + 0.16 * sm(0.55, 0.95, far));
                    mix(point, disc, b)
                }
            }
        };
        let (rx, ry) = match kind {
            GLINT => (r * 0.7, r * 0.17),
            STAR_KIND => (r * 1.7, r * 1.7),
            0 => (r * 0.45, r * 0.45),
            _ => (r, r),
        };
        let (left, top) = (rx.ceil() as i32, ry.ceil() as i32);
        let runs = (left as usize * 2 + 2).div_ceil(CELL);
        let mut bytes = vec![0; (top as usize * 2 + 2) * runs * RUN];
        for (i, p) in bytes.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let (x, y) = ((i % (runs * CELL)) as f32, (i / (runs * CELL)) as f32);
            let v = shine(x + 0.5 - left as f32 - sx, y + 0.5 - top as f32 - sy);
            *p = [(v * (255.0 / BRIGHT)).clamp(0.0, 255.0) as u8; 3];
        }
        // Only the part that shines: what is empty around it would cost as much.
        let wide = runs * CELL;
        let lit = |x: usize, y: usize| bytes[(y * wide + x) * 3] > 1;
        let rows = bytes.len() / 3 / wide;
        let has_row = |y: &usize| (0..wide).any(|x| lit(x, *y));
        let has_column = |x: &usize| (0..rows).any(|y| lit(*x, y));
        let (y0, y1) = ((0..rows).find(has_row).unwrap_or(0), (0..rows).rfind(has_row).unwrap_or(0));
        let (x0, x1) = ((0..wide).find(has_column).unwrap_or(0), (0..wide).rfind(has_column).unwrap_or(0));
        let runs = (x1 + 1 - x0).div_ceil(CELL);
        let kept = (y0..=y1).flat_map(|y| (x0..x0 + runs * CELL).map(move |x| (x, y)));
        let kept = kept.flat_map(|(x, y)| [if x < wide { bytes[(y * wide + x) * 3] } else { 0 }; 3]).collect();
        Mark { left: left - x0 as i32, top: top - y0 as i32, runs, bytes: kept }
    }
}

impl Stamps {
    /// Pixels to one of the design; the marks are of that size.
    pub fn fit(&mut self, scale: f32) {
        if self.scale != scale {
            self.scale = scale;
            self.sizes = (0..=(LEAST * STEP.powi(SIZES as i32 - 1) * 4.0) as usize)
                .map(|i| ((i as f32 / 4.0 / LEAST).max(1.0).ln() / STEP.ln()).round().min(SIZES as f32 - 1.0) as u8)
                .collect();
            self.marks.clear();
            self.marks.resize_with(KINDS * SIZES * PARTS * PARTS, || None);
        }
    }

    pub fn press(&mut self, all: &[Stamp], out: &mut [u8], w: usize) {
        let h = (out.len() / 3 / w) as i32;
        let to_size = 4.0 / self.scale;
        let largest = self.sizes.len() - 1;
        // Until here each quarter of a pixel counts.
        let small = (26.0 / LEAST).ln() / STEP.ln() - self.scale.ln() / STEP.ln();
        let small = small.max(0.0) as usize;
        for s in all {
            let size = self.sizes[((s.r * to_size + 0.5) as usize).min(largest)] as usize;
            let parts = if size < small { PARTS } else { 2 };
            // Far to the left and above it is cut off all the same.
            let (x, y) = (s.x + 1024.0, s.y + 1024.0);
            let (ix, iy) = (x as i32, y as i32);
            let part = |v: f32, i: i32| (((v - i as f32) * parts as f32) as usize).min(parts - 1);
            let (px, py) = (part(x, ix), part(y, iy));
            let at = (((s.kind as usize * SIZES) + size) * PARTS + py) * PARTS + px;
            let mark = self.marks[at].get_or_insert_with(|| {
                let middle = |p: usize| (p as f32 + 0.5) / parts as f32;
                let r = LEAST * STEP.powi(size as i32) * self.scale;
                Mark::new(s.kind, r, (middle(px), middle(py)))
            });
            // The brightest part of a light is nearly white.
            let top = s.color[0].max(s.color[1]).max(s.color[2]) * 0.14;
            let c = s.color.map(|c| ((c * 0.88 + top) * BRIGHT * 256.0).min(65535.0) as u16);
            let color: [u16; RUN] = std::array::from_fn(|i| c[i % 3]);
            let (x, y) = (ix - 1024 - mark.left, iy - 1024 - mark.top);
            let long = mark.runs * RUN;
            let inside = x >= 0 && x as usize + mark.runs * CELL <= w;
            for (i, from) in mark.bytes.chunks_exact(long).enumerate() {
                let y = y + i as i32;
                if y < 0 || y >= h {
                    continue;
                }
                let row = &mut out[y as usize * w * 3..][..w * 3];
                if inside {
                    let to = row[x as usize * 3..][..long].as_chunks_mut::<RUN>().0;
                    for (to, m) in to.iter_mut().zip(from.as_chunks::<RUN>().0) {
                        for ((t, m), c) in to.iter_mut().zip(m).zip(&color) {
                            let v = ((u32::from(u16::from(*m) << 8) * u32::from(*c)) >> 16) as u16;
                            *t = t.saturating_add(v.min(255) as u8);
                        }
                    }
                } else {
                    for (i, m) in from.as_chunks::<3>().0.iter().enumerate() {
                        let x = x + i as i32;
                        if x >= 0 && (x as usize) < w {
                            for (t, c) in row[x as usize * 3..][..3].iter_mut().zip(c) {
                                let v = (u32::from(m[0]) * u32::from(c)) >> 8;
                                *t = t.saturating_add(v.min(255) as u8);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Something written, as a picture of how much of each pixel it covers.
pub struct Word {
    x: i32,
    y: i32,
    w: usize,
    mask: Vec<u8>,
    /// Where something is: the row, and from which column to which.
    runs: Vec<(u32, u32, u32)>,
    /// From its upper edge to its lower one.
    ink: [Rgb; 2],
    /// When it comes, in seconds.
    pub(crate) at: f32,
    /// A light runs over it as it comes, and then now and again.
    pub(crate) lit: bool,
}

impl Word {
    pub fn new((x, y): (i32, i32), w: usize, mask: Vec<u8>, ink: [Rgb; 2], at: f32, lit: bool) -> Word {
        let mut runs: Vec<(u32, u32, u32)> = vec![];
        for (y, row) in mask.chunks_exact(w.max(1)).enumerate() {
            let y = y as u32;
            for (x, _) in row.iter().enumerate().filter(|m| *m.1 > 0) {
                let x = x as u32;
                match runs.last_mut() {
                    Some(r) if r.0 == y && x <= r.2 + 4 => r.2 = x + 1,
                    _ => runs.push((y, x, x + 1)),
                }
            }
        }
        Word { x, y, w, mask, runs, ink, at, lit }
    }

    /// Left, top, right, bottom.
    pub fn bounds(&self) -> [f32; 4] {
        let h = self.mask.len() / self.w.max(1);
        [self.x as f32, self.y as f32, self.x as f32 + self.w as f32, self.y as f32 + h as f32]
    }

    /// `edge` is how far the light has come that leaves it lit, `sheen` where a faint one is, both 0 to 1 across it.
    pub(crate) fn paint(&self, out: &mut [u8], w: usize, alpha: f32, edge: Option<f32>, down: i32, sheen: f32) {
        let h = (out.len() / 3 / w) as i32;
        let (wide, high) = (self.w as f32, (self.mask.len() / self.w.max(1)) as f32);
        let whole = (alpha.clamp(0.0, 1.0) * 256.0) as u32;
        if whole == 0 {
            return;
        }
        // The light leans, so each row has it a little further to the side.
        let lean = |v: f32| (v - 0.5) * 0.06;
        let margin = (wide * 0.04) as usize + 2;
        let lit: Vec<(u32, u32)> = edge.map_or_else(Vec::new, |e| {
            (0..self.w + 2 * margin)
                .map(|i| {
                    let x = (i as f32 - margin as f32) / wide;
                    let k = 1.0 - sm(e - 0.16, e, x);
                    let front = fade((((x - e + 0.05) / 0.06).powi(2)).min(16.0));
                    (((k + front * 0.8).min(1.0) * 256.0) as u32, (front * 0.6 * 256.0) as u32)
                })
                .collect()
        });
        for &(row, from, to) in &self.runs {
            let y = self.y + row as i32 + down;
            if y < 0 || y >= h {
                continue;
            }
            let v = row as f32 / high;
            let c = blend(self.ink[0], self.ink[1], sm(0.25, 1.0, v)).map(|c| (c * 255.0) as u32);
            let shine = self.ink[1].map(|c| (c * 255.0) as u32);
            let (from, to) = (from as usize, to as usize);
            let left = (-self.x).max(from as i32) as usize;
            let right = (w as i32 - self.x).clamp(0, to as i32) as usize;
            if left >= right {
                continue;
            }
            let mask = &self.mask[row as usize * self.w..][left..right];
            let at = (y as usize * w + (self.x + left as i32) as usize) * 3;
            let to = out[at..][..mask.len() * 3].as_chunks_mut::<3>().0;
            if edge.is_none() {
                for (p, m) in to.iter_mut().zip(mask) {
                    let a = (u32::from(*m) * whole + 128) >> 8;
                    if a >= 255 {
                        *p = [c[0] as u8, c[1] as u8, c[2] as u8];
                    } else {
                        for (p, c) in p.iter_mut().zip(c) {
                            *p = ((u32::from(*p) * (255 - a) + c * a + 127) / 255) as u8;
                        }
                    }
                }
            } else {
                let side = (margin as f32 + lean(v) * wide) as usize + left;
                for ((p, m), (k, more)) in to.iter_mut().zip(mask).zip(&lit[side.min(lit.len())..]) {
                    let a = (u32::from(*m) * whole * k) >> 16;
                    for ((p, c), s) in p.iter_mut().zip(c).zip(shine) {
                        let v = (u32::from(*p) * (255 - a) + c * a + ((s * more * a) >> 8)) / 255;
                        *p = v.min(255) as u8;
                    }
                }
            }
            if sheen > -0.3 {
                let middle = (sheen - lean(v)) * wide;
                let reach = 0.2 * wide;
                let a = ((middle - reach).max(left as f32) as usize).max(left);
                let b = ((middle + reach).max(0.0) as usize).min(right);
                for x in a..b {
                    let k = fade((((x as f32 - middle) / (0.09 * wide)).powi(2)).min(16.0)) * 0.25;
                    let k = (k * f32::from(mask[x - left])) as u32;
                    for (p, s) in to[x - left].iter_mut().zip(shine) {
                        *p = (u32::from(*p) + ((s * k) >> 8)).min(255) as u8;
                    }
                }
            }
        }
    }
}

/// A square picture that stands among the lights.
pub struct Cover {
    side: usize,
    pixels: Vec<u32>,
    pub(crate) tiles: Vec<Rgb>,
}

/// Where a cover is on the screen: its corners, each with how near it is. The upper two come first.
#[derive(Clone, Copy)]
pub(crate) struct Quad {
    pub at: [[f32; 3]; 4],
    pub alpha: f32,
    /// How round its corners are: 1 makes it a disc.
    pub corner: f32,
    /// Still white with light.
    pub hot: f32,
}

impl Quad {
    pub fn shrunk(&self, k: f32, alpha: f32) -> Quad {
        let middle = [0, 1].map(|i| self.at.iter().map(|p| p[i]).sum::<f32>() / 4.0);
        let at = self.at.map(|p| [mix(middle[0], p[0], k), mix(middle[1], p[1], k), p[2]]);
        Quad { at, alpha, ..*self }
    }
}

impl Cover {
    /// Of three bytes for each pixel; best as large as it will show.
    pub fn new(side: usize, rgb: &[u8]) -> Cover {
        let from = rgb.as_chunks::<3>().0;
        let side = if from.len() < side * side { 0 } else { side };
        let pixels: Vec<u32> = from[..side * side]
            .iter()
            .map(|[r, g, b]| u32::from(*r) | u32::from(*g) << 8 | u32::from(*b) << 16)
            .collect();
        let tile = |i: usize| -> Rgb {
            let part = |i: usize| (i * side / TILES, ((i + 1) * side / TILES).max(i * side / TILES + 1).min(side));
            let ((x0, x1), (y0, y1)) = (part(i % TILES), part(i / TILES));
            let mut sum = [0.0; 3];
            for p in (y0..y1).flat_map(|y| &from[y * side + x0..y * side + x1]) {
                sum.iter_mut().zip(p).for_each(|(s, p)| *s += f32::from(*p));
            }
            sum.map(|s| s / 255.0 / ((x1 - x0) * (y1 - y0)).max(1) as f32)
        };
        let tiles = if side == 0 { vec![[0.5; 3]; TILES * TILES] } else { (0..TILES * TILES).map(tile).collect() };
        Cover { side, pixels, tiles }
    }

    /// The colour at a place given in 65536ths of its pixels.
    #[inline(always)]
    fn at(&self, u: u32, v: u32) -> u32 {
        let (x, y, fx, fy) = ((u >> 16) as usize, (v >> 16) as usize, (u >> 11) & 31, (v >> 11) & 31);
        let from = &self.pixels[y * self.side + x..];
        let (up, down) = (&from[..2], &from[self.side..self.side + 2]);
        // Three colours at once, each with room for its product with 32.
        let wide = |c: u32| u64::from(c & 0xff00ff) | u64::from(c & 0xff00) << 24;
        let left = wide(up[0]) * u64::from(32 - fy) + wide(down[0]) * u64::from(fy);
        let right = wide(up[1]) * u64::from(32 - fy) + wide(down[1]) * u64::from(fy);
        let left = left >> 5 & 0x00ff_00ff_00ff;
        let right = right >> 5 & 0x00ff_00ff_00ff;
        let c = (left * u64::from(32 - fx) + right * u64::from(fx)) >> 5;
        c as u32 & 0xff00ff | (c >> 24) as u32 & 0xff00
    }

    pub(crate) fn paint(&self, out: &mut [u8], w: usize, h: usize, q: &Quad) {
        if self.side < 2 || q.alpha <= 0.0 {
            return;
        }
        let [a, b, c, d] = q.at;
        let even = q.at.iter().all(|p| (p[2] - a[2]).abs() < 1e-5) && (b[1] - a[1]).abs() < 0.05;
        // It stands still and faces the front, as large as it is: its pixels are those of the screen.
        let same = even && (b[0] - a[0] - self.side as f32).abs() < 1.0;
        // What is even in space over how far away it is, is even on the screen.
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        if area.abs() < 1.0 || q.at.iter().flatten().any(|v| !v.is_finite()) {
            return;
        }
        let plane = |p: f32, right: f32, down: f32| {
            let dx = ((right - p) * (c[1] - a[1]) - (down - p) * (b[1] - a[1])) / area;
            let dy = ((down - p) * (b[0] - a[0]) - (right - p) * (c[0] - a[0])) / area;
            move |x: f32, y: f32| p + dx * (x - a[0]) + dy * (y - a[1])
        };
        let near = plane(a[2], b[2], c[2]);
        let (across, down) = (plane(0.0, b[2], 0.0), plane(0.0, 0.0, c[2]));
        let place = |x: f32, y: f32| {
            let n = 1.0 / near(x, y);
            (across(x, y) * n, down(x, y) * n)
        };
        // A pixel, where the whole is two wide.
        let fine = 2.0 / area.abs().sqrt();
        let flat = 1.0 - q.corner;
        let most = ((self.side - 1) * 65536 - 256) as f32;
        let whole = (q.alpha.min(1.0) * 256.0) as u32;
        let hot = (q.hot.clamp(0.0, 1.0) * 256.0) as u32;
        let put = |p: &mut [u8; 3], c: u32, a: u32| {
            for (i, (p, light)) in p.iter_mut().zip([255, 240, 214]).enumerate() {
                let c = (c >> (8 * i)) & 255;
                let c = (c * (256 - hot) + light * hot) >> 8;
                *p = ((u32::from(*p) * (256 - a) + c * a) >> 8) as u8;
            }
        };
        let ys = q.at.map(|p| p[1]);
        let first = ys.into_iter().fold(f32::MAX, f32::min).max(0.0) as usize;
        let end = (ys.into_iter().fold(0.0, f32::max).ceil() as usize).min(h);
        for y in first..end {
            let fy = y as f32 + 0.5;
            let (mut from, mut to) = (f32::MAX, f32::MIN);
            for (p, q) in [(a, b), (b, d), (d, c), (c, a)] {
                let level = fy.clamp(p[1].min(q[1]), p[1].max(q[1]));
                if (level - fy).abs() < 1.0 {
                    let u = if (q[1] - p[1]).abs() < 0.01 { 0.0 } else { (level - p[1]) / (q[1] - p[1]) };
                    let x = mix(p[0], q[0], u);
                    let other = if (q[1] - p[1]).abs() < 0.01 { q[0] } else { x };
                    (from, to) = (from.min(x).min(other), to.max(x).max(other));
                }
            }
            let (from, to) = (((from - 1.0).max(0.0) as usize).min(w), ((to + 2.0).max(0.0) as usize).min(w));
            if from >= to {
                continue;
            }
            let row = out[y * w * 3..][..w * 3].as_chunks_mut::<3>().0;
            // Outside of this the corners and edges are looked at closely.
            let vs = [from, to].map(|x| (place(x as f32, fy).1 * 2.0 - 1.0).abs());
            let v = vs[0].max(vs[1]);
            let half = if v > 1.0 - 2.0 * fine {
                -1.0
            } else {
                let c = (v - flat).max(0.0);
                flat + (q.corner * q.corner - c * c).max(0.0).sqrt() - 3.0 * fine
            };
            let close = |x: usize, row: &mut [[u8; 3]]| {
                let (u, v) = place(x as f32 + 0.5, fy);
                let (pu, pv) = ((u * 2.0 - 1.0).abs(), (v * 2.0 - 1.0).abs());
                if pu < half {
                    return false;
                }
                let (cu, cv) = (pu - flat, pv - flat);
                let far = (cu.max(0.0).powi(2) + cv.max(0.0).powi(2)).sqrt() + cu.max(cv).min(0.0) - q.corner;
                let a = (0.5 - far / fine).clamp(0.0, 1.0);
                if a > 0.0 {
                    let c = self.at((u * most).clamp(0.0, most) as u32, (v * most).clamp(0.0, most) as u32);
                    put(&mut row[x], c, (a * whole as f32) as u32);
                }
                true
            };
            let (mut from, mut to) = (from, to);
            if even {
                // Nothing of it is further out than this.
                let (middle, reach) = ((a[0] + b[0]) / 2.0, (half + 6.0 * fine) / fine + 1.0);
                if half > 0.0 {
                    (from, to) = (from.max((middle - reach).max(0.0) as usize), to.min((middle + reach) as usize + 1));
                }
            }
            while from < to && close(from, row) {
                from += 1;
            }
            while to > from && close(to - 1, row) {
                to -= 1;
            }
            if same && whole >= 256 && hot == 0 {
                let line = (y as i32 - a[1].round() as i32).clamp(0, self.side as i32 - 1) as usize;
                let start = (from as i32 - a[0].round() as i32).max(0) as usize;
                let line = &self.pixels[line * self.side..][..self.side];
                for (i, p) in row[from..to.max(from)].iter_mut().enumerate() {
                    let c = line[(start + i).min(self.side - 1)];
                    *p = [c as u8, (c >> 8) as u8, (c >> 16) as u8];
                }
                continue;
            }
            // True for every sixteenth pixel, and even between them.
            let (mut x, mut at) = (from, place(from as f32 + 0.5, fy));
            while x < to {
                let n = (to - x).min(16);
                let next = place((x + n) as f32 + 0.5, fy);
                let fixed = |v: f32| (v.clamp(0.0, 1.0) * most) as i32;
                let (u, v) = (fixed(at.0), fixed(at.1));
                let (du, dv) = ((fixed(next.0) - u) / n as i32, (fixed(next.1) - v) / n as i32);
                let (mut u, mut v) = (u, v);
                for p in &mut row[x..x + n] {
                    let c = self.at(u as u32, v as u32);
                    if whole >= 256 && hot == 0 {
                        *p = [c as u8, (c >> 8) as u8, (c >> 16) as u8];
                    } else {
                        put(p, c, whole);
                    }
                    (u, v) = (u + du, v + dv);
                }
                (x, at) = (x + n, next);
            }
        }
    }
}
