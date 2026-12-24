//! Signing in on Google's own page, in a window of its own. That window is another process, which
//! only lives as long as it is open: the player never loads a browser. The cookies come back
//! through a pipe, and what the browser stored is deleted.

use std::{
    cell::RefCell,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

use webview2_com::{
    CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, GetCookiesCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK, CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2,
        ICoreWebView2_2, ICoreWebView2_13, ICoreWebView2Controller, ICoreWebView2CookieList,
        ICoreWebView2EnvironmentOptions,
    },
    NavigationCompletedEventHandler, SourceChangedEventHandler, take_pwstr,
};
use windows::{
    Win32::{
        Foundation::{COLORREF, E_POINTER, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
            Gdi::CreateSolidBrush,
        },
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
            LibraryLoader::GetModuleHandleW,
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, SetProcessDpiAwarenessContext},
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, Interface, PCWSTR, PWSTR, w},
};

use crate::{
    account::{can_sign, parse_cookies},
    catalog::MUSIC,
    error::{Error, Result},
    net::{host, usable_proxy},
    store::{Paths, Settings, read_json},
};

/// Google's sign-in for YouTube, which goes on to YouTube Music.
const START: &str = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";
const SIZE: (i32, i32) = (520, 720);

/// Opens the window and waits for it. The cookies of the account, or `Cancelled` when the user closed it.
pub fn ask(data: &Path) -> Result<String> {
    let shut = || Error::Refused("The sign-in window did not open. You can still sign in with a cookie.".into());
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--sign-in")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // It closes itself once this end is gone.
    let _leash = child.stdin.take();
    let mut cookies = String::new();
    child.stdout.take().ok_or_else(shut)?.read_to_string(&mut cookies)?;
    let ended = child.wait()?;
    forget(data);
    if !ended.success() {
        return Err(shut());
    }
    if cookies.is_empty() { Err(Error::Cancelled) } else { Ok(cookies) }
}

/// Deletes what the browser stored. It lets go of its files a moment after its window closed.
fn forget(data: &Path) {
    let folder = data.join("sign-in");
    for _ in 0..50 {
        if !folder.exists() || std::fs::remove_dir_all(&folder).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    crate::log::line("the sign-in window's files are still there");
}

/// Whether the page that is open is YouTube Music itself, which ends the way through the sign-in.
fn arrived(url: &str) -> bool {
    url.strip_prefix(MUSIC).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

thread_local!(static VIEW: RefCell<Option<ICoreWebView2Controller>> = const { RefCell::new(None) });

/// The other process: shows the page, writes the cookies to the pipe, and ends.
pub fn window() -> windows::core::Result<()> {
    std::thread::spawn(|| {
        let _ = std::io::stdin().read_to_end(&mut vec![]);
        std::process::exit(0);
    });
    let paths = Paths::from_env();
    forget(&paths.data);
    let settings: Settings = read_json(&paths.settings());
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let window = open_window()?;
        let view = open_view(window, &paths.data.join("sign-in"), usable_proxy(&settings.proxy).0)?;
        let page = view.CoreWebView2()?;
        if let Ok(p) = page.cast::<ICoreWebView2_13>().and_then(|p| p.Profile()) {
            let _ = p.SetPreferredColorScheme(COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK);
        }
        let s = page.Settings()?;
        s.SetAreDevToolsEnabled(false)?;
        s.SetIsStatusBarEnabled(false)?;
        let mut token = 0;
        let moved = SourceChangedEventHandler::create(Box::new(move |page, _| {
            // Whose page it is, where a browser would show it.
            let title = format!("{} – Sign in to Nadavoria", host(&address(page.as_ref())));
            SetWindowTextW(window, &HSTRING::from(title))
        }));
        page.add_SourceChanged(&moved, &mut token)?;
        let done = NavigationCompletedEventHandler::create(Box::new(move |page, _| match page {
            Some(page) if arrived(&address(Some(&page))) => hand_over(&page, window),
            _ => Ok(()),
        }));
        page.add_NavigationCompleted(&done, &mut token)?;
        page.Navigate(&HSTRING::from(START))?;
        VIEW.set(Some(view));
        fit(window);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        if let Some(view) = VIEW.take() {
            let _ = view.Close();
        }
    }
    Ok(())
}

fn address(page: Option<&ICoreWebView2>) -> String {
    let mut url = PWSTR::null();
    match page {
        Some(page) if unsafe { page.Source(&mut url) }.is_ok() => take_pwstr(url),
        _ => String::new(),
    }
}

fn hand_over(page: &ICoreWebView2, window: HWND) -> windows::core::Result<()> {
    let got = GetCookiesCompletedHandler::create(Box::new(move |_, list| {
        let line = list.map(|l| line(&l)).transpose()?.unwrap_or_default();
        if can_sign(&parse_cookies(&line)) {
            let _ = std::io::stdout().write_all(line.as_bytes());
            unsafe { DestroyWindow(window)? };
        }
        Ok(())
    }));
    unsafe { page.cast::<ICoreWebView2_2>()?.CookieManager()?.GetCookies(&HSTRING::from(MUSIC), &got) }
}

fn line(list: &ICoreWebView2CookieList) -> windows::core::Result<String> {
    let mut all = vec![];
    unsafe {
        let mut n = 0;
        list.Count(&mut n)?;
        for i in 0..n {
            let c = list.GetValueAtIndex(i)?;
            let (mut name, mut value) = (PWSTR::null(), PWSTR::null());
            c.Name(&mut name)?;
            c.Value(&mut value)?;
            all.push(format!("{}={}", take_pwstr(name), take_pwstr(value)));
        }
    }
    Ok(all.join("; "))
}

/// In the middle of the window it was asked for in.
unsafe fn open_window() -> windows::core::Result<HWND> {
    unsafe {
        let module = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: module,
            hIcon: LoadIconW(Some(module), PCWSTR(std::ptr::without_provenance(1))).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: CreateSolidBrush(COLORREF(0x001c0d17)),
            lpszClassName: w!("NadavoriaSignIn"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let mut under = RECT::default();
        let _ = GetWindowRect(GetForegroundWindow(), &mut under);
        let dpi = GetDpiForSystem() as i32;
        let (w, h) = (SIZE.0 * dpi / 96, SIZE.1 * dpi / 96);
        let (x, y) = ((under.left + under.right - w) / 2, (under.top + under.bottom - h) / 2);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class.lpszClassName,
            w!("Sign in to Nadavoria"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            x.max(0),
            y.max(0),
            w,
            h,
            None,
            None,
            Some(module),
            None,
        )?;
        let dark = 1i32;
        let _ = DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
        let _ = SetForegroundWindow(window);
        Ok(window)
    }
}

fn open_view(window: HWND, folder: &Path, proxy: Option<&str>) -> windows::core::Result<ICoreWebView2Controller> {
    let failed = |_| windows::core::Error::from(E_POINTER);
    let folder = HSTRING::from(folder);
    let options = CoreWebView2EnvironmentOptions::default();
    if let Some(p) = proxy {
        unsafe { options.set_additional_browser_arguments(format!("--proxy-server=\"{p}\"")) };
    }
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |h| unsafe {
            CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, &options, &h)
                .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |r, made| r.map(|()| drop(tx.send(made)))),
    )
    .map_err(failed)?;
    let environment = rx.recv().ok().flatten().ok_or(E_POINTER)?;
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |h| unsafe {
            environment.CreateCoreWebView2Controller(window, &h).map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |r, made| r.map(|()| drop(tx.send(made)))),
    )
    .map_err(failed)?;
    Ok(rx.recv().ok().flatten().ok_or(E_POINTER)?)
}

fn fit(window: HWND) {
    VIEW.with_borrow(|v| {
        if let Some(v) = v {
            let mut r = RECT::default();
            unsafe {
                let _ = GetClientRect(window, &mut r);
                let _ = v.SetBounds(r);
                let _ = v.SetIsVisible(true);
            }
        }
    });
}

unsafe extern "system" fn on_message(window: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_SIZE => fit(window),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(window, m, w, l) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_youtube_music_itself_gives_cookies() {
        for (url, yes) in [
            ("https://music.youtube.com", true),
            ("https://music.youtube.com/?cbrd=1", true),
            ("https://music.youtube.com.evil.test/", false),
            ("https://accounts.google.com/?continue=https://music.youtube.com/", false),
            ("http://music.youtube.com/", false),
            ("", false),
        ] {
            assert_eq!(arrived(url), yes, "{url}");
        }
    }

    #[test]
    fn what_the_browser_stored_is_deleted() {
        let data = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(data.path().join("sign-in/EBWebView")).unwrap();
        std::fs::write(data.path().join("sign-in/EBWebView/Cookies"), "x").unwrap();
        std::fs::write(data.path().join("session.json"), "{}").unwrap();
        forget(data.path());
        assert!(!data.path().join("sign-in").exists() && data.path().join("session.json").exists());
    }
}
