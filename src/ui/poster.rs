//! The month as one tall picture to show to others: its last card, with whose app it is from.

use lights::{Shape, Show, Word};

use super::{
    letters::Letters,
    recaps::whole,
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

/// Paints the month as a PNG, in large pixels for a theme of pixel art.
pub fn png(r: &Recap, pixel: bool) -> Result<Vec<u8>> {
    let k = if pixel { 2 } else { 1 };
    let (w, h) = (SIZE.0 / k, SIZE.1 / k);
    let scale = w as f32 / WIDE;
    let mut letters = Letters::new(pixel);
    let card = whole(r, format!("My {} {NAME}", r.month.name()));
    let mut s = stage::scene(r, &card, true, &View { w, h, scale, head: -36.0, foot: 0.0 }, &mut letters);
    // The sun of the first card is what everybody knows the recap by.
    s.shape = Shape::Sunset;
    // The logo has 64 pixels, whatever they are here.
    let side = 64 / k;
    let (left, top) = (22.0 * scale, h as f32 - 26.0 * scale - side as f32);
    let name = letters.write("Nadavoria", false, 15.0 * scale, w as f32, 1);
    let at = (left + side as f32 + 10.0 * scale, top + (side as f32 - name.h as f32) / 2.0);
    s.clear = vec![[left, top, at.0 + name.w as f32, top + side as f32]];
    s.words.push(Word::new((at.0 as i32, at.1 as i32), name.w, name.mask, [[1.0; 3]; 2], 0.0, false));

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
