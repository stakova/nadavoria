//! Writes the words of a recap as masks of how much of each pixel they cover, for the pictures to be painted with.

use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, Layout, LayoutContext, LineHeight, PositionedLayoutItem,
    StyleProperty, fontique::Blob,
};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{NormalizedCoord as F2Dot14, Size},
    outline::{DrawSettings, OutlinePen},
};
use tiny_skia::{FillRule, Mask, PathBuilder, Transform};

const LARGE: &[u8] = include_bytes!("../../assets/sofia/extra-condensed.ttf");
const SMALL: &[u8] = include_bytes!("../../assets/sofia/sans.ttf");
const PIXELS: &[u8] = include_bytes!("../../assets/pixel/pixel.ttf");
/// The font of pixels is sharp in whole steps of this only.
const STEP: f32 = 16.0;
/// From one line of a title to the next, for letters with nothing far above or below them.
const CLOSE: f32 = 0.74;

/// Something written.
pub struct Block {
    pub mask: Vec<u8>,
    pub w: usize,
    pub h: usize,
    /// So far it reaches to the left of where it begins.
    pub pad: usize,
}

pub struct Letters {
    fonts: FontContext,
    layouts: LayoutContext<()>,
    pixel: bool,
}

/// The outline of a glyph at its place.
struct Trace<'a> {
    path: &'a mut PathBuilder,
    x: f32,
    y: f32,
}

impl OutlinePen for Trace<'_> {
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

/// Traces what is laid out, each line at its own height, or all at `level`.
fn trace(l: &Layout<()>, x: impl Fn(f32) -> f32, level: Option<f32>, path: &mut PathBuilder) {
    let all = l.lines().flat_map(|l| {
        let m = l.metrics();
        let x = x(m.advance - m.hanging_advance);
        l.items().map(|i| (x, i)).collect::<Vec<_>>()
    });
    for (x, item) in all {
        let PositionedLayoutItem::GlyphRun(glyphs) = item else { continue };
        let run = glyphs.run();
        let font = run.font();
        let Ok(font) = FontRef::from_index(font.data.as_ref(), font.index) else { continue };
        let coords: Vec<_> = run.normalized_coords().iter().map(|c| F2Dot14::from_bits(c.to_bits())).collect();
        let outlines = font.outline_glyphs();
        let down = level.map_or(0.0, |l| l - glyphs.baseline());
        for g in glyphs.positioned_glyphs() {
            let Some(outline) = outlines.get(GlyphId::new(g.id)) else { continue };
            let settings = DrawSettings::unhinted(Size::new(run.font_size()), coords.as_slice());
            let _ = outline.draw(settings, &mut Trace { path, x: x + g.x, y: g.y + down });
        }
    }
}

/// Letters that fill their whole height, and may be parted anywhere.
fn full(text: &str) -> bool {
    text.chars().any(|c| ('\u{2e80}'..'\u{fb00}').contains(&c) || c >= '\u{ff00}')
}

impl Letters {
    pub fn new(pixel: bool) -> Letters {
        let mut fonts = FontContext::new();
        for f in if pixel { &[PIXELS][..] } else { &[LARGE, SMALL] } {
            fonts.collection.register_fonts(Blob::from(f.to_vec()), None);
        }
        Letters { fonts, layouts: LayoutContext::new(), pixel }
    }

    fn lay(&mut self, text: &str, large: bool, size: f32, width: f32, line: f32) -> Layout<()> {
        let family = match (self.pixel, large) {
            (true, _) => "\"Nadavoria Pixel\", system-ui, sans-serif",
            (_, true) => "\"Sofia Sans Extra Condensed Black\", \"Arial Narrow\", system-ui, sans-serif",
            _ => "\"Sofia Sans\", system-ui, sans-serif",
        };
        let mut b = self.layouts.ranged_builder(&mut self.fonts, text, 1.0, true);
        b.push_default(StyleProperty::FontFamily(FontFamily::Source(family.into())));
        b.push_default(StyleProperty::FontSize(size));
        b.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(line)));
        b.push_default(StyleProperty::LetterSpacing(if large && !self.pixel { size * -0.008 } else { 0.0 }));
        let mut l = b.build(text);
        l.break_all_lines(Some(width));
        l.align(Alignment::Start, AlignmentOptions::default());
        l
    }

    fn step(&self, size: f32) -> f32 {
        if self.pixel { (size / STEP).round().max(1.0) * STEP } else { size }
    }

    fn fill(&self, path: PathBuilder, w: f32, h: f32, pad: f32) -> Block {
        let (w, h) = ((w.ceil() as u32).max(1), (h.ceil() as u32).max(1));
        let mask = Mask::new(w, h).map(|mut m| {
            if let Some(p) = path.finish() {
                m.fill_path(&p, FillRule::Winding, !self.pixel, Transform::identity());
            }
            m.take()
        });
        Block {
            mask: mask.unwrap_or_else(|| vec![0; (w * h) as usize]),
            w: w as usize,
            h: h as usize,
            pad: pad as usize,
        }
    }

    /// Writes it smaller where it would take more than `lines`. Large words lie to the right, as the values of a list.
    pub fn write(&mut self, text: &str, large: bool, size: f32, width: f32, lines: usize) -> Block {
        let line = if large && !full(text) { 0.95 } else { 1.32 };
        let mut now = size;
        let l = loop {
            let l = self.lay(text, large, self.step(now), width, line);
            if now <= size * 0.45 || l.len() <= lines && l.width() <= width {
                break l;
            }
            now *= 0.94;
        };
        let mut path = PathBuilder::new();
        // A little room for what leans out of its line.
        let pad = (now * 0.1).ceil();
        let whole = l.width();
        trace(&l, |line| pad + if large { whole - line } else { 0.0 }, None, &mut path);
        self.fill(path, l.width() + 2.0 * pad, l.height() + now * 0.12, pad)
    }

    /// Writes it as large as its room allows, parted where that lets it grow the most.
    pub fn title(&mut self, text: &str, width: f32, height: f32) -> Block {
        let words: Vec<&str> = text.split_whitespace().collect();
        if words.is_empty() || full(text) || words.len() > 9 {
            // By the size at which all of it fits.
            let mut size = height.min(width);
            while size > 12.0 {
                let l = self.lay(text, true, self.step(size), width, 1.12);
                if l.height() <= height && l.width() <= width {
                    break;
                }
                size *= 0.94;
            }
            return self.write(text, true, size, width, 9);
        }
        let wide = |s: &mut Self, t: &str| s.lay(t, true, 100.0, f32::MAX, 1.0).width();
        let of: Vec<f32> = words.iter().map(|w| wide(self, w)).collect();
        let space = wide(self, "a a") - 2.0 * wide(self, "a");
        let (close, more) = if self.pixel { (0.8, 0.3) } else { (CLOSE, 0.2) };
        let mut best = (0.0, 0);
        for breaks in 0..1u32 << (words.len() - 1) {
            let (mut longest, mut now, mut lines) = (0.0f32, of[0], 1);
            for (i, w) in of.iter().enumerate().skip(1) {
                if breaks >> (i - 1) & 1 == 1 {
                    (longest, now, lines) = (longest.max(now), *w, lines + 1);
                } else {
                    now += space + w;
                }
            }
            let size = (width / longest.max(now) * 100.0).min(height / (lines as f32 * close + more));
            // Fewer lines, where it hardly matters.
            if size > best.0 * 1.02 {
                best = (size, breaks);
            }
        }
        let size = if self.pixel { (best.0 / STEP).floor().max(1.0) * STEP } else { best.0 };
        let mut lines = vec![words[0].to_string()];
        for (i, w) in words.iter().enumerate().skip(1) {
            match lines.last_mut() {
                Some(l) if best.1 >> (i - 1) & 1 == 0 => *l += &format!(" {w}"),
                _ => lines.push((*w).into()),
            }
        }
        let pad = (size * 0.06).ceil();
        let (mut path, mut width) = (PathBuilder::new(), 0.0f32);
        for (i, line) in lines.iter().enumerate() {
            let l = self.lay(line, true, size, f32::MAX, 1.0);
            width = width.max(l.width());
            trace(&l, |_| pad, Some((size * (close * (i + 1) as f32 - 0.02)).round()), &mut path);
        }
        self.fill(path, width + 2.0 * pad, size * (lines.len() as f32 * close + more), pad)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_stay_in_their_room_whatever_they_are() {
        let long = "いつまでも終わらない夏の夜に、君と聴いた歌をもう一度だけ聴かせてほしい";
        let many = "A Song Whose Name Goes On And On Until Nobody Can Remember How It Began";
        for pixel in [false, true] {
            let mut l = Letters::new(pixel);
            for text in
                ["Afterglow", "Your November Afterglow", "Donaudampfschifffahrtsgesellschaft", long, many, "", "??"]
            {
                let b = l.title(text, 460.0, 340.0);
                assert!(b.w <= 540 && b.h <= 420, "{text}: {} x {}", b.w, b.h);
                assert_eq!(b.mask.len(), b.w * b.h);
                assert_eq!(b.mask.iter().any(|m| *m > 200), !text.is_empty(), "{text}");
                let b = l.write(text, false, 18.0, 300.0, 3);
                assert!(b.w <= 306, "{text}: {}", b.w);
            }
        }
    }
}
