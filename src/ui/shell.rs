//! What Windows shows of the app outside its window: media keys and flyout, tray, one instance.

use std::{
    ffi::c_void,
    path::PathBuf,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed},
    },
    time::Duration,
};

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
    fn GetAsyncKeyState(key: i32) -> i16;
    fn GetUpdateRect(window: *mut c_void, rect: *mut c_void, erase: i32) -> i32;
    fn SystemParametersInfoW(what: u32, n: u32, out: *mut c_void, change: u32) -> i32;
    fn SetWinEventHook(
        first: u32,
        last: u32,
        module: *mut c_void,
        hear: unsafe extern "system" fn(*mut c_void, u32, *mut c_void, i32, i32, u32, u32),
        process: u32,
        thread: u32,
        flags: u32,
    ) -> *mut c_void;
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

/// The window has no title bar of its own: what it shows reaches up to its edge.
static BARE: AtomicBool = AtomicBool::new(false);
/// The three buttons that lie there instead, before scaling. As in `ui/recap.slint`.
const BUTTONS: i32 = 3 * 46;

/// How high the title bar is, and the part of it that lies off the screen when the window is maximised.
fn bar_of(h: windows::Win32::Foundation::HWND) -> (i32, i32) {
    use windows::Win32::UI::{HiDpi::*, WindowsAndMessaging::*};
    unsafe {
        let of = |what| GetSystemMetricsForDpi(what, GetDpiForWindow(h));
        (of(SM_CYCAPTION), of(SM_CYSIZEFRAME) + of(SM_CXPADDEDBORDER))
    }
}

/// How much of the window's upper end was the title bar, 0 while it still has one.
pub fn bar(window: &slint::Window) -> i32 {
    let Some(h) = hwnd(window).filter(|_| BARE.load(Relaxed)) else { return 0 };
    let h = windows::Win32::Foundation::HWND(h);
    let (bar, edge) = bar_of(h);
    if unsafe { windows::Win32::UI::WindowsAndMessaging::IsZoomed(h) }.as_bool() { bar } else { bar + edge }
}

/// Takes the title bar away, or gives it back. The window still moves, snaps and grows by its upper end.
pub fn bare(window: &slint::Window, on: bool) {
    use windows::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::ScreenToClient,
        UI::WindowsAndMessaging::*,
    };
    static WINITS: AtomicIsize = AtomicIsize::new(0);
    unsafe extern "system" fn hear(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        // SAFETY: this only runs once the window's own procedure is kept in `WINITS`, and Windows gives what the
        // message is said to have.
        unsafe {
            type Hears = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;
            let own = Some(std::mem::transmute::<isize, Hears>(WINITS.load(Relaxed)));
            let bare = BARE.load(Relaxed) && !IsIconic(h).as_bool();
            if bare && m == WM_NCCALCSIZE && wp.0 != 0 {
                let p = lp.0 as *mut NCCALCSIZE_PARAMS;
                let top = (*p).rgrc[0].top;
                let r = CallWindowProcW(own, h, m, wp, lp);
                (*p).rgrc[0].top = top + if IsZoomed(h).as_bool() { bar_of(h).1 } else { 0 };
                return r;
            }
            let r = CallWindowProcW(own, h, m, wp, lp);
            if bare && m == WM_NCHITTEST && r.0 == HTCLIENT as isize {
                let mut at = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
                let mut all = RECT::default();
                let _ = (ScreenToClient(h, &mut at), GetClientRect(h, &mut all));
                let ((bar, edge), large) = (bar_of(h), IsZoomed(h).as_bool());
                let buttons = BUTTONS * windows::Win32::UI::HiDpi::GetDpiForWindow(h) as i32 / 96;
                if !large && at.y < edge {
                    return LRESULT(HTTOP as isize);
                }
                if at.y < bar + if large { 0 } else { edge } && at.x < all.right - buttons {
                    return LRESULT(HTCAPTION as isize);
                }
            }
            r
        }
    }
    let Some(h) = hwnd(window).map(HWND) else { return };
    unsafe {
        let own = GetWindowLongPtrW(h, GWLP_WNDPROC);
        let ours = hear as *const () as isize;
        if on && own != ours {
            if own == 0 {
                return;
            }
            WINITS.store(own, Relaxed);
            SetWindowLongPtrW(h, GWLP_WNDPROC, ours);
        }
        BARE.store(on, Relaxed);
        let same = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        let _ = SetWindowPos(h, None, 0, 0, 0, 0, same);
    }
}

/// A button of the title bar: 0 minimises, 1 maximises or not, 2 closes.
pub fn press(window: &slint::Window, what: i32) {
    use windows::Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::*,
    };
    let Some(h) = hwnd(window).map(HWND) else { return };
    unsafe {
        let what = match what {
            0 => SC_MINIMIZE,
            1 if IsZoomed(h).as_bool() => SC_RESTORE,
            1 => SC_MAXIMIZE,
            _ => SC_CLOSE,
        };
        let _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(what as usize), LPARAM(0));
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

/// Calls `open` for a right click on the tray's symbol, in place of Windows' own menu. `false`
/// when the symbol's window is not found: then that menu stays.
pub fn on_tray_menu(open: fn()) -> bool {
    use windows::{
        Win32::{
            Foundation::{HWND, LPARAM, LRESULT, WPARAM},
            UI::WindowsAndMessaging::*,
        },
        core::w,
    };
    // Slint's `items/system_tray/windows.rs`.
    const FROM_SYMBOL: u32 = WM_APP + 1;
    static OPEN: OnceLock<fn()> = OnceLock::new();
    static SLINTS: OnceLock<isize> = OnceLock::new();
    unsafe extern "system" fn hear(window: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if m == FROM_SYMBOL && matches!(lp.0 as u32 & 0xffff, WM_RBUTTONUP | WM_CONTEXTMENU) {
            OPEN.get().into_iter().for_each(|open| open());
            return LRESULT(0);
        }
        // SAFETY: this only runs once the window's own procedure is kept in `SLINTS`.
        unsafe {
            let own = SLINTS.get().map(|p| {
                std::mem::transmute::<isize, unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>(*p)
            });
            CallWindowProcW(own, window, m, wp, lp)
        }
    }
    unsafe {
        let mut window = HWND::default();
        loop {
            window = match FindWindowExW(None, Some(window), w!("SlintSystemTrayWindow"), None) {
                Ok(w) if !w.is_invalid() => w,
                _ => return false,
            };
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            if process == std::process::id() {
                break;
            }
        }
        let own = GetWindowLongPtrW(window, GWLP_WNDPROC);
        if own == 0 || SLINTS.set(own).is_err() || OPEN.set(open).is_err() {
            return false;
        }
        SetWindowLongPtrW(window, GWLP_WNDPROC, hear as *const () as isize) != 0
    }
}

/// Where the pointer is, in pixels of the whole desktop.
pub fn pointer() -> (i32, i32) {
    let mut p = Default::default();
    let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// The upper left corner of a menu that opens upwards from `at`, wholly inside `area`
/// (left, top, right, bottom).
fn menu_corner(at: (i32, i32), size: (i32, i32), area: (i32, i32, i32, i32)) -> (i32, i32) {
    let into = |v: i32, from: i32, to: i32| v.min(to).max(from);
    (into(at.0, area.0, area.2 - size.0), into(at.1 - size.1, area.1, area.3 - size.1))
}

/// Puts a menu beside the pointer, with round corners and no button in the taskbar.
pub fn place_menu(window: &slint::Window, at: (i32, i32)) {
    use windows::Win32::{
        Foundation::{HWND, POINT},
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
    };
    const GAP: i32 = 8;
    let Some(h) = hwnd(window) else { return };
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        overlay(HWND(h), 0);
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT { x: at.0, y: at.1 }, MONITOR_DEFAULTTONEAREST), &mut m);
    }
    let (size, a) = (window.size(), m.rcWork);
    let area = (a.left + GAP, a.top + GAP, a.right - GAP, a.bottom - GAP);
    let (x, y) = menu_corner(at, (size.width as i32, size.height as i32), area);
    window.set_position(slint::PhysicalPosition::new(x, y));
}

/// Left, top, width, height in pixels of the whole desktop.
pub type Area = [i32; 4];

/// Where a window lies after it was dragged by `(dx, dy)`: by its edges (-1 left or top, 1 right or
/// bottom), or as a whole when that is `(0, 0)`. An edge stops at the `least` size.
fn dragged([x, y, w, h]: Area, edge: (i32, i32), (dx, dy): (i32, i32), least: (i32, i32)) -> Area {
    if edge == (0, 0) {
        return [x + dx, y + dy, w, h];
    }
    let side = |at: i32, long: i32, edge: i32, by: i32, least: i32| match edge {
        -1 => (at + long - (long - by).max(least), (long - by).max(least)),
        1 => (at, (long + by).max(least)),
        _ => (at, long),
    };
    let ((x, w), (y, h)) = (side(x, w, edge.0, dx, least.0), side(y, h, edge.1, dy, least.1));
    [x, y, w, h]
}

/// The nearest place wholly on the screen; that may have become a smaller one.
fn on_screen([x, y, w, h]: Area, [left, top, wide, high]: Area) -> Area {
    let (w, h) = (w.min(wide), h.min(high));
    [x.clamp(left, left + wide - w), y.clamp(top, top + high - h), w, h]
}

/// A window that is held with the mouse: where both were when that began.
#[derive(Clone, Copy)]
pub struct Held {
    area: Area,
    pointer: (i32, i32),
    edge: (i32, i32),
}

pub fn hold(window: &slint::Window, edge: (i32, i32)) -> Held {
    let (at, size) = (window.position(), window.size());
    Held { area: [at.x, at.y, size.width as i32, size.height as i32], pointer: pointer(), edge }
}

/// Where a held window belongs now. `least` is its smallest size before scaling.
pub fn pulled(held: Held, scale: f32, least: (f32, f32)) -> Area {
    let (now, then) = (pointer(), held.pointer);
    let least = ((least.0 * scale).ceil() as i32, (least.1 * scale).ceil() as i32);
    dragged(held.area, held.edge, (now.0 - then.0, now.1 - then.1), least)
}

pub fn put(window: *mut c_void, [x, y, w, h]: Area) {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos},
    };
    let _ = unsafe { SetWindowPos(HWND(window), None, x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER) };
}

/// Makes a window one that clicks do not bring to the front, so that a game keeps the keyboard, and
/// lays it where it was, or at the lower right when it is new.
pub fn float(window: &slint::Window, was: Option<Area>) {
    use windows::Win32::{
        Foundation::{HWND, POINT},
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
        UI::WindowsAndMessaging::WS_EX_NOACTIVATE,
    };
    const GAP: i32 = 24;
    let Some(h) = hwnd(window) else { return };
    overlay(HWND(h), WS_EX_NOACTIVATE.0);
    let near = was.map_or_else(pointer, |[x, y, w, h]| (x + w / 2, y + h / 2));
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT { x: near.0, y: near.1 }, MONITOR_DEFAULTTONEAREST), &mut m);
    }
    let (all, free, size) = (m.rcMonitor, m.rcWork, window.size());
    let (w, high) = (size.width as i32, size.height as i32);
    let area = was.unwrap_or([free.right - w - GAP, free.bottom - high - GAP, w, high]);
    put(h, on_screen(area, [all.left, all.top, all.right - all.left, all.bottom - all.top]));
}

/// No button in the taskbar, and round corners; `more` are other extended styles.
fn overlay(window: windows::Win32::Foundation::HWND, more: u32) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    const CORNERS: u32 = 33;
    let round = 2i32;
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) & !(WS_EX_APPWINDOW.0 as isize);
        SetWindowLongPtrW(window, GWL_EXSTYLE, style | (WS_EX_TOOLWINDOW.0 | more) as isize);
        DwmSetWindowAttribute(window.0, CORNERS, (&raw const round).cast(), 4);
    }
}

/// The window that has the keyboard, of any program.
pub fn front() -> usize {
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0 as usize
}

pub fn bring_front(window: usize) {
    unsafe { SetForegroundWindow(window as *mut c_void) };
}

/// Whether a mouse button is down with the pointer outside this window.
pub fn clicked_beside(window: &slint::Window) -> bool {
    let down = [1, 2].iter().any(|button| unsafe { GetAsyncKeyState(*button) } < 0);
    let ((x, y), at, size) = (pointer(), window.position(), window.size());
    let inside = (at.x..at.x + size.width as i32).contains(&x) && (at.y..at.y + size.height as i32).contains(&y);
    down && !inside
}

/// Whether the keyboard goes to this window.
pub fn in_front(window: &slint::Window) -> bool {
    hwnd(window).is_some_and(|h| h as usize == front())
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

/// `came` is called, on this thread, whenever a window of the app comes to the front: out of the tray, from the
/// taskbar, or from behind another. The thread needs an event loop.
pub fn on_front(came: fn()) {
    const FOREGROUND: u32 = 3;
    static CAME: OnceLock<fn()> = OnceLock::new();
    unsafe extern "system" fn hear(_: *mut c_void, _: u32, _: *mut c_void, _: i32, _: i32, _: u32, _: u32) {
        CAME.get().into_iter().for_each(|came| came());
    }
    if CAME.set(came).is_ok() {
        let me = std::process::id();
        // It stays until the process ends.
        let hook = unsafe { SetWinEventHook(FOREGROUND, FOREGROUND, std::ptr::null_mut(), hear, me, 0, 0) };
        if hook.is_null() {
            log::line("Windows does not tell when the window comes to the front");
        }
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
    fn a_held_window_moves_or_grows() {
        let at = [100, 100, 400, 200];
        let pull = |edge| dragged(at, edge, (30, -20), (240, 56));
        assert_eq!(pull((0, 0)), [130, 80, 400, 200], "as a whole");
        assert_eq!(pull((1, 1)), [100, 100, 430, 180], "by its lower right corner");
        assert_eq!(pull((-1, -1)), [130, 80, 370, 220], "by its upper left corner");
        assert_eq!(pull((0, -1)), [100, 80, 400, 220], "by its top");
        // The other edge stays where it is, however far the pointer goes.
        assert_eq!(dragged(at, (-1, -1), (900, 900), (240, 56)), [260, 244, 240, 56]);
        assert_eq!(dragged(at, (1, 1), (-900, -900), (240, 56)), [100, 100, 240, 56]);
    }

    #[test]
    fn a_window_comes_back_onto_a_screen() {
        let screen = [0, 0, 1920, 1080];
        assert_eq!(on_screen([500, 1000, 400, 80], screen), [500, 1000, 400, 80], "over the taskbar is fine");
        assert_eq!(on_screen([3000, -50, 400, 200], screen), [1520, 0, 400, 200]);
        assert_eq!(on_screen([-10, 0, 4000, 200], screen), [0, 0, 1920, 200]);
    }

    #[test]
    fn a_menu_stays_on_its_screen() {
        let screen = (0, 0, 1920, 1032);
        assert_eq!(menu_corner((500, 900), (200, 240), screen), (500, 660), "up and to the right");
        assert_eq!(menu_corner((1900, 1070), (200, 240), screen), (1720, 792), "clear of the taskbar");
        assert_eq!(menu_corner((-1900, 5), (200, 240), (-1920, 0, 0, 1080)), (-1900, 0), "a taskbar at the top");
    }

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
