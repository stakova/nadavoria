//! The colour of a cover, and a theme that takes it on. Worked out in OKLab, where equal lightness
//! looks equally light: only hue and chroma change, so what could be read stays readable.

use crate::theme::{Rgba, Theme};

/// What a cover looks like from afar.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tone {
    /// In radians.
    pub hue: f32,
    /// 0 for a grey cover, 1 for a colourful one.
    pub strength: f32,
}

const HUES: usize = 24;
/// Chroma from which a cover's strongest hue counts as fully colourful.
const COLOURFUL: f32 = 0.11;
/// The mean chroma that hue must bring to the whole cover to rule the window; a few pixels do not.
const PRESENT: f32 = 0.01;
const SAMPLES: usize = 4096;

fn lab([r, g, b]: [u8; 3]) -> [f32; 3] {
    let line = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let (r, g, b) = (line(r), line(g), line(b));
    let l = (0.41222147 * r + 0.53633254 * g + 0.051445995 * b).cbrt();
    let m = (0.2119035 * r + 0.6806995 * g + 0.10739696 * b).cbrt();
    let s = (0.08830246 * r + 0.28171884 * g + 0.6299787 * b).cbrt();
    [
        0.21045426 * l + 0.7936178 * m - 0.004072047 * s,
        1.9779985 * l - 2.4285922 * m + 0.4505937 * s,
        0.025904037 * l + 0.78277177 * m - 0.80867577 * s,
    ]
}

/// `None` for a colour that screens do not show.
fn rgb([l, a, b]: [f32; 3]) -> Option<[u8; 3]> {
    let x = (l + 0.39633778 * a + 0.21580376 * b).powi(3);
    let y = (l - 0.105561346 * a - 0.06385417 * b).powi(3);
    let z = (l - 0.08948418 * a - 1.2914855 * b).powi(3);
    let all = [
        4.0767417 * x - 3.3077116 * y + 0.23096994 * z,
        -1.268438 * x + 2.6097574 * y - 0.34131938 * z,
        -0.0041960863 * x - 0.7034186 * y + 1.7076147 * z,
    ];
    if all.iter().any(|c| !(-0.002..=1.002).contains(c)) {
        return None;
    }
    let bent = |c: f32| if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    Some(all.map(|c| (bent(c.clamp(0.0, 1.0)) * 255.0).round() as u8))
}

/// The strongest hue of some pixels, three bytes each.
pub fn of(pixels: &[u8]) -> Tone {
    let step = (pixels.len() / 3 / SAMPLES).max(1);
    // Of each hue: a, b, chroma, and chroma squared.
    let mut sums = [[0.0f32; 4]; HUES];
    let mut n = 0.0f32;
    for p in pixels.as_chunks::<3>().0.iter().step_by(step) {
        let [_, a, b] = lab(*p);
        let turn = b.atan2(a) / std::f32::consts::TAU + 0.5;
        let s = &mut sums[(turn * HUES as f32) as usize % HUES];
        let chroma = a.hypot(b);
        for (s, v) in s.iter_mut().zip([a, b, chroma, chroma * chroma]) {
            *s += v;
        }
        n += 1.0;
    }
    // With its neighbours, for a hue on the border of two.
    let around = |i: usize| {
        let near = [(i + HUES - 1) % HUES, i, (i + 1) % HUES];
        std::array::from_fn::<f32, 4, _>(|k| near.iter().map(|&j| sums[j][k]).sum())
    };
    let [a, b, chroma, squares] = (0..HUES).map(around).max_by(|x, y| x[2].total_cmp(&y[2])).unwrap_or_default();
    let present = (chroma / n.max(1.0) / PRESENT).min(1.0);
    Tone { hue: b.atan2(a), strength: (squares / chroma.max(1e-6) / COLOURFUL).min(1.0) * present }
}

/// The colour of a light of this tone, so light and at most so colourful.
pub fn lamp(tone: Tone, l: f32, chroma: f32) -> [u8; 3] {
    // A grey cover gives a nearly white one.
    let mut chroma = chroma * tone.strength.max(0.08);
    loop {
        if let Some(c) = rgb([l, chroma * tone.hue.cos(), chroma * tone.hue.sin()]) {
            return c;
        }
        chroma *= 0.9;
    }
}

/// The theme inside a cover of this tone.
pub fn tinted(t: &Theme, tone: Tone) -> Theme {
    let mut t = t.clone();
    let much = t.cover_tint;
    let turn = |c: &mut Rgba, chroma: f32| {
        let [l, a, b] = lab([c[0], c[1], c[2]]);
        let mut chroma = chroma * tone.strength;
        // Dark yellows and pale blues do not come as strong as others, and look muddy at the limit.
        let to = |chroma: f32| {
            let (ta, tb) = (chroma * tone.hue.cos(), chroma * tone.hue.sin());
            rgb([l, a + (ta - a) * much, b + (tb - b) * much])
        };
        for _ in 0..40 {
            if let (Some([r, g, b]), Some(_)) = (to(chroma), to(chroma * 1.35)) {
                (c[0], c[1], c[2]) = (r, g, b);
                return;
            }
            chroma *= 0.9;
        }
    };
    if much > 0.0 {
        turn(&mut t.background, 0.095);
        turn(&mut t.background_end, 0.055);
        turn(&mut t.surface, 0.095);
        turn(&mut t.raised, 0.1);
        turn(&mut t.dim, 0.045);
        turn(&mut t.accent, 0.1);
        turn(&mut t.on_accent, 0.04);
    }
    t
}

/// The cover as light in a mist, behind lyrics: its colours where they are in the picture, all as
/// light as the window's ground, so that words stay readable on any cover. `t` is the theme that
/// the window wears, tinted already. `cover` is `side`
/// pixels wide, three bytes each; so is what comes out, `w` by `h`.
pub fn mist(cover: &[u8], side: usize, t: &Theme, w: usize, h: usize) -> Vec<u8> {
    // The cover is mixed down to so few spots that no shape is left of it.
    const SPOTS: usize = 5;
    const NODES: (usize, usize) = (24, 16);
    let mut spots = [[0.0f32; 4]; SPOTS * SPOTS];
    for (i, p) in cover.as_chunks::<3>().0.iter().enumerate().take(side * side) {
        let s = &mut spots[(i / side) * SPOTS / side * SPOTS + (i % side) * SPOTS / side];
        for (s, v) in s.iter_mut().zip(lab(*p).into_iter().chain([1.0])) {
            *s += v;
        }
    }
    let spots = spots.map(|[l, a, b, n]| [l, a, b].map(|v| v / n.max(1.0)));
    let mean = spots.iter().map(|s| s[0]).sum::<f32>() / spots.len() as f32;
    let (own, end) = (t.background, t.background_end);
    let (own, end) = (lab([own[0], own[1], own[2]]), lab([end[0], end[1], end[2]]));

    // Colours are worked out for a few nodes, and only blended for all the pixels.
    let node = |i: usize| {
        let (x, y) = ((i % NODES.0) as f32 / (NODES.0 - 1) as f32, (i / NODES.0) as f32 / (NODES.1 - 1) as f32);
        let ground: [f32; 3] = std::array::from_fn(|k| own[k] + (end[k] - own[k]) * (x + y) / 2.0);
        let cell = |v: f32| {
            let v = v * (SPOTS - 1) as f32;
            let i = (v as usize).min(SPOTS - 2);
            let f = v - i as f32;
            (i, f * f * (3.0 - 2.0 * f))
        };
        let ((cx, fx), (cy, fy)) = (cell(x), cell(y));
        let c: [f32; 3] = std::array::from_fn(|k| {
            let row = |y: usize| spots[y * SPOTS + cx][k] * (1.0 - fx) + spots[y * SPOTS + cx + 1][k] * fx;
            row(cy) * (1.0 - fy) + row(cy + 1) * fy
        });
        let l = ground[0] + ((c[0] - mean) * 0.08).clamp(-0.03, 0.03) * t.cover_tint;
        // Mixing took colour away; give some of it back. Where there is none, the ground's stays.
        let mut chroma = (c[1].hypot(c[2]) * 1.3).min(0.1);
        let much = (chroma / 0.07).min(1.0).powi(2) * 0.85 * t.cover_tint;
        let hue = c[2].atan2(c[1]);
        for _ in 0..40 {
            let to = [chroma * hue.cos(), chroma * hue.sin()];
            let mixed = |k: usize| ground[k] + (to[k - 1] - ground[k]) * much;
            if let Some(c) = rgb([l, mixed(1), mixed(2)]) {
                return c.map(f32::from);
            }
            chroma *= 0.9;
        }
        rgb(ground).unwrap_or([own[0] as u8; 3]).map(f32::from)
    };
    let nodes: Vec<[f32; 3]> = (0..NODES.0 * NODES.1).map(node).collect();

    // Dark colours lie so far apart in 8 bits that steps would show; a fine pattern hides them.
    const PATTERN: [f32; 16] = [0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0];
    let along = |i: usize, all: usize, nodes: usize| {
        let v = i as f32 / all.saturating_sub(1).max(1) as f32 * (nodes - 1) as f32;
        let n = (v as usize).min(nodes - 2);
        (n, v - n as f32)
    };
    let columns: Vec<_> = (0..w).map(|x| along(x, w, NODES.0)).collect();
    let mut out = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        let (n, f) = along(y, h, NODES.1);
        let row: [[f32; 3]; NODES.0] = std::array::from_fn(|x| {
            let (a, b) = (nodes[n * NODES.0 + x], nodes[(n + 1) * NODES.0 + x]);
            std::array::from_fn(|k| a[k] + (b[k] - a[k]) * f)
        });
        for (x, &(n, f)) in columns.iter().enumerate() {
            let grain = (PATTERN[(y % 4) * 4 + x % 4] + 0.5) / 16.0;
            out.extend((0..3).map(|k| (row[n][k] + (row[n + 1][k] - row[n][k]) * f + grain) as u8));
        }
    }
    out
}

/// Colours on the way from one theme to another; everything else is already the other's.
pub fn between(from: &Theme, to: &Theme, way: f32) -> Theme {
    let mut out = to.clone();
    let mut from = from.clone();
    for (c, f) in out.colors().into_iter().zip(from.colors()) {
        for (c, f) in c.iter_mut().zip(*f) {
            *c = (f32::from(f) + (f32::from(*c) - f32::from(f)) * way).round() as u8;
        }
    }
    out
}

/// How well one can be read on the other: 1 not at all, 21 best.
pub fn contrast(a: Rgba, b: Rgba) -> f32 {
    let light = |c: Rgba| {
        let line = |c: u8| {
            let c = f32::from(c) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * line(c[0]) + 0.7152 * line(c[1]) + 0.0722 * line(c[2]) + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mist_has_the_covers_colours_and_the_grounds_lightness() {
        // Left red, right blue, with a white bar between them.
        let side = 32;
        let cover: Vec<u8> = (0..side * side)
            .flat_map(|i| match i % side {
                0..12 => [220, 30, 30],
                12..20 => [255; 3],
                _ => [30, 60, 230],
            })
            .collect();
        let t = Theme::default();
        let (w, h) = (90, 60);
        let m = mist(&cover, side, &t, w, h);
        assert_eq!(m.len(), w * h * 3);
        let at = |x: usize, y: usize| <[u8; 3]>::try_from(&m[(y * w + x) * 3..][..3]).unwrap();
        let (l, r) = (at(4, 30), at(85, 30));
        assert!(l[0] > l[2] && r[2] > r[0], "{l:?} {r:?}");
        let ground = lab([t.background[0], t.background[1], t.background[2]])[0];
        for p in m.as_chunks::<3>().0 {
            assert!(lab(*p)[0] < ground + 0.06, "{p:?}");
            assert!(contrast(t.text, [p[0], p[1], p[2], 255]) > 7.0);
        }
        // Who wants none of the cover's colour gets none.
        let own = Theme { cover_tint: 0.0, ..Theme::default() };
        let m = mist(&cover, side, &own, w, h);
        let near = |a: u8, b: u8| a.abs_diff(b) <= 2;
        assert!((0..3).all(|i| near(m[i], own.background[i])), "{:?}", &m[..3]);
        assert!(mist(&[], 0, &t, 4, 4).len() == 48 && mist(&cover, side, &t, 0, 9).is_empty());
    }

    #[test]
    fn words_can_be_read_inside_every_cover() {
        for degrees in (0..360).step_by(5) {
            for strength in [0.0, 0.5, 1.0] {
                let t = tinted(&Theme::default(), Tone { hue: (degrees as f32).to_radians(), strength });
                for ground in [t.background, t.background_end, t.surface, t.raised] {
                    for ink in [t.text, t.dim, t.accent, t.error] {
                        let c = contrast(ink, ground);
                        assert!(c >= 4.5, "{ink:?} on {ground:?}: {c} at {degrees}");
                    }
                }
                assert!(contrast(t.on_accent, t.accent) >= 4.5);
            }
        }
    }

    #[test]
    fn colours_survive_the_way_there_and_back() {
        for c in [[0, 0, 0], [255, 255, 255], [52, 32, 60], [240, 179, 196], [0, 0, 255]] {
            assert_eq!(rgb(lab(c)), Some(c));
        }
        assert_eq!(rgb([0.2, 0.3, 0.3]), None);
    }

    #[test]
    fn the_strongest_hue_wins() {
        let blue = lab([20, 40, 200]);
        let mut p = [20, 40, 200].repeat(40);
        p.extend([120, 120, 120].repeat(200));
        p.extend([200, 60, 20].repeat(8));
        let t = of(&p);
        assert!((t.hue - blue[2].atan2(blue[1])).abs() < 0.05, "{t:?}");
        assert_eq!(t.strength, 1.0, "a vivid thing on a grey ground is vivid");
        let mut p = [20, 40, 200].to_vec();
        p.extend([120, 120, 120].repeat(400));
        assert!(of(&p).strength < 0.2, "a speck is not");
        assert!(of(&[128, 128, 128].repeat(50)).strength < 0.01);
        assert_eq!(of(&[]).strength, 0.0);
        // Red lies where the circle of hues closes for some, whatever its number.
        assert!(of(&[[210, 20, 60], [210, 30, 20]].concat().repeat(50)).strength == 1.0);
    }

    #[test]
    fn a_theme_may_refuse_the_cover() {
        let own = Theme { cover_tint: 0.0, ..Theme::default() };
        assert_eq!(tinted(&own, Tone { hue: 2.0, strength: 1.0 }), own);
        let t = tinted(&Theme::default(), Tone { hue: 2.0, strength: 1.0 });
        assert_ne!(t.background, own.background);
        assert_eq!((t.text, t.error), (own.text, own.error));
    }

    #[test]
    fn a_glide_begins_and_ends_right() {
        let (a, b) = (Theme::default(), Theme { background: [0, 0, 0, 255], ..Theme::default() });
        assert_eq!(between(&a, &b, 0.0).background, a.background);
        assert_eq!(between(&a, &b, 1.0), b);
    }
}
