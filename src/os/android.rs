//! Android's side of `os`: what Java does for it is in `bridge`.

use std::{fs, path::Path};

use super::Site;
use crate::{error::Result, spotify};

mod bridge;
pub use self::bridge::{awake, background, cover, hide, install, keep_picture, open, seal, share, show, unseal};

/// Opens the site's sign-in and waits for its cookies.
pub fn sign_in(site: Site, _data: &Path) -> Result<String> {
    bridge::sign_in(site)
}

/// How many minutes the clock here is ahead of UTC.
#[cfg(target_os = "android")]
pub fn utc_offset() -> i32 {
    let now = crate::innertube::unix_now() as libc::time_t;
    let mut here: libc::tm = unsafe { std::mem::zeroed() };
    let told = unsafe { libc::localtime_r(&now, &mut here) };
    if told.is_null() { 0 } else { (here.tm_gmtoff / 60) as i32 }
}

#[cfg(not(target_os = "android"))]
pub fn utc_offset() -> i32 {
    0
}

/// Deletes what the sign-in kept. `false` when something is left.
pub fn forget(site: Site, data: &Path) -> bool {
    bridge::forget(site);
    if site == Site::YouTube {
        return true;
    }
    let folder = data.join(spotify::FOLDER);
    let _ = fs::remove_dir_all(&folder);
    !folder.exists()
}

/// Waits until it is time for the next picture, at least `least` after `last`.
pub fn beat(last: std::time::Instant, least: std::time::Duration) {
    let one = std::time::Duration::from_micros(16_666);
    std::thread::sleep((last + least.max(one)).saturating_duration_since(std::time::Instant::now()));
}
