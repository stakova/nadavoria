//! The month as one tall picture to show to others: its record, and under it the few words that say what it was.

use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontWeight, Layout, LayoutContext, LineHeight,
    PositionedLayoutItem, StyleProperty, fontique::Blob,
};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{NormalizedCoord as F2Dot14, Size},
    outline::{DrawSettings, OutlinePen},
};
use tiny_skia::{Color, FillRule, Paint as Ink, PathBuilder, Pixmap, PremultipliedColorU8, Transform};

use super::{
    glow::{self, Paint, Picture, Shine},
    recaps::facts,
};
use crate::{
    error::{Error, Result},
    recap::{NAME, Recap},
    theme::{Rgba, Theme},
};

/// As phones show a story.
pub const WIDTH: u32 = 1080;
const HEIGHT: u32 = 1920;
/// What is written begins here, and ends as far from the other edge.
const MARGIN: f32 = 88.0;
/// The middle of the record and its radius.
const MIDDLE: (f32, f32) = (540.0, 640.0);
const RADIUS: u32 = 452;
/// Of a cover for the record's label.
pub const COVER: u32 = (RADIUS as f32 * 2.0 * glow::LABEL) as u32;
const LOGO: &[u8] = include_bytes!("../../assets/logo/icons/icon-64.rgba");
const PIXELS: &[u8] = include_bytes!("../../assets/pixel/pixel.ttf");

/// How something is written.
struct Hand<'a> {
    family: &'a str,
    size: f32,
    weight: f32,
    color: Rgba,
}

struct Page {
    fonts: FontContext,
    layouts: LayoutContext<()>,
    map: Pixmap,
    /// Whole steps only, for a font of pixels.
    step: Option<f32>,
}

/// The outline of a glyph at its place.
struct Trace {
    path: PathBuilder,
    x: f32,
    y: f32,
}

impl OutlinePen for Trace {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.x + x, self.y - y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.x + x, self.y - y);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.path.quad_to(self.x + a, self.y - b, self.x + x, self.y - y);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.path.cubic_to(self.x + a, self.y - b, self.x + c, self.y - d, self.x + x, self.y - y);
    }
    fn close(&mut self) {
        self.path.close();
    }
}

impl Page {
    fn lay(&mut self, text: &str, hand: &Hand, size: f32, width: f32) -> Layout<()> {
        // A phone has no name for its own font.
        let family = if hand.family.is_empty() {
            "system-ui, sans-serif".to_string()
        } else {
            format!("\"{}\", system-ui, sans-serif", hand.family.replace(['"', '\\'], ""))
        };
        let mut b = self.layouts.ranged_builder(&mut self.fonts, text, 1.0, true);
        b.push_default(StyleProperty::FontFamily(FontFamily::Source(family.into())));
        b.push_default(StyleProperty::FontSize(size));
        b.push_default(StyleProperty::FontWeight(FontWeight::new(hand.weight)));
        b.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(1.12)));
        b.push_default(StyleProperty::LetterSpacing(if size > 60.0 && self.step.is_none() {
            size * -0.025
        } else {
            0.0
        }));
        let mut l = b.build(text);
        l.break_all_lines(Some(width));
        l.align(Alignment::Start, AlignmentOptions::default());
        l
    }

    /// Writes with the upper edge at `y`, smaller where it would take more than `lines`. Gives the height.
    fn write(&mut self, text: &str, hand: Hand, (x, y): (f32, f32), width: f32, lines: usize) -> f32 {
        let least = hand.size * 0.4;
        let fit = |size: f32, step: Option<f32>| step.map_or(size, |s| (size / s).floor().max(1.0) * s);
        let mut size = hand.size;
        let l = loop {
            let l = self.lay(text, &hand, fit(size, self.step), width);
            if size <= least || l.len() <= lines && l.width() <= width {
                break l;
            }
            size *= 0.94;
        };
        let mut ink = Ink::default();
        let [r, g, b, a] = hand.color;
        ink.set_color(Color::from_rgba8(r, g, b, a));
        ink.anti_alias = self.step.is_none();
        for item in l.lines().flat_map(|l| l.items().collect::<Vec<_>>()) {
            let PositionedLayoutItem::GlyphRun(glyphs) = item else { continue };
            let run = glyphs.run();
            let font = run.font();
            let Ok(font) = FontRef::from_index(font.data.as_ref(), font.index) else { continue };
            let coords: Vec<_> = run.normalized_coords().iter().map(|c| F2Dot14::from_bits(c.to_bits())).collect();
            let outlines = font.outline_glyphs();
            for g in glyphs.positioned_glyphs() {
                let Some(outline) = outlines.get(GlyphId::new(g.id)) else { continue };
                let mut trace = Trace { path: PathBuilder::new(), x: x + g.x, y: y + g.y };
                let settings = DrawSettings::unhinted(Size::new(run.font_size()), coords.as_slice());
                if outline.draw(settings, &mut trace).is_ok()
                    && let Some(path) = trace.path.finish()
                {
                    self.map.fill_path(&path, &ink, FillRule::Winding, Transform::identity(), None);
                }
            }
        }
        l.height()
    }

    /// Lays a premultiplied picture over it, `k` pixels for each of its own.
    fn put(&mut self, bytes: &[u8], side: u32, k: u32, (left, top): (u32, u32)) {
        let (width, height) = (self.map.width(), self.map.height());
        let to = self.map.pixels_mut();
        for y in 0..(side * k).min(height.saturating_sub(top)) {
            for x in 0..(side * k).min(width.saturating_sub(left)) {
                let from = ((y / k * side + x / k) * 4) as usize;
                let [r, g, b, a] = [0, 1, 2, 3].map(|i| u32::from(bytes[from + i]));
                let p = &mut to[((top + y) * width + left + x) as usize];
                let over = |c: u32, old: u8| (c + (u32::from(old) * (255 - a) + 127) / 255).min(255) as u8;
                let c = [over(r, p.red()), over(g, p.green()), over(b, p.blue())];
                *p = PremultipliedColorU8::from_rgba(c[0], c[1], c[2], 255).unwrap_or(*p);
            }
        }
    }
}

/// The ground, from the theme's one colour to its other, with the light around the record.
fn ground(map: &mut Pixmap, t: &Theme) {
    let radius = RADIUS as f32;
    for (i, p) in map.pixels_mut().iter_mut().enumerate() {
        let (x, y) = ((i as u32 % WIDTH) as f32, (i as u32 / WIDTH) as f32);
        let down = y / HEIGHT as f32;
        let far = (x - MIDDLE.0).hypot(y - MIDDLE.1) / radius;
        let light = if t.pixel_art { 0.0 } else { 0.3 * (1.0 - (far - 0.95).max(0.0) / 1.1).clamp(0.0, 1.0).powi(2) };
        // A little noise, or the slow change would show as stripes.
        let noise = ((x * 12.9898 + y * 78.233).sin() * 43758.547).fract().abs() - 0.5;
        let c = std::array::from_fn::<u8, 3, _>(|k| {
            let c = f32::from(t.background[k]) * (1.0 - down) + f32::from(t.background_end[k]) * down;
            (c + (f32::from(t.accent[k]) - c) * light + noise + 0.5).clamp(0.0, 255.0) as u8
        });
        *p = PremultipliedColorU8::from_rgba(c[0], c[1], c[2], 255).unwrap_or(*p);
    }
}

fn bytes(p: &Picture) -> &[u8] {
    p.as_bytes()
}

/// Paints the month in the colours and fonts of `t`, as a PNG.
pub fn png(r: &Recap, t: &Theme, shine: &Shine) -> Result<Vec<u8>> {
    let lost = |_| Error::Refused("The picture could not be made.".into());
    let map = Pixmap::new(WIDTH, HEIGHT).ok_or(Error::Refused("The picture could not be made.".into()))?;
    let mut page =
        Page { fonts: FontContext::new(), layouts: LayoutContext::new(), map, step: t.pixel_art.then_some(16.0) };
    page.fonts.collection.register_fonts(Blob::from(PIXELS.to_vec()), None);
    ground(&mut page.map, t);

    let k = if t.pixel_art { 4 } else { 1 };
    let side = RADIUS * 2 / k;
    let record = glow::record(r, side, &Paint::of(t), shine);
    page.put(bytes(&record), side, k, (MIDDLE.0 as u32 - RADIUS, MIDDLE.1 as u32 - RADIUS));

    let width = WIDTH as f32 - 2.0 * MARGIN;
    let hand = |family, size, weight, color| Hand { family, size, weight, color };
    let title = format!("My {} {NAME}", r.month.name());
    let weight = t.title_weight;
    let mut y = 1160.0;
    y += page.write(&title, hand(&t.title_font, 92.0, weight, t.text), (MARGIN, y), width, 1) + 44.0;
    for (what, value) in facts(r) {
        page.write(what, hand(&t.font, 36.0, 400.0, t.dim), (MARGIN, y + 6.0), 170.0, 1);
        y += page.write(&value, hand(&t.font, 42.0, 650.0, t.text), (MARGIN + 180.0, y), width - 180.0, 1).max(48.0);
        y += 20.0;
    }
    let about = "Each turn is a day, each light a song.";
    page.write(about, hand(&t.font, 32.0, 400.0, t.dim), (MARGIN, y + 22.0), width, 1);
    let foot = HEIGHT as f32 - 88.0 - 64.0;
    let logo: Vec<u8> = LOGO
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [0, 1, 2, 3].map(|i| if i == 3 { p[3] } else { (u16::from(p[i]) * u16::from(p[3]) / 255) as u8 }))
        .collect();
    page.put(&logo, 64, 1, (MARGIN as u32, foot as u32));
    page.write("Nadavoria", hand(&t.font, 34.0, 600.0, t.dim), (MARGIN + 84.0, foot + 12.0), width, 1);

    // Without the alpha that nobody needs.
    let rgb: Vec<u8> = page.map.pixels().iter().flat_map(|p| [p.red(), p.green(), p.blue()]).collect();
    let mut out = std::io::Cursor::new(vec![]);
    let img = image::RgbImage::from_raw(WIDTH, HEIGHT, rgb).ok_or(Error::Refused("The picture is torn.".into()))?;
    img.write_to(&mut out, image::ImageFormat::Png).map_err(lost)?;
    Ok(out.into_inner())
}
