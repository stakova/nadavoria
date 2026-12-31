//! The window's picture. The GPU paints it, by Skia: a phone's screen has too many pixels for one core. Where the
//! GPU cannot be had, the software renderer does, as on Windows.

use super::ndk::hardware_buffer_format::HardwareBufferFormat;
use super::ndk::native_window::{NativeWindow, Rect};
use i_slint_core::api::{PhysicalSize, PlatformError};
use i_slint_core::platform::Renderer;
use i_slint_core::renderer::RendererSealed;
use i_slint_renderer_skia::{SkiaRenderer, SkiaSharedContext};
use i_slint_renderer_software::{
    PremultipliedRgbaColor, RepaintBufferType, SoftwareRenderer, TargetPixel,
};
use raw_window_handle::{DisplayHandle, HandleError, HasDisplayHandle};
use std::cell::{Cell, RefCell};
use std::sync::Arc;

/// As it lies in the window: red in the lowest byte.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct Pixel(u32);

impl TargetPixel for Pixel {
    fn blend(&mut self, c: PremultipliedRgbaColor) {
        // Two of the four channels at a time.
        let keep = 256 - (c.alpha as u32 + (c.alpha >> 7) as u32);
        let (even, odd) = (self.0 & 0x00ff_00ff, (self.0 >> 8) & 0x00ff_00ff);
        let under = ((even * keep) >> 8 & 0x00ff_00ff) | ((odd * keep) & 0xff00_ff00);
        let over = u32::from_le_bytes([c.red, c.green, c.blue, c.alpha]);
        self.0 = under.wrapping_add(over) | 0xff00_0000;
    }
    fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Pixel(u32::from_le_bytes([r, g, b, 0xff]))
    }
}

#[derive(Default)]
struct Picture {
    pixels: Vec<Pixel>,
    size: (usize, usize),
    /// Android has not shown it yet, so all of it has to go to the window.
    new: bool,
}

/// Skia comes built with a newer libc++ than NDK 27 has, which lacks this one function of it; without it Android does
/// not load the app. Any hash will do: FNV-1a.
#[unsafe(export_name = "_ZNSt6__ndk113__hash_memoryEPKvm")]
unsafe extern "C" fn hash_memory(data: *const u8, len: usize) -> usize {
    let bytes = if len == 0 { &[] } else { unsafe { std::slice::from_raw_parts(data, len) } };
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)) as usize
}

struct Display;

impl HasDisplayHandle for Display {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::android())
    }
}

pub struct Screen {
    gpu: SkiaRenderer,
    cpu: SoftwareRenderer,
    /// The GPU failed once, and is not asked again.
    by_cpu: Cell<bool>,
    picture: RefCell<Picture>,
}

impl Screen {
    pub fn new() -> Screen {
        Screen {
            gpu: SkiaRenderer::default_opengl(&SkiaSharedContext::default()),
            cpu: SoftwareRenderer::new_with_repaint_buffer_type(RepaintBufferType::ReusedBuffer),
            by_cpu: Cell::new(false),
            picture: RefCell::default(),
        }
    }

    pub fn renderer(&self) -> &dyn Renderer {
        if self.by_cpu.get() { &self.cpu } else { &self.gpu }
    }

    /// Another window: it has nothing of the picture.
    pub fn open(&self, window: &NativeWindow) {
        self.picture.borrow_mut().new = true;
        if self.by_cpu.get() {
            return;
        }
        let size = PhysicalSize::new(window.width().max(0) as u32, window.height().max(0) as u32);
        if let Err(e) =
            self.gpu.set_window_handle(Arc::new(window.clone()), Arc::new(Display), size, None, false)
        {
            self.give_up(&e);
        }
    }

    fn give_up(&self, why: &PlatformError) {
        i_slint_core::debug_log!("The CPU paints, for the GPU does not: {why}");
        // The window takes no picture of the CPU's while the GPU holds it.
        let _ = self.gpu.suspend();
        self.by_cpu.set(true);
        self.picture.borrow_mut().new = true;
        if let Some(adapter) = RendererSealed::window_adapter(&self.gpu) {
            self.cpu.set_window_adapter(&adapter);
            adapter.request_redraw();
        }
    }

    /// Nothing moves now: gives back what Skia keeps of earlier pictures, which can be 80 MB.
    pub fn rest(&self) {
        if !self.by_cpu.get() {
            self.gpu.free_gpu_resources();
        }
    }

    /// Nobody sees it: gives its memory back.
    pub fn close(&self) {
        *self.picture.borrow_mut() = Picture::default();
        let _ = self.gpu.suspend();
    }

    pub fn paint(&self, window: &NativeWindow) -> Result<(), PlatformError> {
        if !self.by_cpu.get() {
            if let Err(e) = self.gpu.render() {
                self.give_up(&e);
            }
            return Ok(());
        }
        let fail = |e: std::io::Error| PlatformError::from(format!("the window took no picture: {e}"));
        let size = (window.width().max(0) as usize, window.height().max(0) as usize);
        if size.0 == 0 || size.1 == 0 {
            return Ok(());
        }
        let mut p = self.picture.borrow_mut();
        let p = &mut *p;
        if p.size != size || p.pixels.is_empty() {
            p.pixels = vec![Pixel(0xff00_0000); size.0 * size.1];
            (p.size, p.new) = (size, true);
        }
        self.cpu.set_repaint_buffer_type(if p.new {
            RepaintBufferType::NewBuffer
        } else {
            RepaintBufferType::ReusedBuffer
        });
        let changed = self.cpu.render(&mut p.pixels, size.0);
        let (at, extent) = (changed.bounding_box_origin(), changed.bounding_box_size());
        if !p.new && (extent.width == 0 || extent.height == 0) {
            return Ok(());
        }
        let mut dirty = Rect {
            left: at.x,
            top: at.y,
            right: at.x + extent.width as i32,
            bottom: at.y + extent.height as i32,
        };
        if p.new {
            window
                .set_buffers_geometry(0, 0, Some(HardwareBufferFormat::R8G8B8A8_UNORM))
                .map_err(fail)?;
            dirty = Rect { left: 0, top: 0, right: size.0 as i32, bottom: size.1 as i32 };
        }
        // Android makes `dirty` larger when its buffer is older than the last picture.
        let mut buffer = window.lock(Some(&mut dirty)).map_err(fail)?;
        let (stride, width, height) = (buffer.stride(), buffer.width(), buffer.height());
        let side = |v: i32, most: usize| (v.max(0) as usize).min(most);
        let (left, right) = (side(dirty.left, width.min(size.0)), side(dirty.right, width.min(size.0)));
        let (top, bottom) = (side(dirty.top, height.min(size.1)), side(dirty.bottom, height.min(size.1)));
        let to = buffer.bits().cast::<Pixel>();
        for y in top..bottom {
            let from = &p.pixels[y * size.0..][left..right.max(left)];
            // The row lies in the locked buffer, which has `stride` pixels to a row.
            unsafe { std::ptr::copy_nonoverlapping(from.as_ptr(), to.add(y * stride + left), from.len()) };
        }
        drop(buffer);
        p.new = false;
        Ok(())
    }
}
