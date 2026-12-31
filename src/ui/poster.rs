//! A card of the recap as one tall picture to show to others, with whose app it is from.

use lights::{Cover, Shape, Show, Word, cover_side};

use super::{
    images::Pixels,
    letters::Letters,
    recaps::{Card, whole},
    stage::{self, View},
};
use crate::{
    error::{Error, Result},
    recap::{NAME, Recap},
};

/// As phones show a story.
const SIZE: (usize, usize) = (1080, 1920);
/// The width of a phone, in pixels of the design.
const WIDE: f32 = 390.0;
const LOGO: &[u8] = include_bytes!("../../assets/logo/icons/icon-64.rgba");

/// Paints a card as a PNG, in large pixels for a theme of pixel art. `cover` gives a song's cover in a size.
pub fn png(
    r: &Recap,
    cards: &[Card],
    i: usize,
    pixel: bool,
    cover: impl FnOnce(usize, u32) -> Option<Pixels>,
) -> Result<Vec<u8>> {
    let k = if pixel { 2 } else { 1 };
    let (w, h) = (SIZE.0 / k, SIZE.1 / k);
    let scale = w as f32 / WIDE;
    let mut letters = Letters::new(pixel);
    let last = i + 1 >= cards.len();
    let month = whole(r, format!("My {} {NAME}", r.month.name()));
    let card = cards.get(i).filter(|_| !last).unwrap_or(&month);
    // No buttons are above, and the picture ends before the name of the app.
    let foot = if last { 0.0 } else { 44.0 };
    let mut s = stage::scene(r, card, last, &View { w, h, scale, head: -36.0, foot }, &mut letters);
    if last {
        // The sun of the first card is what everybody knows the recap by.
        s.shape = Shape::Sunset;
    }
    if let Some(song) = card.cover {
        let px = cover_side(&card.kind.like(), (w, h), scale) as u32;
        s.cover = cover(song, px).map(|p| Cover::new(p.width() as usize, p.as_bytes()));
    }
    // The logo has 64 pixels, whatever they are here.
    let side = 64 / k;
    let (left, top) = (22.0 * scale, h as f32 - 26.0 * scale - side as f32);
    let name = letters.write("Nadavoria", false, 15.0 * scale, w as f32, 1);
    let when = letters.write(&format!("{NAME}, {} {}", r.month.name(), r.month.year), false, 13.0 * scale, w as f32, 1);
    let middle = |high: usize| (top + (side as f32 - high as f32) / 2.0) as i32;
    let at = left + side as f32 + 10.0 * scale - name.pad as f32;
    let right = w as f32 - left - (when.w - when.pad) as f32;
    s.clear =
        vec![[left, top, at + name.w as f32, top + side as f32], [right, top, w as f32 - left, top + side as f32]];
    s.words.push(Word::new((at as i32, middle(name.h)), name.w, name.mask, [[1.0; 3]; 2], 0.0, false));
    s.words.push(Word::new((right as i32, middle(when.h)), when.w, when.mask, [[0.8; 3]; 2], 0.0, false));

    let mut out = vec![0; w * h * 3];
    Show::new(&stage::plays(r)).still(&s, (w, h), scale, &mut out);
    for y in 0..side {
        for x in 0..side {
            let from = &LOGO[(y * k * 64 + x * k) * 4..][..4];
            let to = &mut out[((top as usize + y) * w + left as usize + x) * 3..][..3];
            for (t, f) in to.iter_mut().zip(from) {
                *t = ((u32::from(*f) * u32::from(from[3]) + u32::from(*t) * (255 - u32::from(from[3]))) / 255) as u8;
            }
        }
    }

    let torn = || Error::Refused("The picture could not be made.".into());
    let mut img = image::RgbImage::from_raw(w as u32, h as u32, out).ok_or_else(torn)?;
    if pixel {
        img = image::imageops::resize(&img, SIZE.0 as u32, SIZE.1 as u32, image::imageops::FilterType::Nearest);
    }
    let mut png = std::io::Cursor::new(vec![]);
    img.write_to(&mut png, image::ImageFormat::Png).map_err(|_| torn())?;
    Ok(png.into_inner())
}
