//! Scenes that change with the song. `assets/scenes/record.py` records each from its drawing: shapes, and
//! at which of 240 steps what of them changes. Here they are painted at the window's size, in tiles, and
//! of these again only the ones in which something changed.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

use serde::{Deserialize, Deserializer, de::Error as _};
use slint::{Image, Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Point, RadialGradient, Rect, Shader, SpreadMode, Stroke, StrokeDash, Transform,
};

use crate::theme::Rgba;

/// Into so many steps a recording divides the song.
pub const STEPS: u16 = 240;
const TILE: u32 = 256;
/// The picture's part of a scene lies at its right end: 670 x 604 of 1200, which `column` pixels show.
const WIDE: f32 = 1200.0;
const PART: f32 = 670.0;
const HIGH: f32 = 604.0;
/// As wide as the progress lines and the player's ornament are drawn.
const BAR: f32 = 440.0;
const PANEL: f32 = 2600.0;

/// What stays, or what changes at some steps.
#[derive(Deserialize)]
#[serde(untagged)]
enum Track<T> {
    Keyed { t: Vec<u16>, v: Vec<Option<T>> },
    Always(T),
}

impl<T> Track<T> {
    fn at(&self, step: u16) -> Option<&T> {
        match self {
            Track::Always(v) => Some(v),
            Track::Keyed { t, v } => v.get(t.partition_point(|s| *s <= step).checked_sub(1)?)?.as_ref(),
        }
    }
}

fn at<T>(track: &Option<Track<T>>, step: u16) -> Option<&T> {
    track.as_ref()?.at(step)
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

/// `None` where there is nothing to see.
struct Outline(Option<Path>);

impl<'de> Deserialize<'de> for Outline {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use svgtypes::SimplePathSegment::*;
        let mut p = PathBuilder::new();
        for s in svgtypes::SimplifyingPathParser::from(String::deserialize(d)?.as_str()) {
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

#[derive(Deserialize, Hash)]
#[serde(untagged)]
enum Ink {
    /// By its number.
    Gradient(usize),
    Flat(#[serde(deserialize_with = "flat")] Rgba),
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
    scene: Node,
    bar: Node,
    panel: Option<Node>,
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

/// What a shape looked like and where, to find out what changed.
pub type Mark = (u64, Bounds);

enum Op<'a> {
    Enter { clip: Option<(&'a [Node], Transform)>, opacity: f32 },
    Leave,
    Draw { node: &'a Node, path: &'a Path, m: Transform, opacity: f32, bounds: Bounds },
}

/// A scene at one step, laid out for one view.
struct Frame<'a> {
    scene: &'a Scene,
    step: u16,
    ops: Vec<Op<'a>>,
    marks: Vec<Mark>,
}

fn row(m: Option<&[f32; 6]>) -> Transform {
    m.map_or(Transform::identity(), |m| Transform::from_row(m[0], m[1], m[2], m[3], m[4], m[5]))
}

impl<'a> Frame<'a> {
    fn new(scene: &'a Scene, root: &'a Node, step: u16, view: Transform) -> Self {
        let mut f = Frame { scene, step, ops: vec![], marks: vec![] };
        f.walk(root, view, 0, true);
        f
    }

    fn walk(&mut self, n: &'a Node, m: Transform, above: u64, shown: bool) {
        let step = self.step;
        let shown = shown && at(&n.hide, step).is_none();
        if !shown {
            // Every shape has its mark, so that the marks of two steps lie side by side.
            if n.k.is_empty() {
                self.marks.push((0, NOWHERE));
            }
            return n.k.iter().for_each(|k| self.walk(k, m, above, false));
        }
        let m = m.pre_concat(row(at(&n.m, step)));
        let opacity = at(&n.o, step).copied().unwrap_or(1.0);
        let clip = at(&n.c, step).and_then(|c| self.scene.clips.get(*c));
        let mut h = DefaultHasher::new();
        let floats = |h: &mut DefaultHasher, f: &[f32]| f.iter().for_each(|f| f.to_bits().hash(h));
        above.hash(&mut h);
        floats(&mut h, &[m.sx, m.ky, m.kx, m.sy, m.tx, m.ty, opacity]);
        for c in clip.into_iter().flatten() {
            at(&c.d, step).map(std::ptr::from_ref).hash(&mut h);
            floats(&mut h, at(&c.m, step).map_or(&[], |m| m));
        }
        let (fill, stroke) = (at(&n.f, step), at(&n.s, step));
        // Two paints over each other fade as one.
        let layer = clip.is_some() || opacity < 1.0 && (!n.k.is_empty() || fill.is_some() && stroke.is_some());
        if layer {
            self.ops.push(Op::Enter { clip: clip.map(|c| (c.as_slice(), m)), opacity });
        }
        if n.k.is_empty() {
            let outline = at(&n.d, step);
            let path = outline.and_then(|o| o.0.as_ref()).filter(|_| opacity > 0.0);
            let bounds = path.and_then(|p| p.bounds().transform(m)).map_or(NOWHERE, |b| {
                let w = at(&n.w, step).map_or(0.0, |w| w * m.get_scale().0.max(m.get_scale().1));
                // A mitre reaches out further than half the line.
                let more = 1.0 + w * if at(&n.join, step).is_none() && stroke.is_some() { 2.0 } else { 0.71 };
                [b.left() - more, b.top() - more, b.right() + more, b.bottom() + more]
            });
            outline.map(std::ptr::from_ref).hash(&mut h);
            (fill, stroke, at(&n.e, step)).hash(&mut h);
            floats(&mut h, &[at(&n.w, step), at(&n.off, step)].map(|f| f.copied().unwrap_or(0.0)));
            floats(&mut h, at(&n.dash, step).map_or(&[], |d| d));
            self.marks.push((h.finish(), bounds));
            if let Some(path) = path {
                self.ops.push(Op::Draw { node: n, path, m, opacity: if layer { 1.0 } else { opacity }, bounds });
            }
        } else {
            let here = h.finish();
            n.k.iter().for_each(|k| self.walk(k, m, here, true));
        }
        if layer {
            self.ops.push(Op::Leave);
        }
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
                let m = row(Some(&g.m));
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
        for s in shapes.iter().filter(|s| at(&s.hide, self.step).is_none()) {
            if let Some(p) = at(&s.d, self.step).and_then(|o| o.0.as_ref()) {
                mask.fill_path(p, self.rule(s), true, m.pre_concat(row(at(&s.m, self.step))));
            }
        }
        Some(mask)
    }

    fn rule(&self, n: &Node) -> FillRule {
        if at(&n.e, self.step).is_some() { FillRule::EvenOdd } else { FillRule::Winding }
    }

    /// Paints over `base` what of the frame lies there; `base` has its upper left corner at `x`, `y`.
    fn draw(&self, base: Pixmap, x: f32, y: f32) -> Option<Pixmap> {
        let (w, h) = (base.width(), base.height());
        let here = [x, y, x + w as f32, y + h as f32];
        let step = self.step;
        // The picture, and what will be laid over it as one; each with its clip.
        let mut layers = vec![(base, 1.0)];
        let mut clips: Vec<Option<Mask>> = vec![None];
        for (i, op) in self.ops.iter().enumerate() {
            match op {
                Op::Enter { clip, opacity } => {
                    let mut mask = match clip {
                        Some((shapes, m)) if self.seen(i, &here) => {
                            Some(self.mask(shapes, m.post_translate(-x, -y), (w, h))?)
                        }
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
                    let size = if *opacity < 1.0 && self.seen(i, &here) { (w, h) } else { (1, 1) };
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
                    let to = Self::top(&mut layers, w)?;
                    if let Some(p) = at(&n.f, step).and_then(|f| self.paint(f, *opacity)) {
                        to.fill_path(path, &p, self.rule(n), m, clip);
                    }
                    if let Some(p) = at(&n.s, step).and_then(|s| self.paint(s, *opacity)) {
                        let named = |t| at(t, step).map_or("", |s: &String| s);
                        let dash = at(&n.dash, step);
                        let stroke = Stroke {
                            width: at(&n.w, step).copied().unwrap_or(1.0),
                            line_cap: match named(&n.cap) {
                                "round" => LineCap::Round,
                                "square" => LineCap::Square,
                                _ => LineCap::Butt,
                            },
                            line_join: match named(&n.join) {
                                "round" => LineJoin::Round,
                                "bevel" => LineJoin::Bevel,
                                _ => LineJoin::Miter,
                            },
                            dash: dash
                                .and_then(|d| StrokeDash::new(d.clone(), at(&n.off, step).copied().unwrap_or(0.0))),
                            ..Stroke::default()
                        };
                        to.stroke_path(path, &p, &stroke, m, clip);
                    }
                }
                Op::Draw { .. } => {}
            }
        }
        layers.pop().map(|l| l.0)
    }

    /// The layer that takes the paint: the last that is a real one.
    fn top(layers: &mut [(Pixmap, f32)], w: u32) -> Option<&mut Pixmap> {
        let real = layers.iter().enumerate().rposition(|(i, l)| i == 0 || l.1 < 1.0 && l.0.width() == w)?;
        Some(&mut layers[real].0)
    }

    /// Whether something of the group that begins at `from` lies here.
    fn seen(&self, from: usize, here: &Bounds) -> bool {
        let mut deep = 0;
        for op in &self.ops[from..] {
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

/// A tile by its number, painted.
pub type Painted = (usize, SharedPixelBuffer<Rgb8Pixel>);

impl Scene {
    pub fn load(name: &str) -> Option<Scene> {
        macro_rules! scenes {
            ($($name:literal)*) => {
                match name {
                    $($name => include_bytes!(concat!("../../assets/scenes/", $name, ".scene")).as_slice(),)*
                    _ => return None,
                }
            };
        }
        let file = scenes!("batik" "papercut" "blueprint" "atlas" "terrarium");
        serde_json::from_reader(std::io::BufReader::new(flate2::read::ZlibDecoder::new(file)))
            .inspect_err(|e| crate::log::line(&format!("scene {name}: {e}")))
            .ok()
    }

    /// Paints the tiles that differ from `before`, or all; and says how everything looks now.
    pub fn paint(&self, view: &View, step: u16, ground: Rgba, before: Option<&[Mark]>) -> (Vec<Painted>, Vec<Mark>) {
        let frame = Frame::new(self, &self.scene, step, view.transform());
        let changed: Option<Vec<Bounds>> = before.map(|b| {
            let pairs = b.iter().zip(&frame.marks).filter(|(a, b)| a.0 != b.0);
            pairs.flat_map(|(a, b)| [a.1, b.1]).collect()
        });
        let mut tiles: Vec<_> = view.tiles().into_iter().enumerate().collect();
        if let Some(c) = changed {
            tiles.retain(|(_, (x, y, w, h))| {
                let here = [*x as f32, *y as f32, (x + w) as f32, (y + h) as f32];
                c.iter().any(|c| meet(c, &here))
            });
        }
        let one = |&(i, (x, y, w, h)): &(usize, (u32, u32, u32, u32))| -> Option<Painted> {
            let mut base = Pixmap::new(w, h)?;
            base.fill(Color::from_rgba8(ground[0], ground[1], ground[2], 255));
            let done = frame.draw(base, x as f32, y as f32)?;
            let mut out = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
            for (to, p) in out.make_mut_slice().iter_mut().zip(done.pixels()) {
                *to = Rgb8Pixel { r: p.red(), g: p.green(), b: p.blue() };
            }
            Some((i, out))
        };
        // A new window is painted by a few threads; a step has few tiles.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2)).min(4);
        let share = tiles.len().div_ceil(threads).max(4);
        let painted = std::thread::scope(|s| {
            let all: Vec<_> =
                tiles.chunks(share).map(|c| s.spawn(|| c.iter().filter_map(one).collect::<Vec<_>>())).collect();
            all.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
        });
        (painted, frame.marks)
    }

    fn image(&self, root: &Node, step: u16, (w, h): (u32, u32), parts: &[(Transform, u32, u32)]) -> Option<Pixmap> {
        let mut all = Pixmap::new(w, h)?;
        for (m, from, to) in parts.iter().filter(|p| p.2 > p.1) {
            let part = Frame::new(self, root, step, *m).draw(Pixmap::new(to - from, h)?, *from as f32, 0.0)?;
            all.draw_pixmap(*from as i32, 0, part.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        Some(all)
    }

    /// The progress line for a song that is `at` far, over `width` pixels. It lies 10 of its units further
    /// to the left and is 460 x 34 of them large, with its middle at 20.
    pub fn bar(&self, at: f32, width: f32) -> Image {
        let k = width / BAR;
        let size = ((460.0 * k).ceil() as u32, (34.0 * k).ceil() as u32);
        let m = Transform::from_row(k, 0.0, 0.0, k, 10.0 * k, 20.0 * k);
        to_image(self.image(&self.bar, step_of(at), size, &[(m, 0, size.0)]))
    }

    /// The ornament of the player: its left half from the left end of the drawing, the other from the right.
    pub fn panel(&self, width: u32, height: u32, radius: f32, scale: f32) -> Image {
        let Some(panel) = &self.panel else { return Image::default() };
        let k = Transform::from_scale(scale, scale);
        let right = k.post_translate(width as f32 - PANEL * scale, 0.0);
        let image = self.image(panel, 0, (width, height), &[(k, 0, width / 2), (right, width / 2, width)]);
        to_image(image.and_then(|mut i| {
            let mut mask = Mask::new(width, height)?;
            mask.fill_path(
                &round(width as f32, height as f32, radius)?,
                FillRule::Winding,
                true,
                Transform::identity(),
            );
            i.apply_mask(&mask);
            Some(i)
        }))
    }
}

pub fn step_of(at: f32) -> u16 {
    (at.clamp(0.0, 1.0) * STEPS as f32).round() as u16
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

fn to_image(p: Option<Pixmap>) -> Image {
    p.map_or_else(Image::default, |p| {
        Image::from_rgba8_premultiplied(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
            p.data(),
            p.width(),
            p.height(),
        ))
    })
}

/// What of a scene the window shows.
pub struct Shown {
    pub scene: Arc<Scene>,
    pub view: View,
    pub step: u16,
    pub marks: Vec<Mark>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    const VIEW: View = View { width: 900, height: 640, column: 390.0, above: 520.0, scale: 1.0 };

    #[test]
    fn what_changed_is_all_that_needs_paint() {
        for name in theme::DRAWN {
            let s = Scene::load(name).unwrap();
            fn all(s: &Scene, step: u16, before: Option<&[Mark]>) -> (Vec<Painted>, Vec<Mark>) {
                s.paint(&VIEW, step, [9, 9, 9, 255], before)
            }
            let (mut now, mut marks) = all(&s, 0, None);
            let mut few = 0;
            for step in [1, 2, 3, 80, 81, 150, 239, 240, 30] {
                let (some, m) = all(&s, step, Some(&marks));
                few += usize::from(some.len() < now.len());
                marks = m;
                some.into_iter().for_each(|(i, p)| now[i].1 = p);
                for ((i, a), (_, b)) in now.iter().zip(all(&s, step, None).0) {
                    assert!(a.as_bytes() == b.as_bytes(), "{name}: tile {i} at step {step}");
                }
            }
            assert!(few > 0, "{name}: every step paints all of it");
        }
    }

    #[test]
    fn a_scene_fills_every_window_and_leaves_the_words_quiet() {
        for name in theme::DRAWN {
            let s = Scene::load(name).unwrap();
            let file = theme::names(std::path::Path::new("nowhere"));
            let t = file.iter().map(|n| theme::load(std::path::Path::new("nowhere"), n).0);
            let ground = t.into_iter().find(|t| t.drawn() == Some(name)).unwrap().background;
            for (width, height, column) in
                [(900, 640, 390.0), (1000, 1300, 412.0), (1920, 1000, 826.0), (700, 600, 0.0)]
            {
                let view = View { width, height, column, above: height as f32 - 116.0, scale: 1.0 };
                for step in [0, 60, 120, 180, 240] {
                    let words = width - column as u32;
                    for ((x, _, w, _), (_, p)) in view.tiles().into_iter().zip(s.paint(&view, step, ground, None).0) {
                        for (i, c) in p.as_slice().iter().enumerate() {
                            let far = [c.r.abs_diff(ground[0]), c.g.abs_diff(ground[1]), c.b.abs_diff(ground[2])];
                            let quiet = x + i as u32 % w >= words || far.iter().all(|f| *f < 40);
                            assert!(quiet, "{name}: {c:?} under the words at {width} x {height}, step {step}");
                        }
                    }
                }
            }
            for at in [0.0, 0.5, 1.0] {
                assert_eq!(s.bar(at, 440.0).size().width, 460, "{name}");
            }
        }
    }

    /// `cargo test --release speed -- --ignored --nocapture`
    #[test]
    #[ignore = "measures"]
    fn speed() {
        for name in theme::DRAWN {
            let began = std::time::Instant::now();
            let s = Scene::load(name).unwrap();
            let load = began.elapsed();
            let view = View { width: 1920, height: 1080, column: 826.0, above: 964.0, scale: 1.0 };
            let began = std::time::Instant::now();
            let (all, mut marks) = s.paint(&view, 0, [0; 4], None);
            let first = began.elapsed();
            let (began, mut tiles, mut most) = (std::time::Instant::now(), 0, std::time::Duration::ZERO);
            for step in 1..=STEPS {
                let one = std::time::Instant::now();
                let (some, m) = s.paint(&view, step, [0; 4], Some(&marks));
                (tiles, marks, most) = (tiles + some.len(), m, most.max(one.elapsed()));
            }
            println!(
                "{name}: load {load:?}, all {} tiles {first:?}, a step {:?} (at most {most:?}), {:.1} tiles",
                all.len(),
                began.elapsed() / STEPS as u32,
                tiles as f32 / STEPS as f32
            );
        }
    }
}
