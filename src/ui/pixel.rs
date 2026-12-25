//! The pictures of pixel-art themes, which the scripts in `assets/pixel` draw.

use slint::{Image, ModelRc, Rgba8Pixel, SharedPixelBuffer};

use super::{Spot, Stage};
use crate::{pack::PixelArt, theme::FOREST};

macro_rules! art {
    ($name:literal) => {
        include_bytes!(concat!("../../assets/pixel/", $name, ".px"))
    };
}

/// The art of the forest, and of the others of `theme::PIXEL`.
pub fn bundled(scene: &str) -> Option<PixelArt> {
    Some(match scene {
        FOREST => PixelArt {
            scene: art!("hollow").to_vec(),
            sprites: art!("sprites").to_vec(),
            walker: 12,
            fine: 1,
            lights: vec![(52, 118), (134, 131), (206, 122), (246, 135), (280, 121)],
            ..PixelArt::default()
        },
        "train" => PixelArt {
            scene: art!("train").to_vec(),
            passing: art!("train-passing").to_vec(),
            passing_y: 74,
            sprites: art!("train-sprites").to_vec(),
            walker: 36,
            goal: true,
            fine: 1,
            lights: vec![(30, 119), (92, 119), (126, 134), (150, 121), (204, 119), (276, 120)],
        },
        "wayang" => PixelArt {
            scene: art!("wayang").to_vec(),
            sprites: art!("wayang-sprites").to_vec(),
            walker: 12,
            goal: true,
            fine: 2,
            ..PixelArt::default()
        },
        _ => return None,
    })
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
    use crate::{
        pack::{self, Art},
        theme::PIXEL,
    };

    #[test]
    fn the_pictures_have_the_size_that_the_interface_cuts_them_by() {
        let Art::Pixel(own) = pack::read(include_bytes!("../../TESTDATA/themes/wayang.theme")).unwrap().art else {
            panic!("no pixel art")
        };
        let all = PIXEL.map(|name| (name, stage(&bundled(name).unwrap())));
        for (name, s) in all.into_iter().chain([("a file", stage(&own))]) {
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
            assert_eq!(solid(3 * walker, 3 * walker + 12), s.goal, "{name}: the goal");
            assert!(!solid(3 * walker + 12, 320), "{name}: nothing beside them");
        }
        let s = stage(&bundled("train").unwrap());
        assert_eq!(s.passing.size().width, 320);
        assert!(s.passing_y as u32 + s.passing.size().height <= 180);
    }
}
