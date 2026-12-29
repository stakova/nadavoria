//! The pictures of pixel-art themes. `assets/pixel/draw.py` draws those that come with the app.

use slint::{Image, ModelRc, Rgba8Pixel, SharedPixelBuffer};

use super::{Spot, Stage};
use crate::pack::PixelArt;

/// The art that comes with the app.
pub fn forest() -> PixelArt {
    PixelArt {
        scene: include_bytes!("../../assets/pixel/hollow.px").to_vec(),
        sprites: include_bytes!("../../assets/pixel/sprites.px").to_vec(),
        walker: 12,
        fine: 1,
        knob: true,
        lights: vec![(52, 118), (134, 131), (206, 122), (246, 135), (280, 121)],
        ..PixelArt::default()
    }
}

pub fn stage(p: &PixelArt) -> Stage {
    let wide = 320 * p.fine as usize;
    Stage {
        scene: picture(&p.scene, wide),
        passing: if p.passing.is_empty() { Image::default() } else { picture(&p.passing, 320) },
        passing_y: p.passing_y,
        sprites: picture(&p.sprites, wide),
        walker: p.walker,
        goal: p.goal,
        knob: p.knob,
        fine: p.fine,
        lights: spots(&p.lights),
    }
}

fn spots(at: &[(i32, i32)]) -> ModelRc<Spot> {
    ModelRc::from(at.iter().map(|&(x, y)| Spot { x, y }).collect::<Vec<_>>().as_slice())
}

/// Sixteen colours of four bytes, then two pixels to a byte.
fn picture(file: &[u8], width: usize) -> Image {
    let (colors, pixels) = file.split_at(16 * 4);
    let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(width as u32, (pixels.len() * 2 / width) as u32);
    let each = pixels.iter().flat_map(|b| [b >> 4, b & 15]);
    for (to, i) in out.make_mut_slice().iter_mut().zip(each) {
        let c = &colors[i as usize * 4..][..4];
        *to = Rgba8Pixel { r: c[0], g: c[1], b: c[2], a: c[3] };
    }
    Image::from_rgba8(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::{self, Art};

    #[test]
    fn the_pictures_have_the_size_that_the_interface_cuts_them_by() {
        let own = |file| if let Art::Pixel(p) = pack::read(file).unwrap().art { p } else { panic!("no pixel art") };
        let train = own(include_bytes!("../../TESTDATA/themes/train.theme"));
        let wayang = own(include_bytes!("../../TESTDATA/themes/wayang.theme"));
        for (name, p) in [("forest", &forest()), ("train", &train), ("wayang", &wayang)] {
            let s = stage(p);
            let (fine, walker) = (s.fine as u32, s.walker as u32);
            let size = |i: &Image| (i.size().width, i.size().height);
            assert_eq!(size(&s.scene), (320 * fine, 180 * fine), "{name}");
            assert_eq!(size(&s.sprites), (320 * fine, 20 * fine), "{name}");
            assert!(s.scene.to_rgba8().unwrap().as_slice().iter().all(|p| p.a == 255), "{name}");
            let px = s.sprites.to_rgba8().unwrap();
            let solid = |from: u32, to: u32| {
                let rows = px.as_slice().chunks(320 * fine as usize).take(12 * fine as usize);
                rows.flat_map(|r| &r[(from * fine) as usize..(to * fine) as usize]).any(|p| p.a == 255)
            };
            for pose in 0..3 {
                assert!(solid(pose * walker, (pose + 1) * walker), "{name}: pose {pose}");
            }
            assert!(!s.goal || solid(3 * walker, 3 * walker + 12), "{name}: the goal");
            let end = 3 * walker + if s.goal { 12 } else { 0 };
            assert_eq!(solid(end, end + 12), s.knob, "{name}: the knob");
            assert!(!solid(end + 12, 320), "{name}: nothing beside them");
        }
        let s = stage(&train);
        assert_eq!(s.passing.size().width, 320);
        assert!(s.passing_y as u32 + s.passing.size().height <= 180);
    }
}
