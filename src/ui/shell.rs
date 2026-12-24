//! What Windows shows of the app outside its window: media keys and flyout, tray, one instance.

use std::{ffi::c_void, path::PathBuf, time::Duration};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection,
};

use super::images;
use crate::{log, player::Snapshot, theme::Rgba};

/// How far the flyout's clock may drift from the player's.
const DRIFT_S: f64 = 2.0;
/// What a media key without a distance skips.
const SEEK_S: f64 = 10.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Toggle,
    Next,
    Previous,
    /// To a second of the track.
    Seek(f64),
}

/// What a media key or the media flyout asks of the player.
pub fn action(e: &MediaControlEvent, s: &Snapshot) -> Option<Action> {
    let by = |d: &SeekDirection, far: f64| {
        let to = if matches!(d, SeekDirection::Forward) { s.position_s + far } else { s.position_s - far };
        Some(Action::Seek(to.max(0.0)))
    };
    match e {
        MediaControlEvent::Toggle => Some(Action::Toggle),
        MediaControlEvent::Play => (!s.playing).then_some(Action::Toggle),
        MediaControlEvent::Pause | MediaControlEvent::Stop => s.playing.then_some(Action::Toggle),
        MediaControlEvent::Next => Some(Action::Next),
        MediaControlEvent::Previous => Some(Action::Previous),
        MediaControlEvent::SetPosition(p) => Some(Action::Seek(p.0.as_secs_f64())),
        MediaControlEvent::Seek(d) => by(d, SEEK_S),
        MediaControlEvent::SeekBy(d, far) => by(d, far.as_secs_f64()),
        _ => None,
    }
}

/// The media keys and the flyout of Windows, tied to the window even while it is hidden.
pub struct Media {
    /// `None` when Windows gave none; asking again would not help.
    controls: Option<MediaControls>,
    track: (String, u64),
    playing: Option<bool>,
    /// The position told last, and when.
    clock: (f64, std::time::Instant),
}

impl Media {
    /// `None` until the window exists.
    pub fn new(window: &slint::Window, on: impl Fn(MediaControlEvent) + Send + 'static) -> Option<Media> {
        let hwnd = hwnd(window)?;
        let config = PlatformConfig { display_name: "Nadavoria", dbus_name: "nadavoria", hwnd: Some(hwnd) };
        let made = MediaControls::new(config).and_then(|mut c| c.attach(on).map(|()| c));
        let controls = made.inspect_err(|e| log::line(&format!("no media keys: {e:?}"))).ok();
        Some(Media { controls, track: Default::default(), playing: None, clock: (0.0, std::time::Instant::now()) })
    }

    pub fn show(&mut self, s: &Snapshot) {
        let Some(controls) = &mut self.controls else { return };
        let Some(t) = &s.track else {
            if self.playing.take().is_some() {
                let _ = controls.set_playback(MediaPlayback::Stopped);
            }
            return;
        };
        let track = (t.video_id.clone(), s.duration_s as u64);
        if self.track != track {
            let cover = images::sized(&t.thumb, 300);
            let data = MediaMetadata {
                title: Some(&t.title),
                album: Some(&t.album),
                artist: Some(&t.artist),
                cover_url: Some(cover.as_str()).filter(|c| c.starts_with("https://")),
                duration: Some(Duration::from_secs(track.1)),
            };
            if let Err(e) = controls.set_metadata(data) {
                log::line(&format!("media flyout: {e:?}"));
            }
            self.track = track;
            self.playing = None;
        }
        let told = self.clock.0 + if s.playing { self.clock.1.elapsed().as_secs_f64() } else { 0.0 };
        if self.playing != Some(s.playing) || (told - s.position_s).abs() > DRIFT_S {
            let progress = Some(MediaPosition(Duration::try_from_secs_f64(s.position_s).unwrap_or_default()));
            let state =
                if s.playing { MediaPlayback::Playing { progress } } else { MediaPlayback::Paused { progress } };
            let _ = controls.set_playback(state);
            self.playing = Some(s.playing);
            self.clock = (s.position_s, std::time::Instant::now());
        }
    }
}

pub fn hwnd(window: &slint::Window) -> Option<*mut c_void> {
    match window.window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get() as *mut c_void),
        _ => None,
    }
}

pub fn icon() -> slint::Image {
    slint::Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        include_bytes!("../../assets/logo/icons/icon-64.rgba"),
        64,
        64,
    ))
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetForegroundWindow(window: *mut c_void) -> i32;
    fn AllowSetForegroundWindow(process: u32) -> i32;
    fn GetUpdateRect(window: *mut c_void, rect: *mut c_void, erase: i32) -> i32;
    fn SystemParametersInfoW(what: u32, n: u32, out: *mut c_void, change: u32) -> i32;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(window: *mut c_void, what: u32, value: *const c_void, size: u32) -> i32;
}

/// Gives the title bar a colour. Windows 10 does not know how, and leaves it as it is.
pub fn title_bar(window: &slint::Window, ground: Rgba, ink: Rgba) {
    const CAPTION_COLOR: u32 = 35;
    const TEXT_COLOR: u32 = 36;
    let Some(h) = hwnd(window) else { return };
    for (what, [r, g, b, _]) in [(CAPTION_COLOR, ground), (TEXT_COLOR, ink)] {
        let color = u32::from_le_bytes([r, g, b, 0]);
        unsafe { DwmSetWindowAttribute(h, what, (&raw const color).cast(), 4) };
    }
}

/// Keeps a window off the screen while it counts as shown. Windows shows one that has not painted
/// yet as a white sheet.
pub fn cloak(window: &slint::Window, on: bool) {
    const CLOAK: u32 = 13;
    let Some(h) = hwnd(window) else { return };
    let on = i32::from(on);
    unsafe { DwmSetWindowAttribute(h, CLOAK, (&raw const on).cast(), 4) };
}

/// Whether the window has painted all that Windows asked for.
pub fn painted(window: &slint::Window) -> bool {
    hwnd(window).is_none_or(|h| unsafe { GetUpdateRect(h, std::ptr::null_mut(), 0) } == 0)
}

/// Whether the user switched Windows' animation effects off.
pub fn still() -> bool {
    const GET_CLIENT_AREA_ANIMATION: u32 = 0x1042;
    let mut on = 1i32;
    let ok = unsafe { SystemParametersInfoW(GET_CLIENT_AREA_ANIMATION, 0, (&raw mut on).cast(), 0) };
    ok != 0 && on == 0
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(security: *const c_void, own: i32, name: *const u16) -> *mut c_void;
    fn CreateEventW(security: *const c_void, manual: i32, set: i32, name: *const u16) -> *mut c_void;
    fn SetEvent(event: *mut c_void) -> i32;
    fn WaitForSingleObject(handle: *mut c_void, ms: u32) -> u32;
    fn OpenProcess(access: u32, inherit: i32, process: u32) -> *mut c_void;
    fn GetLastError() -> u32;
}

/// Lets the user choose a folder. `owner` is the window to lie on; blocks, so not for its thread.
pub fn choose_folder(owner: usize) -> Option<PathBuf> {
    use windows::Win32::{
        Foundation::HWND,
        System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx},
        UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH},
    };
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        // Closed without a choice is an error, too.
        d.Show(Some(HWND(owner as *mut c_void))).ok()?;
        let path = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        Some(PathBuf::from(webview2_com::take_pwstr(path)))
    }
}

/// Starts another one of this program, which waits until this one has ended.
pub fn start_again() -> std::io::Result<()> {
    let me = std::process::id().to_string();
    std::process::Command::new(std::env::current_exe()?).args(["--after", &me]).spawn().map(drop)
}

pub fn wait_for(process: u32) {
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const LONG_ENOUGH_MS: u32 = 15_000;
    unsafe {
        let p = OpenProcess(SYNCHRONIZE, 0, process);
        if !p.is_null() {
            WaitForSingleObject(p, LONG_ENOUGH_MS);
        }
    }
}

pub fn raise(window: &slint::Window) {
    window.set_minimized(false);
    if let Some(h) = hwnd(window) {
        unsafe { SetForegroundWindow(h) };
    }
}

/// `false` when the app runs already: that one is asked to show its window. Otherwise `show` is
/// called, on a thread of its own, whenever another start asks.
pub fn first_instance(show: impl Fn() + Send + 'static) -> bool {
    const ALREADY_EXISTS: u32 = 183;
    const ANY_PROCESS: u32 = u32::MAX;
    const FOREVER: u32 = u32::MAX;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (mutex, event) = (wide("Local\\Nadavoria"), wide("Local\\Nadavoria.Show"));
    // Both handles stay open until the process ends.
    unsafe {
        let one = CreateMutexW(std::ptr::null(), 0, mutex.as_ptr());
        let running = !one.is_null() && GetLastError() == ALREADY_EXISTS;
        let event = CreateEventW(std::ptr::null(), 0, 0, event.as_ptr());
        if running {
            // Windows lets only the program the user just started hand over the foreground.
            AllowSetForegroundWindow(ANY_PROCESS);
            SetEvent(event);
            return false;
        }
        if !event.is_null() {
            let event = event as usize;
            std::thread::spawn(move || {
                while WaitForSingleObject(event as *mut c_void, FOREVER) == 0 {
                    show();
                }
            });
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn media_event_maps_to_player() {
        use Action::*;
        use MediaControlEvent as E;
        use souvlaki::{MediaPosition, SeekDirection::*};
        let on = Snapshot { playing: true, position_s: 20.0, ..Snapshot::default() };
        let off = Snapshot { playing: false, ..on.clone() };
        let s = Duration::from_secs;
        for (e, playing, paused) in [
            (E::Toggle, Some(Toggle), Some(Toggle)),
            (E::Play, None, Some(Toggle)),
            (E::Pause, Some(Toggle), None),
            (E::Stop, Some(Toggle), None),
            (E::Next, Some(Next), Some(Next)),
            (E::Previous, Some(Previous), Some(Previous)),
            (E::SetPosition(MediaPosition(s(90))), Some(Seek(90.0)), Some(Seek(90.0))),
            (E::SeekBy(Forward, s(7)), Some(Seek(27.0)), Some(Seek(27.0))),
            (E::SeekBy(Backward, s(30)), Some(Seek(0.0)), Some(Seek(0.0))),
            (E::Seek(Backward), Some(Seek(10.0)), Some(Seek(10.0))),
            (E::Raise, None, None),
        ] {
            assert_eq!((action(&e, &on), action(&e, &off)), (playing, paused), "{e:?}");
        }
    }
}
