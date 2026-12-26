//! Newer versions of the app: asks GitHub for one, and puts it in the place of the running program.

use std::{ffi::OsStr, fs, io::Write, os::windows::ffi::OsStrExt, path::Path};

use serde::Deserialize;
use windows::{
    Win32::{
        Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash},
        System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW},
    },
    core::HSTRING,
};

use crate::{
    error::{Error, Result},
    log,
    net::{DAMAGED, Http},
};

/// By the repository's number: after a change of name, somebody else could take the old one.
const LATEST: &str = "https://api.github.com/repositories/1510112410/releases/latest";
pub(crate) const FILES: &str = "https://github.com/";
const PROGRAM: &str = "nadavoria.exe";
/// Where installer/nadavoria.iss has Windows list the app.
const LISTED: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{6E0B7C53-3F0B-4C8E-9C1C-6C1B8B0C6B1A}_is1";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// What is new, to read.
    pub page: String,
    pub(crate) url: String,
    pub(crate) size: u64,
    pub(crate) sha256: String,
}

/// All that GitHub is told when asked for a release.
pub(crate) fn headers() -> [(&'static str, String); 2] {
    [("User-Agent", "Nadavoria".into()), ("Accept", "application/vnd.github+json".into())]
}

/// The newest release, if it is newer than this program.
pub fn newer(http: &Http) -> Result<Option<Release>> {
    let r = latest(http, LATEST, PROGRAM)?;
    Ok(is_newer(&r.version, env!("CARGO_PKG_VERSION"))?.then_some(r))
}

/// The newest release at `from`, with the program that is called `name` there.
pub(crate) fn latest(http: &Http, from: &str, name: &str) -> Result<Release> {
    match http.get(from, &headers(), 1 << 20)? {
        (200, body) => read(&body, name),
        (status, _) => Err(Error::Http(status)),
    }
}

fn is_newer(version: &str, ours: &str) -> Result<bool> {
    Ok(numbers(version).ok_or(Error::Parse("version"))? > numbers(ours).ok_or(Error::Parse("version"))?)
}

fn read(body: &[u8], name: &str) -> Result<Release> {
    #[derive(Deserialize)]
    struct Answer {
        tag_name: String,
        html_url: String,
        assets: Vec<Asset>,
    }
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        browser_download_url: String,
        size: u64,
        digest: Option<String>,
    }
    let a: Answer = serde_json::from_slice(body).map_err(|_| Error::Parse("release"))?;
    let version = a.tag_name.trim_start_matches('v');
    let file = a.assets.into_iter().find(|f| f.name == name).ok_or(Error::Parse("no program"))?;
    let sha256 = file.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).ok_or(Error::Parse("no checksum"))?;
    if !file.browser_download_url.starts_with(FILES) || !a.html_url.starts_with(FILES) {
        return Err(Error::Parse("address"));
    }
    Ok(Release {
        version: version.into(),
        sha256: sha256.to_lowercase(),
        page: a.html_url,
        url: file.browser_download_url,
        size: file.size,
    })
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let all: Option<Vec<u32>> = version.split('.').map(|n| n.parse().ok()).collect();
    all?.try_into().ok()
}

/// Downloads `r` and puts it where this program is. It runs from the next start on.
pub fn install(http: &Http, r: &Release, progress: impl FnMut(f32)) -> Result<()> {
    let exe = std::env::current_exe()?;
    let program = fetch(http, r, progress)?;
    replace(&exe, &program)?;
    list(&exe, &r.version);
    Ok(())
}

pub(crate) fn fetch(http: &Http, r: &Release, progress: impl FnMut(f32)) -> Result<Vec<u8>> {
    let program = http.download(&r.url, r.size, progress)?;
    if sha256(&program)? != r.sha256 {
        return Err(Error::Refused(DAMAGED.into()));
    }
    Ok(program)
}

/// Windows lets a running program be renamed, though not overwritten.
fn replace(exe: &Path, program: &[u8]) -> Result<()> {
    let (new, old) = (exe.with_extension("new.exe"), exe.with_extension("old.exe"));
    let write = || {
        let mut f = fs::File::create(&new)?;
        f.write_all(program)?;
        f.sync_all()
    };
    let put = write().and_then(|()| {
        let _ = fs::remove_file(&old);
        fs::rename(exe, &old)?;
        fs::rename(&new, exe).inspect_err(|_| drop(fs::rename(&old, exe)))
    });
    put.map_err(|e| {
        let _ = fs::remove_file(&new);
        e.into()
    })
}

/// Removes what the last update left behind.
pub fn tidy() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = fs::remove_file(exe.with_extension("old.exe"));
    }
}

pub(crate) fn sha256(bytes: &[u8]) -> Result<String> {
    let mut hash = [0; 32];
    let status = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut hash) };
    status.ok().map_err(|e| Error::Io(std::io::Error::other(e)))?;
    Ok(hash.iter().map(|b| format!("{b:02x}")).collect())
}

/// Tells Windows' list of installed apps the version, if this is the copy that was installed.
fn list(exe: &Path, version: &str) {
    let key = HSTRING::from(LISTED);
    let mut folder = [0u16; 1024];
    let mut size = size_of_val(&folder) as u32;
    let (name, out) = (HSTRING::from("InstallLocation"), Some(folder.as_mut_ptr().cast()));
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_SZ, None, out, Some(&mut size)) };
    let folder = String::from_utf16_lossy(&folder[..(size as usize / 2).saturating_sub(1).min(1024)]);
    if found.is_err() || exe.parent() != Some(Path::new(folder.trim_end_matches('\\'))) {
        return;
    }
    for (name, value) in
        [("DisplayVersion", version.to_string()), ("DisplayName", format!("Nadavoria version {version}"))]
    {
        let text: Vec<u16> = OsStr::new(&value).encode_wide().chain([0]).collect();
        let (name, bytes) = (HSTRING::from(name), text.len() as u32 * 2);
        let set =
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, Some(text.as_ptr().cast()), bytes) };
        if set.is_err() {
            log::line(&format!("the list of apps keeps the old version: {set:?}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testserver::{Resp, TestServer};

    fn answer(tag: &str, url: &str, digest: serde_json::Value) -> Vec<u8> {
        serde_json::json!({
            "tag_name": tag,
            "html_url": "https://github.com/a/b/releases/tag/x",
            "assets": [
                {"name": "nadavoria-setup.exe", "browser_download_url": "https://github.com/no", "size": 1, "digest": null},
                {"name": "nadavoria.exe", "browser_download_url": url, "size": 2, "digest": digest},
            ],
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn only_a_newer_version_is_offered() {
        let get = |tag| read(&answer(tag, "https://github.com/yes", "sha256:AB".into()), PROGRAM).unwrap();
        let newer = |tag| is_newer(&get(tag).version, "0.1.9");
        assert!(!newer("v0.1.9").unwrap() && !newer("v0.1.8").unwrap());
        assert!(newer("v0.1.10").unwrap() && newer("v1.0.0").unwrap());
        assert!(newer("nightly").is_err());
        let r = get("v0.1.10");
        assert_eq!((&*r.version, &*r.url, &*r.sha256), ("0.1.10", "https://github.com/yes", "ab"));
    }

    #[test]
    fn a_program_without_checksum_or_from_elsewhere_is_not_taken() {
        assert!(read(&answer("v9.0.0", "https://github.com/yes", serde_json::Value::Null), PROGRAM).is_err());
        assert!(read(&answer("v9.0.0", "https://github.com.evil.example/x", "sha256:ab".into()), PROGRAM).is_err());
    }

    #[test]
    fn sha256_is_right() {
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn the_program_is_replaced_or_stays() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("nadavoria.exe");
        fs::write(&exe, "one").unwrap();
        fs::write(d.path().join("nadavoria.old.exe"), "zero").unwrap();
        replace(&exe, b"two").unwrap();
        let text = |name: &str| fs::read_to_string(d.path().join(name)).unwrap();
        assert_eq!((text("nadavoria.exe"), text("nadavoria.old.exe")), ("two".into(), "one".into()));
        assert!(!d.path().join("nadavoria.new.exe").exists());

        // Something is in the way of the old one, so nothing may change.
        fs::remove_file(d.path().join("nadavoria.old.exe")).unwrap();
        fs::create_dir(d.path().join("nadavoria.old.exe")).unwrap();
        fs::write(d.path().join("nadavoria.old.exe/x"), "").unwrap();
        assert!(replace(&exe, b"three").is_err());
        assert_eq!(text("nadavoria.exe"), "two");
        assert!(!d.path().join("nadavoria.new.exe").exists());
    }

    #[test]
    fn a_download_follows_and_tells_how_far_it_is() {
        let files = TestServer::start(|_| Resp::new(200, vec![7u8; 300_000]));
        let to = files.base.clone();
        let s = TestServer::start(move |_| {
            let mut r = Resp::new(302, "");
            r.headers.push(("Location".into(), to.clone()));
            r
        });
        let (http, mut told) = (Http::new(None).unwrap(), vec![]);
        assert_eq!(http.download(&s.base, 300_000, |p| told.push(p)).unwrap().len(), 300_000);
        assert!(told.is_sorted() && told.last() == Some(&1.0), "{told:?}");
        assert!(http.download(&s.base, 1000, |_| ()).is_err(), "too large");
    }
}
