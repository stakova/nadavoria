//! Shows what plays on the user's Discord profile, through the pipe that Discord opens on this PC.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    ptr::null_mut,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};

use crate::{log, player::Snapshot, ui::images::sized};

/// Names Nadavoria to Discord. Public.
const APP_ID: &str = "1586317167584874508";
/// Where the badge and the button lead, and the badge itself, which Discord fetches.
const HOME: &str = "https://github.com/stakova/nadavoria";
const LOGO: &str = "https://raw.githubusercontent.com/stakova/nadavoria/master/assets/logo/icons/icon-512.png";
const PIPE: &str = r"\\.\pipe\discord-ipc-";
/// Discord takes 5 updates in 20 seconds.
const PACE: Duration = Duration::from_millis(if cfg!(test) { 200 } else { 4000 });
/// How often to look for Discord, and whether it is still there, while a song plays.
const LOOK: Duration = Duration::from_millis(if cfg!(test) { 300 } else { 15_000 });
const HANDSHAKE_WAIT: Duration = Duration::from_secs(5);
/// How far Discord's clock may drift from the player's.
const DRIFT_MS: u64 = 2000;
/// Discord refuses longer texts and addresses, and texts of one character.
const MOST_TEXT: usize = 128;
const MOST_URL: usize = 256;
const MOST_FRAME: usize = 1 << 20;

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn PeekNamedPipe(
        pipe: *mut std::ffi::c_void,
        out: *mut u8,
        size: u32,
        read: *mut u32,
        waiting: *mut u32,
        left: *mut u32,
    ) -> i32;
}

/// Shows songs until it is dropped, which clears the profile.
pub struct Discord {
    tell: Sender<Option<Value>>,
    /// The song told last, its length, and when it began.
    told: Option<(String, u64, u64)>,
}

impl Discord {
    pub fn start() -> Discord {
        let (tell, songs) = channel();
        let spawned = std::thread::Builder::new()
            .name("discord".into())
            .stack_size(512 * 1024)
            .spawn(move || run(&songs, PIPE, APP_ID));
        if let Err(e) = spawned {
            log::line(&format!("no thread for discord: {e}"));
        }
        Discord { tell, told: None }
    }

    /// Cheap when nothing changed, as it comes with every move of the position.
    pub fn show(&mut self, s: &Snapshot) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        if let Some(song) = self.news(s, now) {
            let _ = self.tell.send(song);
        }
    }

    fn news(&mut self, s: &Snapshot, now_ms: u64) -> Option<Option<Value>> {
        let Some(t) = s.track.as_ref().filter(|_| s.playing) else {
            return self.told.take().map(|_| None);
        };
        let began = now_ms.saturating_sub((s.position_s * 1000.0) as u64);
        let length = if s.live { 0 } else { (s.duration_s * 1000.0) as u64 };
        if let Some((id, was, at)) = &self.told
            && *id == t.video_id
            && was.abs_diff(length) < 1000
            // The clock stands while it waits for bytes; it is set right once, after that.
            && (length == 0 || s.buffering || at.abs_diff(began) <= DRIFT_MS)
        {
            return None;
        }
        self.told = Some((t.video_id.clone(), length, began));
        let mut a = json!({
            "type": 2,
            "details": text(&t.title),
            "details_url": format!("https://music.youtube.com/watch?v={}", t.video_id),
            "assets": { "small_image": LOGO, "small_text": "Nadavoria for Windows", "small_url": HOME },
            // Discord shows it to others only.
            "buttons": [{ "label": "Get Nadavoria", "url": HOME }],
        });
        if !t.artist.is_empty() {
            a["state"] = text(&t.artist).into();
        }
        if length > 0 {
            a["timestamps"] = json!({ "start": began, "end": began + length });
        }
        let cover = sized(&t.thumb, 512);
        if cover.starts_with("https://") && cover.len() <= MOST_URL {
            a["assets"]["large_image"] = cover.into();
            if !t.album.is_empty() {
                a["assets"]["large_text"] = text(&t.album).into();
            }
        }
        Some(Some(a))
    }
}

/// As long as Discord wants it, counted as it counts: in UTF-16.
fn text(s: &str) -> String {
    let s = s.trim();
    if s.encode_utf16().count() < 2 {
        // Not seen, and not trimmed like a space.
        return format!("{s}\u{2800}\u{2800}");
    }
    if s.encode_utf16().count() <= MOST_TEXT {
        return s.into();
    }
    let mut long = 1;
    let kept = s.chars().take_while(|c| {
        long += c.len_utf16();
        long <= MOST_TEXT
    });
    kept.chain(['…']).collect()
}

fn run(songs: &Receiver<Option<Value>>, pipe: &str, app: &str) {
    let mut want = None;
    // Whether Discord has yet to hear of it.
    let mut due = false;
    let mut link: Option<Link> = None;
    let mut last: Option<Instant> = None;
    let mut wait = Duration::MAX;
    let mut said = String::new();
    loop {
        match songs.recv_timeout(wait) {
            Ok(song) => (want, due) = (song, true),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        while let Ok(song) = songs.try_recv() {
            want = song;
        }
        // Discord forgets the song with the pipe.
        if link.as_mut().is_some_and(|l| l.catch_up().is_err()) {
            link = None;
        }
        if link.is_none() {
            due = want.is_some();
            if due {
                match Link::open(pipe, app) {
                    Ok(l) => link = Some(l),
                    // Discord is not running.
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => {
                        let why = e.to_string();
                        if said != why {
                            log::line(&format!("discord: {why}"));
                            said = why;
                        }
                    }
                }
            }
        }
        let rest = last.map_or(Duration::ZERO, |l| PACE.saturating_sub(l.elapsed()));
        if due
            && rest.is_zero()
            && let Some(l) = &mut link
        {
            last = Some(Instant::now());
            match l.tell(&want) {
                Ok(()) => due = false,
                Err(_) => link = None,
            }
        }
        wait = match (&link, &want) {
            (Some(_), _) if due => rest,
            (_, Some(_)) => LOOK,
            _ => Duration::MAX,
        };
    }
}

fn frame(op: u32, body: &str) -> Vec<u8> {
    [&op.to_le_bytes()[..], &(body.len() as u32).to_le_bytes(), body.as_bytes()].concat()
}

fn read_frame(from: &mut impl Read) -> io::Result<(u32, String)> {
    let (mut op, mut len) = ([0; 4], [0; 4]);
    from.read_exact(&mut op)?;
    from.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MOST_FRAME {
        return Err(io::Error::other("a message too long"));
    }
    let mut body = vec![0; len];
    from.read_exact(&mut body)?;
    Ok((u32::from_le_bytes(op), String::from_utf8_lossy(&body).into_owned()))
}

/// An open pipe to a Discord that said it is ready.
struct Link {
    pipe: File,
    nonce: u64,
}

impl Link {
    fn open(pipe: &str, app: &str) -> io::Result<Link> {
        // Whoever has made the pipe may learn who we are, not act as us.
        const SECURITY_IDENTIFICATION: u32 = 0x10000;
        let mut how = OpenOptions::new();
        how.read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION);
        let found = (0..10).find_map(|n| how.open(format!("{pipe}{n}")).ok());
        let mut link = Link { pipe: found.ok_or(io::ErrorKind::NotFound)?, nonce: 0 };
        link.pipe.write_all(&frame(HANDSHAKE, &json!({ "v": 1, "client_id": app }).to_string()))?;
        let began = Instant::now();
        while began.elapsed() < HANDSHAKE_WAIT {
            match link.hear()? {
                Some(v) if v["evt"] == "READY" => return Ok(link),
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }

    /// `null` clears the profile.
    fn tell(&mut self, song: &Option<Value>) -> io::Result<()> {
        self.nonce += 1;
        let v = json!({
            "cmd": "SET_ACTIVITY",
            "args": { "pid": std::process::id(), "activity": song },
            "nonce": self.nonce.to_string(),
        });
        self.pipe.write_all(&frame(FRAME, &v.to_string()))
    }

    /// Takes the answers that wait. An error means that Discord is gone.
    fn catch_up(&mut self) -> io::Result<()> {
        while let Some(v) = self.hear()? {
            if v["evt"] == "ERROR" {
                log::line(&format!("discord refused: {}", v["data"]["message"]));
            }
        }
        Ok(())
    }

    /// The next message, if one is there: a read alone would wait for it.
    fn hear(&mut self) -> io::Result<Option<Value>> {
        loop {
            let mut waiting = 0;
            if unsafe { PeekNamedPipe(self.pipe.as_raw_handle(), null_mut(), 0, null_mut(), &mut waiting, null_mut()) }
                == 0
            {
                return Err(io::Error::last_os_error());
            }
            if waiting == 0 {
                return Ok(None);
            }
            match read_frame(&mut self.pipe)? {
                (FRAME, body) => return Ok(Some(serde_json::from_str(&body)?)),
                (CLOSE, body) => return Err(io::Error::other(body)),
                (PING, body) => self.pipe.write_all(&frame(PONG, &body))?,
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::windows::io::FromRawHandle;

    use super::*;
    use crate::model::Track;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateNamedPipeW(
            name: *const u16,
            open: u32,
            mode: u32,
            most: u32,
            out: u32,
            into: u32,
            wait: u32,
            security: *const std::ffi::c_void,
        ) -> *mut std::ffi::c_void;
        fn ConnectNamedPipe(pipe: *mut std::ffi::c_void, overlapped: *mut std::ffi::c_void) -> i32;
    }

    /// A Discord to talk to.
    fn server(pipe: &str) -> File {
        const DUPLEX: u32 = 3;
        let name: Vec<u16> = format!("{pipe}0\0").encode_utf16().collect();
        let h = unsafe { CreateNamedPipeW(name.as_ptr(), DUPLEX, 0, 1, 4096, 4096, 0, std::ptr::null()) };
        assert!(h as isize != -1, "{}", io::Error::last_os_error());
        unsafe { File::from_raw_handle(h) }
    }

    fn greet(s: &mut File) {
        // Fails when the other side was faster, which is fine.
        unsafe { ConnectNamedPipe(s.as_raw_handle(), std::ptr::null_mut()) };
        assert_eq!(read_frame(s).unwrap(), (HANDSHAKE, r#"{"client_id":"7","v":1}"#.into()));
        s.write_all(&frame(PING, "x")).unwrap();
        assert_eq!(read_frame(s).unwrap(), (PONG, "x".into()));
        s.write_all(&frame(FRAME, r#"{"cmd":"DISPATCH","evt":"READY"}"#)).unwrap();
    }

    fn song(s: &mut File) -> Value {
        let (op, body) = read_frame(s).unwrap();
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!((op, &v["cmd"], &v["args"]["pid"]), (FRAME, &json!("SET_ACTIVITY"), &json!(std::process::id())));
        v["args"]["activity"].clone()
    }

    #[test]
    fn songs_reach_discord_also_when_it_comes_later_or_again() {
        let pipe = format!(r"\\.\pipe\nadavoria-test-{}-", std::process::id());
        let (tell, songs) = channel();
        let name = pipe.clone();
        let runs = std::thread::spawn(move || run(&songs, &name, "7"));
        tell.send(Some(json!("a"))).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let mut s = server(&pipe);
        greet(&mut s);
        assert_eq!(song(&mut s), "a");
        // Of quick skips only the last counts.
        tell.send(Some(json!("b"))).unwrap();
        tell.send(Some(json!("c"))).unwrap();
        assert_eq!(song(&mut s), "c");
        drop(s);
        let mut s = server(&pipe);
        greet(&mut s);
        assert_eq!(song(&mut s), "c");
        tell.send(None).unwrap();
        assert_eq!(song(&mut s), Value::Null);
        drop(tell);
        runs.join().unwrap();
        assert!(read_frame(&mut s).is_err(), "the pipe is closed");
    }

    #[test]
    fn frames_are_little_endian_and_bounded() {
        let f = frame(1, "{}");
        assert_eq!(f, [1, 0, 0, 0, 2, 0, 0, 0, b'{', b'}']);
        assert_eq!(read_frame(&mut &f[..]).unwrap(), (1, "{}".into()));
        assert!(read_frame(&mut &f[..9]).is_err());
        assert!(read_frame(&mut &[1, 0, 0, 0, 255, 255, 255, 255][..]).is_err());
    }

    fn playing() -> (Discord, Snapshot) {
        let track = Track {
            video_id: "id".into(),
            title: "Diri".into(),
            artist: "Tulus".into(),
            album: "Manusia".into(),
            thumb: "https://lh3.googleusercontent.com/x=w60-h60".into(),
            ..Track::default()
        };
        let s =
            Snapshot { track: Some(track), playing: true, position_s: 10.0, duration_s: 200.0, ..Snapshot::default() };
        (Discord { tell: channel().0, told: None }, s)
    }

    #[test]
    fn a_song_is_told_whole() {
        let (mut d, s) = playing();
        let told = d.news(&s, 1_000_000).unwrap().unwrap();
        let want = json!({
            "type": 2,
            "details": "Diri",
            "details_url": "https://music.youtube.com/watch?v=id",
            "state": "Tulus",
            "timestamps": { "start": 990_000, "end": 1_190_000 },
            "assets": {
                "large_image": "https://lh3.googleusercontent.com/x=w512-h512-l90-rj",
                "large_text": "Manusia",
                "small_image": LOGO,
                "small_text": "Nadavoria for Windows",
                "small_url": HOME,
            },
            "buttons": [{ "label": "Get Nadavoria", "url": HOME }],
        });
        assert_eq!(told, want);
        let bare = Track { video_id: "live".into(), title: "x".into(), ..Track::default() };
        let live = Snapshot { track: Some(bare), live: true, ..s };
        let told = d.news(&live, 1_000_000).unwrap().unwrap();
        assert!(
            told["state"].is_null() && told["timestamps"].is_null() && told["assets"]["large_image"].is_null(),
            "{told}"
        );
    }

    #[test]
    fn only_changes_are_told() {
        let (mut d, mut s) = playing();
        assert!(d.news(&s, 1_000_000).is_some());
        s.position_s = 15.0;
        assert!(d.news(&s, 1_005_500).is_none(), "it just goes on");
        s.buffering = true;
        assert!(d.news(&s, 1_020_000).is_none());
        s.buffering = false;
        assert!(d.news(&s, 1_020_000).is_some(), "it waited");
        s.position_s = 100.0;
        assert!(d.news(&s, 1_020_000).is_some(), "a seek");
        s.playing = false;
        assert_eq!(d.news(&s, 1_020_000), Some(None));
        assert_eq!(d.news(&s, 1_030_000), None);
        s.playing = true;
        assert!(d.news(&s, 1_040_000).is_some());
        s.track = None;
        assert_eq!(d.news(&s, 1_040_000), Some(None));
    }

    #[test]
    fn texts_fit() {
        assert_eq!(text(" Diri "), "Diri");
        assert_eq!(text("i").encode_utf16().count(), 3);
        assert_eq!(text(&"a".repeat(128)).len(), 128);
        let long = text(&"🎵".repeat(100));
        assert!(long.ends_with('…') && long.encode_utf16().count() <= MOST_TEXT);
    }
}
