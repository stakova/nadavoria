//! yt-dlp, when it is installed, for what YouTube's player API refuses.

use std::{
    fs,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{OnceLock, mpsc::channel},
    time::{Duration, SystemTime},
};

use serde_json::Value;

use crate::{
    error::{Error, Result},
    formats::{Container, Picked, Quality},
    log,
    net::Http,
    update::{self, Release},
};

/// By the repository's number, as in update.rs.
const LATEST: &str = "https://api.github.com/repositories/307260205/releases/latest";
/// Our own copy, beside the app. The setup writes the same name; it keeps the file apart from other programs' copies.
const OURS: &str = "nadavoria-yt-dlp.exe";
/// How old our copy gets before a newer one is looked for, and how often its age is looked at.
const STALE: Duration = Duration::from_secs(7 * 24 * 3600);
const LOOK: Duration = Duration::from_secs(6 * 3600);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// The longest wait for YouTube to serve what yt-dlp found.
const MAX_WAIT: u64 = 30;
/// Refusals in a row before the player API rests, and for how many seconds at first and at most.
const REFUSALS: u32 = 3;
const REST: u64 = 2 * 60;
const MAX_REST: u64 = 30 * 60;

type Run = dyn Fn(&[String], Duration) -> Result<Vec<u8>> + Send + Sync;

pub struct YtDlp {
    pub run: Box<Run>,
    /// JavaScript runtimes found, which yt-dlp uses only when told to; Deno it finds itself.
    runtimes: Vec<&'static str>,
    proxy: Option<String>,
}

fn on_path(program: &str) -> Option<PathBuf> {
    let name = format!("{program}.exe");
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(&name)).find(|p| p.is_file())
}

/// Unless the user has a yt-dlp of their own: gets one, keeps it new, and hands it over once it is there. Never returns.
pub fn keep(http: &Http, proxy: Option<&str>, ready: &OnceLock<YtDlp>) {
    loop {
        if on_path("yt-dlp").is_none()
            && let Ok(app) = std::env::current_exe()
            && let Err(e) = renew(http, &app.with_file_name(OURS))
        {
            log::line(&format!("yt-dlp was not renewed: {e}"));
        }
        if ready.get().is_none()
            && let Some(found) = YtDlp::find(proxy)
        {
            let _ = ready.set(found);
        }
        std::thread::sleep(LOOK);
    }
}

pub fn renew(http: &Http, exe: &Path) -> Result<()> {
    renew_with(exe, || update::latest(http, LATEST, "yt-dlp.exe"), |r| update::fetch(http, r, |_| ()))
}

/// The file's time tells when it was last known to be the newest.
fn renew_with(
    exe: &Path,
    latest: impl FnOnce() -> Result<Release>,
    fetch: impl FnOnce(&Release) -> Result<Vec<u8>>,
) -> Result<()> {
    let time = fs::metadata(exe).and_then(|m| m.modified());
    if time.is_ok_and(|t| t.elapsed().unwrap_or_default() < STALE) {
        return Ok(());
    }
    let newest = latest()?;
    if fs::read(exe).is_ok_and(|b| update::sha256(&b).is_ok_and(|s| s == newest.sha256)) {
        fs::File::options().write(true).open(exe)?.set_modified(SystemTime::now())?;
        return Ok(());
    }
    let program = fetch(&newest)?;
    let new = exe.with_extension("new");
    let write = || {
        let mut f = fs::File::create(&new)?;
        f.write_all(&program)?;
        f.sync_all()
    };
    // Fails while the old one runs; the next look tries again.
    write().and_then(|()| fs::rename(&new, exe)).inspect_err(|_| drop(fs::remove_file(&new)))?;
    Ok(())
}

fn or_installed(own: Option<PathBuf>, app: &Path) -> Option<PathBuf> {
    own.or_else(|| Some(app.join(OURS)).filter(|p| p.is_file()))
}

impl YtDlp {
    /// The one on the PATH, or else our own.
    pub fn find(proxy: Option<&str>) -> Option<YtDlp> {
        let exe = or_installed(on_path("yt-dlp"), std::env::current_exe().ok()?.parent()?)?;
        let runtimes = [("node", "node"), ("bun", "bun"), ("qjs", "quickjs")];
        Some(YtDlp {
            run: Box::new(move |args, budget| run(&exe, args, budget)),
            runtimes: runtimes.into_iter().filter(|(p, _)| on_path(p).is_some()).map(|(_, n)| n).collect(),
            proxy: proxy.map(Into::into),
        })
    }

    /// The user's own configuration is left out: it may hold cookies, and audio is asked for without.
    pub fn args(&self, id: &str, q: Quality, quick: bool) -> Vec<String> {
        let mut args = vec!["--ignore-config"];
        if let Some(p) = &self.proxy {
            args.extend(["--proxy", p]);
        }
        if quick {
            args.extend(["--extractor-args", "youtube:player_client=visionos;skip=hls,dash"]);
        } else {
            args.extend(self.runtimes.iter().flat_map(|r| ["--js-runtimes", r]));
        }
        let format = if q == Quality::Best { "bestaudio" } else { "worstaudio[acodec=opus]/bestaudio" };
        let url = format!("https://www.youtube.com/watch?v={id}");
        args.extend(["-f", format, "-J", "--", &url]);
        args.into_iter().map(Into::into).collect()
    }
}

/// The stream in yt-dlp's answer, and the unix time from which YouTube serves it.
pub fn read(json: &[u8]) -> Result<(Picked, u64)> {
    let v: Value = serde_json::from_slice(json).map_err(|_| Error::Parse("yt-dlp"))?;
    let text = |k: &str| v[k].as_str().unwrap_or("");
    let number = |k: &str| v[k].as_f64().unwrap_or(0.0);
    let container = match (text("ext"), text("acodec")) {
        ("webm", "opus") => Container::WebM,
        ("m4a", "mp4a.40.2") => Container::M4a,
        _ => return Err(Error::Refused("yt-dlp found no audio this app can play".into())),
    };
    let picked = Picked {
        url: text("url").into(),
        itag: text("format_id").split('-').next().and_then(|i| i.parse().ok()).unwrap_or(0),
        container,
        bitrate: (number("abr") * 1000.0) as u32,
        size: v["filesize"].as_u64().filter(|s| *s > 0),
        duration_ms: (number("duration") * 1000.0) as u64,
    };
    Ok((picked, number("available_at") as u64))
}

pub fn wait(available_at: u64, now: u64) -> Duration {
    Duration::from_secs(available_at.saturating_sub(now).min(MAX_WAIT))
}

/// What the program prints. It is ended, with those it started, when it takes longer than `budget`.
fn run(exe: &Path, args: &[String], budget: Duration) -> Result<Vec<u8>> {
    let mut child = Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    let mut out = child.stdout.take().expect("piped");
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut all = vec![];
        let _ = tx.send(out.read_to_end(&mut all).map(|_| all));
    });
    let Ok(all) = rx.recv_timeout(budget) else {
        let tree = ["/PID", &child.id().to_string(), "/T", "/F"].map(String::from);
        let _ = Command::new("taskkill")
            .args(tree)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        let _ = child.kill();
        let _ = child.wait();
        return Err(Error::Refused("yt-dlp took too long".into()));
    };
    if !child.wait()?.success() {
        return Err(Error::Refused("yt-dlp found nothing".into()));
    }
    Ok(all?)
}

/// Leaves the player API alone after it refused several times in a row.
#[derive(Default)]
pub struct Rest {
    refusals: u32,
    until: u64,
}

impl Rest {
    pub fn refused(&mut self, now: u64) {
        self.refusals += 1;
        if let Some(more) = self.refusals.checked_sub(REFUSALS) {
            self.until = now + (REST << more.min(8)).min(MAX_REST);
        }
    }

    pub fn succeeded(&mut self) {
        *self = Rest::default();
    }

    pub fn resting(&self, now: u64) -> bool {
        now < self.until
    }
}

#[cfg(test)]
impl YtDlp {
    pub fn fake(run: impl Fn(&[String], Duration) -> Result<Vec<u8>> + Send + Sync + 'static) -> YtDlp {
        YtDlp { run: Box::new(run), runtimes: vec!["node"], proxy: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{error::Error, formats::Container};
    use std::time::Instant;

    const OMV: &[u8] = include_bytes!("../TESTDATA/ytdlp-omv.json");

    #[test]
    fn reads_what_yt_dlp_found() {
        let (p, at) = read(OMV).unwrap();
        assert_eq!((p.itag, p.container, p.size, at), (251, Container::WebM, Some(6000000), 1799999400));
        assert_eq!((p.bitrate, p.duration_ms), (128500, 240000));
        assert!(p.url.starts_with("http"));
        assert!(matches!(read(b"{}"), Err(Error::Refused(_))));
        assert!(read(b"ERROR: no").is_err());
        let he = String::from_utf8_lossy(OMV).replacen("\"acodec\": \"opus\"", "\"acodec\": \"mp4a.40.5\"", 1);
        assert!(read(he.as_bytes()).is_err());
    }

    #[test]
    fn the_users_own_yt_dlp_comes_before_the_installed_one() {
        let dir = tempfile::tempdir().unwrap();
        let installed = dir.path().join("nadavoria-yt-dlp.exe");
        assert_eq!(or_installed(None, dir.path()), None);
        std::fs::write(&installed, "").unwrap();
        assert_eq!(or_installed(None, dir.path()), Some(installed));
        assert_eq!(or_installed(Some("own.exe".into()), dir.path()), Some("own.exe".into()));
    }

    #[test]
    fn our_yt_dlp_is_fetched_when_missing_and_renewed_when_old() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join(OURS);
        let release = |program: &[u8]| {
            let sha256 = update::sha256(program).unwrap();
            Ok(Release { version: "1".into(), page: "".into(), url: "".into(), size: 3, sha256 })
        };
        let age = |days: u64| {
            let f = fs::File::options().write(true).open(&exe).unwrap();
            f.set_modified(SystemTime::now() - Duration::from_secs(days * 24 * 3600)).unwrap();
        };
        renew_with(&exe, || release(b"one"), |_| Ok(b"one".to_vec())).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"one");

        // Young: nobody is asked.
        age(6);
        renew_with(&exe, || panic!("asked"), |_| panic!("fetched")).unwrap();
        // Old, but still the newest: only its time changes.
        age(8);
        renew_with(&exe, || release(b"one"), |_| panic!("fetched")).unwrap();
        renew_with(&exe, || panic!("asked"), |_| panic!("fetched")).unwrap();
        // What fails leaves the old one, to be tried again.
        age(8);
        assert!(renew_with(&exe, || release(b"two"), |_| Err(Error::Http(500))).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"one");
        renew_with(&exe, || release(b"two"), |_| Ok(b"two".to_vec())).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"two");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn waits_until_youtube_serves_it_but_not_long() {
        assert_eq!(wait(1799999400, 1799999391), Duration::from_secs(9));
        assert_eq!(wait(1799999400, 1799999400), Duration::ZERO);
        assert_eq!(wait(0, 1799999400), Duration::ZERO);
        assert_eq!(wait(1799999400, 1793560000), Duration::from_secs(30));
    }

    #[test]
    fn quick_and_full_arguments() {
        let mut y = YtDlp::fake(|_, _| Ok(vec![]));
        let url = "https://www.youtube.com/watch?v=-q-7hp9i4lE";
        assert_eq!(
            y.args("-q-7hp9i4lE", Quality::Best, true),
            [
                "--ignore-config",
                "--extractor-args",
                "youtube:player_client=visionos;skip=hls,dash",
                "-f",
                "bestaudio",
                "-J",
                "--",
                url
            ]
        );
        y.proxy = Some("socks5://127.0.0.1:9".into());
        assert_eq!(
            y.args("-q-7hp9i4lE", Quality::DataSaver, false),
            [
                "--ignore-config",
                "--proxy",
                "socks5://127.0.0.1:9",
                "--js-runtimes",
                "node",
                "-f",
                "worstaudio[acodec=opus]/bestaudio",
                "-J",
                "--",
                url
            ]
        );
    }

    #[test]
    fn rests_longer_after_every_refusal() {
        let (mut r, mut now) = (Rest::default(), 1000);
        r.refused(now);
        r.refused(now);
        assert!(!r.resting(now));
        for minutes in [2, 4, 8, 16, 30, 30] {
            r.refused(now);
            assert!(r.resting(now + minutes * 60 - 1), "{minutes}");
            now += minutes * 60;
            assert!(!r.resting(now), "{minutes}");
        }
        r.succeeded();
        r.refused(now);
        r.refused(now);
        assert!(!r.resting(now));
    }

    #[test]
    fn a_child_that_takes_too_long_is_killed() {
        let cmd = PathBuf::from(r"C:\Windows\System32\cmd.exe");
        let at = Instant::now();
        let args = ["/c", "ping -n 20 127.0.0.1"].map(String::from);
        assert!(run(&cmd, &args, Duration::from_millis(300)).is_err());
        assert!(at.elapsed() < Duration::from_secs(3), "{:?}", at.elapsed());
        let out = run(&cmd, &["/c", "echo hi"].map(String::from), Duration::from_secs(5)).unwrap();
        assert_eq!(out.trim_ascii(), b"hi");
        assert!(run(&cmd, &["/c", "exit 1"].map(String::from), Duration::from_secs(5)).is_err());
    }
}
