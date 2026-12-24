//! The pictures of pixel-art themes, which `assets/pixel/draw.py` draws.

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// The scene behind everything, and the sprites. Both are small, and share their pixels when cloned.
#[derive(Clone, Default)]
pub struct Art {
    pub scene: Image,
    pub sprites: Image,
}

const WIDTH: usize = 320;

impl Art {
    pub fn new() -> Art {
        Art {
            scene: picture(include_bytes!("../../assets/pixel/hollow.px")),
            sprites: picture(include_bytes!("../../assets/pixel/sprites.px")),
        }
    }
}

/// Sixteen colours of four bytes, then two pixels to a byte.
fn picture(file: &[u8]) -> Image {
    let (colors, pixels) = file.split_at(16 * 4);
    let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(WIDTH as u32, (pixels.len() * 2 / WIDTH) as u32);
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

    #[test]
    fn the_pictures_have_the_size_that_the_interface_cuts_them_by() {
        let art = Art::new();
        let size = |i: &Image| (i.size().width, i.size().height);
        assert_eq!((size(&art.scene), size(&art.sprites)), ((320, 180), (320, 20)));
        let px = art.sprites.to_rgba8().unwrap();
        assert_eq!(px.as_slice()[0].a, 0, "nothing beside the sprout");
        assert!(px.as_slice()[..36].iter().any(|p| p.a == 255));
        assert!(art.scene.to_rgba8().unwrap().as_slice().iter().all(|p| p.a == 255));
    }
}
