//! The pictures of pixel-art themes, which the scripts in `assets/pixel` draw.

use slint::{Image, ModelRc, Rgba8Pixel, SharedPixelBuffer};

use super::{Spot, Stage};

macro_rules! art {
    ($name:literal) => {
        include_bytes!(concat!("../../assets/pixel/", $name, ".px"))
    };
}

/// The stage of one of `theme::SCENES`.
pub fn stage(scene: &str) -> Stage {
    match scene {
        "train" => Stage {
            scene: picture(art!("train"), 320),
            passing: picture(art!("train-passing"), 320),
            passing_y: 74,
            sprites: picture(art!("train-sprites"), 320),
            walker: 36,
            goal: true,
            fine: 1,
            lights: spots(&[(30, 119), (92, 119), (126, 134), (150, 121), (204, 119), (276, 120)]),
        },
        "wayang" => Stage {
            scene: picture(art!("wayang"), 640),
            sprites: picture(art!("wayang-sprites"), 640),
            walker: 12,
            goal: true,
            fine: 2,
            ..Stage::default()
        },
        _ => Stage {
            scene: picture(art!("hollow"), 320),
            sprites: picture(art!("sprites"), 320),
            walker: 12,
            fine: 1,
            lights: spots(&[(52, 118), (134, 131), (206, 122), (246, 135), (280, 121)]),
            ..Stage::default()
        },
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
    use crate::theme::SCENES;

    #[test]
    fn the_pictures_have_the_size_that_the_interface_cuts_them_by() {
        for name in SCENES {
            let s = stage(name);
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
        let s = stage("train");
        assert_eq!(s.passing.size().width, 320);
        assert!(s.passing_y as u32 + s.passing.size().height <= 180);
    }
}
