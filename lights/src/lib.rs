//! The moving pictures of the monthly recap: every play is a light, and the lights form one picture after the other
//! under an evening sky. A crate of its own, so that it alone is compiled for speed. It paints on the processor, so
//! what is large is soft and painted small: the sky and the glow at an eighth of the size, the lights as stamps.

mod forms;
mod paint;

pub use forms::Shape;
pub use paint::{Cover, Word};

use forms::{Form, Out, STAR_KIND};
use paint::{Sky, Stamps, mix, sm};

pub type Rgb = [f32; 3];

/// So many lights form each picture, however many plays there were.
pub(crate) const N: usize = 4608;
/// How far the camera stands from what it looks at.
const D: f32 = 3.2;
/// How large the picture of an artist and a cover are.
const ARTIST: f32 = 0.74;
const ALBUM: f32 = 0.88;
/// The last picture comes to rest, so that a recap left open costs nothing.
const RESTS: (f32, f32) = (40.0, 46.0);

/// Those of a card: what the lights form, the sky behind it, what is written, and for how long it shows.
pub struct Scene {
    pub shape: Shape,
    pub sky: [Rgb; 4],
    pub seconds: f32,
    pub words: Vec<Word>,
    /// Kept clear of lights, besides the words: left, top, right, bottom.
    pub clear: Vec<[f32; 4]>,
    pub cover: Option<Cover>,
    /// Nothing comes after it.
    pub last: bool,
}

/// One play, in the order they were heard.
#[derive(Clone, Copy, Debug)]
pub struct Play {
    /// How far through the month, and through its day: 0 to 1.
    pub month: f32,
    pub day: f32,
    /// Plays of one song have the same number.
    pub song: u32,
    pub color: Rgb,
}

/// What of a light never changes.
#[derive(Clone, Default)]
pub(crate) struct Light {
    pub play: Rgb,
    pub month: f32,
    pub day: f32,
    pub hour: usize,
    pub song: u32,
    /// Its place in the trail behind the play; 0 is the play itself.
    pub trail: u32,
    /// Chance, each 0 to 1.
    pub r: f32,
    pub q: f32,
    pub w: f32,
    /// A few are far brighter than the rest.
    pub rare: f32,
    pub mag: f32,
    pub big: f32,
    pub twinkle: f32,
    pub speed: f32,
    /// Its place among all, mixed; and among those of its hour.
    pub n: usize,
    pub of_hour: usize,
}

/// Where a light is, where it came from, and how it looks.
#[derive(Clone, Copy)]
struct Now {
    at: [f32; 3],
    speed: [f32; 3],
    from: [f32; 3],
    from_speed: [f32; 3],
    color: [f32; 4],
    from_color: [f32; 4],
    size: f32,
    kind: u8,
    /// On the screen in the last frame.
    seen: Option<(f32, f32)>,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Camera {
    pub d: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub up: f32,
    /// How much it looks at the followed light instead of the middle.
    pub follow: f32,
    /// Where on the screen the middle is.
    pub x: f32,
    pub y: f32,
    pub sway: f32,
}

struct Eye {
    yaw: (f32, f32),
    pitch: (f32, f32),
    d: f32,
    to: [f32; 3],
}

impl Eye {
    /// Right, up, and how far away.
    fn see(&self, p: [f32; 3]) -> [f32; 3] {
        let [x, y, z] = [0, 1, 2].map(|i| p[i] - self.to[i]);
        let (x, z) = (x * self.yaw.1 - z * self.yaw.0, x * self.yaw.0 + z * self.yaw.1);
        [x, y * self.pitch.1 - z * self.pitch.0, self.d - (y * self.pitch.0 + z * self.pitch.1)]
    }
}

pub struct Show {
    lights: Vec<Light>,
    now: Vec<Now>,
    per_hour: [usize; 24],
    size: (usize, usize),
    /// Pixels to one of the design.
    scale: f32,
    tall: bool,
    /// Seconds since it began, and since the card did.
    time: f32,
    t: f32,
    stage: usize,
    stage_began: f32,
    form: Option<Form>,
    camera: Camera,
    from_camera: Camera,
    star: usize,
    sky: Sky,
    stamps: Stamps,
    front: Vec<paint::Stamp>,
    /// The card before leaves.
    before: Option<(Vec<Word>, f32)>,
    before_cover: Option<(Cover, paint::Quad, f32)>,
    quad: Option<paint::Quad>,
}

pub(crate) struct Chance(u32);

impl Chance {
    pub fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0 as f32 / 4_294_967_296.0
    }
}

/// A sine that is close enough for the eye.
#[inline(always)]
pub(crate) fn sin(x: f32) -> f32 {
    let x = x * (1.0 / std::f32::consts::TAU);
    let x = x - (x + 0.5f32.copysign(x)) as i32 as f32;
    let y = x * (8.0 - 16.0 * x.abs());
    y * (0.775 + 0.225 * y.abs())
}
#[inline(always)]
pub(crate) fn cos(x: f32) -> f32 {
    sin(x + std::f32::consts::FRAC_PI_2)
}
/// e to the power of -x.
#[inline(always)]
pub(crate) fn fade(x: f32) -> f32 {
    let y = (1.0 - x * (1.0 / 16.0)).max(0.0);
    let y = y * y;
    let y = y * y;
    let y = y * y;
    y * y
}

fn inout(u: f32) -> f32 {
    if u < 0.5 { 16.0 * u.powi(5) } else { 1.0 - (2.0 - 2.0 * u).powi(5) / 2.0 }
}
fn soft(u: f32) -> f32 {
    u * u * u * (u * (u * 6.0 - 15.0) + 10.0)
}
fn out(u: f32) -> f32 {
    1.0 - (1.0 - u).powi(4)
}

/// The pixels of what is one unit large, in the middle of the picture.
fn unit((w, h): (usize, usize), tall: bool) -> f32 {
    let (w, h) = (w as f32, h as f32);
    if tall { (w * 0.4).min(h * 0.23) } else { (w * 0.25).min(h * 0.37) }
}

/// Whether the words stand over the picture, not beside it.
pub fn tall(size: (usize, usize), scale: f32) -> bool {
    size.0 < size.1 || (size.0 as f32) < 600.0 * scale
}

/// How many pixels wide the cover of a card shows.
pub fn cover_side(shape: &Shape, size: (usize, usize), scale: f32) -> usize {
    let half = if matches!(shape, Shape::Artist) { ARTIST * D / 3.3 } else { ALBUM };
    ((unit(size, tall(size, scale)) * half * 2.0).round() as usize).max(8)
}

impl Show {
    pub fn new(plays: &[Play]) -> Show {
        let mut chance = Chance(11);
        let count = plays.len().max(1);
        let mut lights = Vec::with_capacity(N);
        let mut last = (usize::MAX, 0);
        let mut rare = 0.0;
        for i in 0..N {
            let of = i * count / N;
            last = if last.0 == of { (of, last.1 + 1) } else { (of, 0) };
            let p = plays.get(of).copied().unwrap_or(Play { month: 0.5, day: 0.8, song: 0, color: [1.0, 0.7, 0.4] });
            let trail = last.1;
            if trail == 0 {
                rare = chance.next().powi(7);
            }
            let (r, q, w) = (chance.next(), chance.next(), chance.next());
            // What trails behind a play is a little earlier; with few plays much trails behind each.
            let late = if trail < 7 { trail as f32 * 3.4 } else { q * 26.0 } / 1440.0;
            let day = (p.day - late).max(0.0);
            let k = trail.min(9) as f32;
            lights.push(Light {
                play: p.color,
                month: p.month,
                day,
                hour: (p.day * 24.0) as usize % 24,
                song: p.song,
                trail,
                r,
                q,
                w,
                rare,
                mag: if trail > 0 { 0.8f32.powf(k) * 0.62 } else { 0.72 + rare * 1.9 },
                big: if trail > 0 { 0.95 - 0.05 * k } else { 1.05 + rare * 1.3 },
                twinkle: chance.next() * 40.0,
                speed: 0.7 + chance.next() * 2.6,
                n: 0,
                of_hour: 0,
            });
        }
        let mut order: Vec<usize> = (0..N).collect();
        order.sort_by(|a, b| lights[*a].r.total_cmp(&lights[*b].r));
        let mut per_hour = [0; 24];
        for (n, i) in order.into_iter().enumerate() {
            lights[i].n = n;
        }
        for l in &mut lights {
            l.of_hour = per_hour[l.hour];
            per_hour[l.hour] += 1;
        }
        // They come from far behind the horizon.
        let color = [1.0, 0.6, 0.4, 0.0];
        let at = [0.0, -0.5, -4.0];
        let still = [0.0; 3];
        let now = Now {
            at,
            speed: still,
            from: at,
            from_speed: still,
            color,
            from_color: color,
            size: 1.0,
            kind: 0,
            seen: None,
        };
        Show {
            lights,
            now: vec![now; N],
            per_hour,
            size: (0, 0),
            scale: 1.0,
            tall: false,
            time: 0.0,
            t: 0.0,
            stage: 0,
            stage_began: 0.0,
            form: None,
            camera: Camera { d: 2.2, x: 0.5, y: 0.72, ..Camera::default() },
            from_camera: Camera::default(),
            star: 0,
            sky: Sky::new(),
            stamps: Stamps::default(),
            front: vec![],
            before: None,
            before_cover: None,
            quad: None,
        }
    }

    /// Goes to a card. `old` is the one that shows.
    pub fn turn(&mut self, old: Option<&mut Scene>, to: &Scene) {
        if let Some(old) = old {
            if self.t > 0.2 {
                self.before = Some((std::mem::take(&mut old.words), self.time));
            }
            if let (Some(c), Some(q)) = (old.cover.take(), self.quad.take().filter(|q| q.alpha > 0.01)) {
                self.before_cover = Some((c, q, self.time));
            }
        }
        self.quad = None;
        self.t = 0.0;
        self.begin(to, 0);
    }

    fn begin(&mut self, s: &Scene, stage: usize) {
        self.stage = stage;
        self.stage_began = self.t;
        let form = Form::of(&s.shape, stage, &self.per_hour, s.cover.as_ref());
        if stage == 0 {
            self.star = form.star(&self.lights).unwrap_or(self.star);
        }
        if form.rebase {
            // The same view, told from a camera that stands in front of the picture.
            let eye = self.eye();
            for n in &mut self.now {
                let [x, y, z] = eye.see(n.at);
                (n.at, n.speed) = ([x, y, D - z], [0.0; 3]);
            }
            self.camera = Camera { d: D, x: self.camera.x, y: self.camera.y, ..Camera::default() };
        }
        for n in &mut self.now {
            (n.from, n.from_speed, n.from_color) = (n.at, n.speed, n.color);
        }
        self.from_camera = self.camera;
        self.form = Some(form);
    }

    fn eye(&self) -> Eye {
        let c = &self.camera;
        let yaw = c.yaw + c.sway * sin(self.time * 0.55) * 0.24;
        let pitch = c.pitch + c.sway * cos(self.time * 0.43) * 0.08;
        let s = self.now[self.star].at;
        Eye {
            yaw: yaw.sin_cos(),
            pitch: pitch.sin_cos(),
            d: c.d,
            to: [s[0] * c.follow, mix(c.up, s[1], c.follow), s[2] * c.follow],
        }
    }

    /// 0 to 1 through the card.
    pub fn way(&self, s: &Scene) -> f32 {
        (self.t / s.seconds).min(1.0)
    }

    /// Whether nothing moves any more.
    pub fn rests(&self, s: &Scene) -> bool {
        // The very end of slowing down would take minutes.
        s.last && self.t >= RESTS.1 - 1.0
    }

    /// Paints the next frame, `dt` seconds after the last, into three bytes for each pixel.
    pub fn frame(&mut self, s: &Scene, dt: f32, size: (usize, usize), scale: f32, out: &mut [u8]) {
        let dt = if s.last { dt * (1.0 - sm(RESTS.0, RESTS.1, self.t)).max(0.02) } else { dt };
        self.step(s, dt, size, scale);
        self.paint(s, out, false);
    }

    /// Paints how the card looks once all is in its place.
    pub fn still(&mut self, s: &Scene, size: (usize, usize), scale: f32, out: &mut [u8]) {
        let last = Form::stages(&s.shape) - 1;
        (self.before, self.before_cover) = (None, None);
        self.time = 7.0;
        self.t = 12.0;
        self.begin(s, last);
        // Long since there.
        self.stage_began = -60.0;
        if let Some(f) = &mut self.form {
            f.rebase = false;
        }
        self.camera.follow = 0.0;
        self.sky.settle(s, size);
        self.step(s, 0.0, size, scale);
        self.now.iter_mut().for_each(|n| n.seen = None);
        self.paint(s, out, true);
    }

    fn step(&mut self, s: &Scene, dt: f32, size: (usize, usize), scale: f32) {
        self.size = size;
        self.scale = scale;
        self.tall = tall(size, scale);
        self.time += dt;
        self.t += dt;
        while let Some(at) = Form::begins(&s.shape, self.stage + 1)
            && self.t >= at
        {
            self.begin(s, self.stage + 1);
        }
        let Some(form) = self.form.take() else { return };
        let (t, time) = (self.t, self.time);
        let since = t - self.stage_began;
        let whole = (since / form.seconds).clamp(0.0, 1.0);
        let ease: fn(f32) -> f32 = match (form.keep, form.quick) {
            (true, _) => |u| u.powf(2.6),
            (_, true) => out,
            _ => inout,
        };
        let cu = ease(if form.keep || form.rebase || form.quick {
            whole
        } else {
            (since / form.seconds / 1.08).clamp(0.0, 1.0)
        });
        // What moved goes on moving, for a moment.
        let go = (1.0 - (-since * 4.0).exp()) / 4.0;
        {
            let (f, to) = (self.from_camera, form.camera(self.tall));
            let turn = if form.keep { soft((since / form.seconds / 0.72).min(1.0)) } else { cu };
            let sway = if form.rebase { soft(((since - 0.9) / 2.6).clamp(0.0, 1.0)) } else { turn };
            self.camera = Camera {
                d: mix(f.d.max(0.05).ln(), to.d.ln(), cu).exp(),
                pitch: mix(f.pitch, to.pitch, if form.keep { cu } else { turn }),
                yaw: mix(f.yaw, to.yaw, turn),
                up: mix(f.up, to.up, turn),
                follow: mix(f.follow, to.follow, turn),
                x: mix(f.x, to.x, turn),
                y: mix(f.y, to.y, turn),
                sway: mix(f.sway, to.sway, sway),
            };
            // A cover turns in, and then stands still.
            match s.shape {
                Shape::Album => self.camera.sway *= 1.0 - sm(3.6, 5.8, t),
                Shape::Song { .. } | Shape::Again { .. } => self.camera.sway *= 1.0 - sm(5.6, 7.8, t),
                _ => {}
            }
        }
        let wave = time * 0.62 % 2.6;
        let grown = 1.0 - (-dt * 6.0).exp();
        let mut o = Out::default();
        for (i, (l, n)) in self.lights.iter().zip(&mut self.now).enumerate() {
            let star = i == self.star;
            form.place(l, star, time, t, &mut o);
            if !form.keep {
                // A ring of light goes out from the middle, through all that they form.
                let far = o.at[0] * o.at[0] + o.at[1] * o.at[1] + o.at[2] * o.at[2];
                if far > (wave - 0.3).max(0.0).powi(2) && far < (wave + 0.3).powi(2) {
                    let d = far.sqrt() - wave;
                    let w = fade(d * d * 70.0);
                    o.bright *= 1.0 + w * 0.9;
                    o.at = o.at.map(|v| v * (1.0 + w * 0.022));
                }
            }
            let u = if form.keep {
                1.0
            } else if form.rebase && star {
                soft((since / 1.5).min(1.0))
            } else if whole >= 1.0 {
                1.0
            } else {
                ease(((whole - form.order.of(l) * form.spread) / (1.0 - form.spread)).clamp(0.0, 1.0))
            };
            let was = n.at;
            if u >= 1.0 {
                n.at = o.at;
                n.color = [o.color[0], o.color[1], o.color[2], o.bright];
            } else {
                let (arc, a) = (sin(std::f32::consts::PI * u) * form.arc, l.w * std::f32::consts::TAU + u * 2.0);
                let off = [arc * cos(a) * (0.3 + l.q), arc * sin(a) * (0.3 + l.q) * 0.8, arc * (l.r - 0.3) * 2.0];
                n.at = std::array::from_fn(|k| mix(n.from[k] + n.from_speed[k] * go, o.at[k], u) + off[k]);
                let v = sm(0.0, 1.0, u);
                let dip = if form.rebase && !star { 1.0 - sin(std::f32::consts::PI * v) * 0.93 } else { 1.0 };
                n.color = std::array::from_fn(|k| mix(n.from_color[k], if k < 3 { o.color[k] } else { o.bright }, v));
                n.color[3] *= dip;
            }
            if dt > 0.0 {
                n.speed = std::array::from_fn(|k| ((n.at[k] - was[k]) / dt).clamp(-6.0, 6.0));
                n.size += (o.size - n.size) * grown;
            } else {
                n.size = o.size;
            }
            if u > 0.5 {
                n.kind = o.kind;
            }
        }
        self.form = Some(form);
        self.sky.go(s, dt, size, t);
    }

    fn paint(&mut self, s: &Scene, out: &mut [u8], still: bool) {
        let (w, h) = self.size;
        if w < 16 || h < 16 || out.len() < w * h * 3 {
            return;
        }
        let out = &mut out[..w * h * 3];
        let eye = self.eye();
        let (fw, fh, k) = (w as f32, h as f32, self.scale);
        let unit = unit(self.size, self.tall);
        let (cx, cy, lens) = (self.camera.x * fw, self.camera.y * fh, unit * D);
        let t = self.t;
        let form = self.form.as_ref();
        let (keep, rebase) = form.map_or((false, false), |f| (f.keep, f.rebase));
        let since = t - self.stage_began;
        let dives = matches!(s.shape, Shape::Song { .. }) && !still;
        // The picture stands in the middle; what is nearer passes before it.
        let middle = self.camera.d - if matches!(s.shape, Shape::Album) { 0.75 } else { 0.0 };
        // In a small picture as many lights lie closer together.
        let dim = if self.tall { 0.5 } else { (unit / k / 240.0).min(1.0) };
        let base = if self.tall { 6.6 } else { 9.0 } * k * (unit / k / 300.0).max(0.8);

        self.stamps.fit(k);
        self.front.clear();
        let mut back = std::mem::take(&mut self.stamps.list);
        back.clear();
        self.sky.dark();
        for (i, n) in self.now.iter_mut().enumerate() {
            let [x, y, z] = eye.see(n.at);
            let mut b = n.color[3] * dim;
            if z < 0.06 || b < 0.012 {
                n.seen = None;
                continue;
            }
            let (x, y) = (cx + x * lens / z, cy - y * lens / z);
            let near = D / z;
            // To the power of 0.875, for what is close is out of focus rather than huge.
            let mut r = base * n.size * near / near.sqrt().sqrt().sqrt();
            let star = i == self.star;
            if !star {
                let g = r / (24.0 * k);
                if g > 1.0 {
                    b /= g * g.sqrt().sqrt();
                }
                r = r.min(46.0 * k);
                if z < 0.35 {
                    b *= z / 0.35;
                }
            } else if dives {
                // The light that the camera goes into.
                let g = if keep {
                    sm(0.0, 0.5, since)
                } else if rebase {
                    1.0 - sm(0.1, 0.7, since)
                } else {
                    0.0
                };
                b = mix(b, 1.7, g);
                let wide = (r * (1.0 + 0.25 * g)).min(420.0 * k);
                self.sky.shine((x, y), wide * 1.5, [n.color[0], n.color[1], n.color[2]].map(|c| c * b * g));
                r = wide.min(46.0 * k);
            }
            let last = n.seen;
            if x < -r || y < -r || x > fw + r || y > fh + r {
                n.seen = None;
                continue;
            }
            n.seen = Some((x, y));
            if !star {
                b *= self.sky.quiet(x, y);
            }
            if b < 0.01 {
                continue;
            }
            let color = [n.color[0] * b, n.color[1] * b, n.color[2] * b];
            self.sky.glow(x, y, r, color);
            let kind = if n.kind == 0 && !star { paint::disc((r / k - 22.0) / 26.0) } else { n.kind };
            let to = if z < middle { &mut self.front } else { &mut back };
            let (dx, dy) = last.map_or((0.0, 0.0), |l| (x - l.0, y - l.1));
            let far = (dx * dx + dy * dy).sqrt() / k;
            // What is fast leaves a streak.
            let n = if still || far < 2.5 || r > 24.0 * k {
                1
            } else if far < 14.0 {
                2
            } else {
                3
            };
            let g = if n == 1 { 1.0 } else { 1.0 / (n as f32).sqrt().sqrt().powi(3) };
            for m in 0..n {
                let way = if n == 1 { 0.0 } else { (m as f32 + 0.5) / n as f32 - 1.0 };
                let kind = if n > 1 && kind == STAR_KIND { 0 } else { kind };
                to.push(paint::Stamp { x: x + dx * way, y: y + dy * way, r, kind, color: color.map(|c| c * g) });
            }
        }
        self.sky.dust(self.time, self.camera.x, k, self.tall, &mut back);
        let horizon = cy - lens * self.camera.pitch.clamp(-1.0, 1.0).tan();
        self.sky.paint(self.time, (cx, cy), unit, horizon, w, out);

        self.stamps.press(&back, out, w);
        self.stamps.list = back;
        if let Some((words, at)) = &self.before {
            let a = 1.0 - sm(0.0, 0.35, self.time - at);
            for word in words {
                word.paint(out, w, a, None, (-(1.0 - a) * 30.0 * k) as i32, 0.0);
            }
            if a <= 0.0 {
                self.before = None;
            }
        }
        for word in &s.words {
            let since = if still { 60.0 } else { t - word.at };
            if since <= 0.0 {
                continue;
            }
            if word.lit {
                let u = (since / 1.5).min(1.0);
                let edge = mix(-0.12, 1.25, 1.0 - (1.0 - u).powf(2.2));
                let sheen = if still { -1.0 } else { t * 0.09 % 1.0 * 2.6 - 0.6 };
                word.paint(out, w, 1.0, (u < 1.0).then_some(edge), ((1.0 - self::out(u)) * 26.0 * k) as i32, sheen);
            } else {
                word.paint(out, w, self::out((since / 0.8).min(1.0)), None, 0, -1.0);
            }
        }
        let quad = |size: f32, alpha: f32, corner: f32, hot: f32, flat: bool| {
            let at = [(-1.0, 1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(x, y)| {
                let [x, y, z] = if flat { [x * size, y * size, eye.d] } else { eye.see([x * size, y * size, 0.0]) };
                [cx + x * lens / z, cy - y * lens / z, 1.0 / z]
            });
            paint::Quad { at, alpha, corner, hot }
        };
        if let Some((cover, q, at)) = &self.before_cover {
            let a = 1.0 - sm(0.0, 0.5, self.time - at);
            cover.paint(out, w, h, &q.shrunk(mix(0.8, 1.0, a), q.alpha * a));
            if a <= 0.0 {
                self.before_cover = None;
            }
        }
        if let Some(c) = &s.cover {
            let t = if still { 90.0 } else { t };
            let q = match s.shape {
                Shape::Album => quad(ALBUM, sm(1.5, 3.3, t), 0.05, 0.0, false),
                Shape::Song { .. } => {
                    let t = t - 3.5;
                    let size = ALBUM * mix(0.13, 1.0, soft((t / 1.25).clamp(0.0, 1.0)));
                    let a = if t < 0.0 { 0.0 } else { sm(-0.03, 0.05, t) };
                    quad(size, a, mix(1.0, 0.06, sm(0.25, 1.3, t)), 1.0 - sm(0.3, 1.3, t), false)
                }
                Shape::Again { .. } => quad(ALBUM, sm(0.6, 1.4, t), 0.06, 1.0 - sm(0.7, 1.8, t), false),
                _ => {
                    let size = ARTIST * mix(0.5, 1.0, self::out(((t - 0.7) / 1.4).clamp(0.0, 1.0)));
                    quad(size, sm(0.7, 1.3, t), 1.0, 1.0 - sm(0.8, 2.0, t), true)
                }
            };
            if q.alpha > 0.0 {
                c.paint(out, w, h, &q);
            }
            self.quad = Some(q);
        }
        self.stamps.press(&self.front, out, w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plays(n: usize) -> Vec<Play> {
        let play = |i: usize| Play {
            month: i as f32 / n as f32,
            day: (i * 7 % 24) as f32 / 24.0,
            song: i as u32 % 5,
            color: [1.0, 0.6, 0.3],
        };
        (0..n).map(play).collect()
    }

    fn scene(shape: Shape) -> Scene {
        let cover = Some(Cover::new(8, &[90; 192]));
        let sky = [[0.1, 0.05, 0.2], [0.3, 0.1, 0.4], [0.8, 0.2, 0.3], [1.0, 0.6, 0.3]];
        Scene { shape, sky, seconds: 9.0, words: vec![], clear: vec![], cover, last: false }
    }

    fn all() -> Vec<Shape> {
        vec![
            Shape::Sunset,
            Shape::Time { digits: vec![[0.0, 0.0], [0.3, 0.2]] },
            Shape::Genres(vec![([1.0, 0.5, 0.2], 0.6), ([0.2, 0.5, 1.0], 0.4)]),
            Shape::Artist,
            Shape::Album,
            Shape::Song { song: 1, plays: 3 },
            Shape::Again { plays: 40 },
            Shape::Days { song: 2 },
            Shape::Night,
            Shape::Month,
        ]
    }

    /// Every picture, all the way through and into the next one, with hardly a play and with very many, in windows as
    /// small as they get.
    #[test]
    fn every_picture_can_be_painted_at_any_size() {
        for (count, size) in [(1, (320, 200)), (9000, (97, 311)), (200, (3, 3)), (0, (640, 90))] {
            let mut show = Show::new(&plays(count));
            let mut out = vec![0; size.0 * size.1 * 3];
            let mut old: Option<Scene> = None;
            for shape in all() {
                let s = scene(shape);
                show.turn(old.as_mut(), &s);
                for _ in 0..70 {
                    show.frame(&s, 0.1, size, 1.0, &mut out);
                }
                old = Some(s);
            }
        }
    }

    #[test]
    fn lights_shine_and_the_last_picture_comes_to_rest() {
        let mut show = Show::new(&plays(300));
        let mut s = scene(Shape::Month);
        s.last = true;
        let mut out = vec![0; 600 * 400 * 3];
        show.still(&s, (600, 400), 1.0, &mut out);
        assert!(out.iter().filter(|v| **v > 200).count() > 500);
        show.turn(None, &s);
        for _ in 0..900 {
            show.frame(&s, 0.1, (600, 400), 1.0, &mut out);
        }
        assert!(show.rests(&s), "{}", show.t);
    }

    #[test]
    fn the_quick_sine_is_near_the_true_one() {
        for i in -900..900 {
            let x = i as f32 * 0.037;
            assert!((sin(x) - x.sin()).abs() < 0.002, "{x}");
            assert!((fade(x.abs()) - (-x.abs()).exp()).abs() < 0.02, "{x}");
        }
    }
}
