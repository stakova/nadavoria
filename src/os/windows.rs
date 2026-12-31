//! Windows' side of `os`: its data protection, the sign-in windows (`browser`) and its file manager.

use std::{
    io::{Read, Write},
    path::Path,
};

use windows::Win32::{
    Foundation::{HLOCAL, LocalFree},
    Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData},
    UI::WindowsAndMessaging::DestroyWindow,
};

use super::{Playing, Site};
use crate::{
    browser,
    error::{Error, Result},
    net::usable_proxy,
    signin,
    spotify::{self, SESSION, SITE, START},
    store::{Paths, Settings, read_json},
};

/// Sealed with the data protection of this user, so no other account can use it.
pub fn seal(plain: &[u8]) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: plain.len() as u32, pbData: plain.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    let opened = unsafe {
        CryptProtectData(&input, windows::core::PWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
    };
    opened.map_err(|e| Error::Refused(format!("The sign-in could not be kept: {e}")))?;
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe { LocalFree(Some(HLOCAL(out.pbData as *mut core::ffi::c_void))) };
    Ok(bytes)
}

/// What was sealed, when this Windows user opens it.
pub fn unseal(sealed: &[u8]) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: sealed.len() as u32, pbData: sealed.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    let opened = unsafe { CryptUnprotectData(&input, None, None, None, None, 0, &mut out) };
    opened.map_err(|_| Error::Refused("The saved sign-in did not open. Sign in again.".into()))?;
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe { LocalFree(Some(HLOCAL(out.pbData as *mut core::ffi::c_void))) };
    Ok(bytes)
}

/// Opens the site's sign-in and waits for its cookies; `Cancelled` when it was closed.
pub fn sign_in(site: Site, data: &Path) -> Result<String> {
    if site == Site::YouTube {
        return signin::ask(data, false);
    }
    let shut = || Error::Refused("Spotify's sign-in window did not open.".into());
    let mut child = browser::child("--spotify-sign-in")?;
    let _leash = child.stdin.take();
    let mut said = String::new();
    child.stdout.take().ok_or_else(shut)?.read_to_string(&mut said)?;
    if !child.wait()?.success() {
        return Err(shut());
    }
    let cookie = said.trim().to_owned();
    if cookie.is_empty() { Err(Error::Cancelled) } else { Ok(cookie) }
}

/// The other process that signs in to Spotify: hands the `sp_dc` cookie over the pipe, and ends.
pub fn spotify_window() -> windows::core::Result<()> {
    let paths = Paths::from_env();
    let settings: Settings = read_json(&paths.settings());
    browser::sign_in(START, &paths.data.join(spotify::FOLDER), usable_proxy(&settings.proxy).0, true, |page, window| {
        if !browser::address(Some(page)).starts_with(SITE) {
            return Ok(());
        }
        browser::cookies(page, SITE, move |all| {
            let cookie = all.iter().find(|(name, value)| name == SESSION && !value.is_empty()).map(|(_, v)| v.clone());
            if let Some(value) = cookie {
                let _ = std::io::stdout().write_all(value.as_bytes());
                let _ = unsafe { DestroyWindow(window) };
            }
        })
    })
}

/// Deletes what the sign-in's browser kept. `false` when something is left.
pub fn forget(site: Site, data: &Path) -> bool {
    browser::forget(&data.join(match site {
        Site::YouTube => signin::FOLDER,
        Site::Spotify => spotify::FOLDER,
    }))
}

/// Shows a page or a folder in the program that is for it.
pub fn open(what: &str) -> std::io::Result<()> {
    std::process::Command::new("explorer.exe").arg(what).spawn().map(drop)
}

/// Keeps a picture among the user's own and shows it there. Says where it is.
pub fn keep_picture(name: &str, png: &[u8]) -> Result<String> {
    use windows::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Pictures, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    };
    // Whoever tries the app with another folder has the pictures there, too.
    let tried = std::env::var_os("NADA_DATA").map(std::path::PathBuf::from);
    let folder = match &tried {
        Some(data) => data.join("pictures"),
        None => unsafe {
            let path = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None)
                .map_err(|e| Error::Refused(e.message()))?;
            let folder = path.to_string().map(std::path::PathBuf::from);
            CoTaskMemFree(Some(path.as_ptr().cast()));
            folder.map_err(|_| Error::Refused("The Pictures folder has no readable name.".into()))?
        }
        .join("Nadavoria"),
    };
    let file = folder.join(name);
    crate::store::write(&file, png)?;
    if tried.is_none() {
        use std::os::windows::process::CommandExt;
        // Explorer wants these quotes just so.
        let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", file.display())).spawn();
    }
    Ok(format!("Saved in {}.", folder.display()))
}

/// How many minutes the clock here is ahead of UTC.
pub fn utc_offset() -> i32 {
    use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    // 2 while it is summer time; Windows has no name for the constant here.
    const DAYLIGHT: u32 = 2;
    let mut zone = TIME_ZONE_INFORMATION::default();
    let now = unsafe { GetTimeZoneInformation(&mut zone) };
    -(zone.Bias + if now == DAYLIGHT { zone.DaylightBias } else { zone.StandardBias })
}

/// A desktop has no home screen to leave for.
pub fn background() {}

/// Lets a link of this scheme open this program, for this Windows user.
pub fn take_links() {
    use windows::{
        Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW},
        core::HSTRING,
    };
    let Ok(exe) = std::env::current_exe() else { return };
    let set = |key: &str, name: &str, value: &str| {
        let wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
        let (key, name) = (HSTRING::from(format!("Software\\Classes\\nadavoria{key}")), HSTRING::from(name));
        let size = (wide.len() * 2) as u32;
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, Some(wide.as_ptr().cast()), size) }
    };
    let _ = set("", "", "Nadavoria").ok();
    let _ = set("", "URL Protocol", "").ok();
    let done = set("\\shell\\open\\command", "", &format!("\"{}\" \"%1\"", exe.display()));
    if let Err(e) = done.ok() {
        crate::log::line(&format!("invites do not open the app: {e}"));
    }
}

// What a phone's interface tells its system; in a window of the desktop, to look at it, nobody listens.
pub fn show(_playing: &Playing) {}

pub fn cover(_picture: Option<(&[u8], u32, u32)>) {}

pub fn hide() {}

pub fn awake(_on: bool) {}

pub fn share(_text: &str) {}

/// Waits until the screen takes its next picture that is at least `least` after `last`.
pub fn beat(last: std::time::Instant, least: std::time::Duration) {
    use std::time::Duration;
    use windows::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmFlush, DwmGetCompositionTimingInfo};
    let mut info = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    let known = unsafe { DwmGetCompositionTimingInfo(Default::default(), &mut info) }.is_ok();
    let rate = info.rateRefresh;
    let one = if known && rate.uiNumerator >= 20 * rate.uiDenominator && rate.uiDenominator > 0 {
        rate.uiDenominator as f32 / rate.uiNumerator as f32
    } else {
        1.0 / 60.0
    };
    let pictures = (least.as_secs_f32() / one - 0.1).ceil().max(1.0);
    // Half of one before it, for the last wait ends with the picture itself.
    let until = last + Duration::from_secs_f32(one * (pictures - 0.5));
    loop {
        let began = std::time::Instant::now();
        // While the screen is off it does not wait.
        if unsafe { DwmFlush() }.is_err() || began.elapsed() < Duration::from_micros(100) {
            std::thread::sleep(Duration::from_millis(2));
        }
        if std::time::Instant::now() >= until {
            return;
        }
    }
}
