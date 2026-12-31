//! Where things are kept, and JSON files that survive a crash.

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    error::{Error, Result},
    formats::Quality,
    log,
    queue::Queue,
};

#[derive(Clone)]
pub struct Paths {
    pub data: PathBuf,
    pub cache: PathBuf,
    pub session: PathBuf,
}

impl Paths {
    pub fn from_env() -> Paths {
        Paths::from(|k| std::env::var_os(k))
    }

    fn from(env: impl Fn(&str) -> Option<OsString>) -> Paths {
        let dir = |k: &str| PathBuf::from(env(k).unwrap_or_else(|| ".".into())).join("Nadavoria");
        let (data, cache) = match env("NADA_DATA") {
            Some(d) => (PathBuf::from(&d), PathBuf::from(&d).join("cache")),
            None => (dir("APPDATA"), dir("LOCALAPPDATA").join("cache")),
        };
        let session = env("NADA_SESSION").map_or_else(|| data.join("session.json"), PathBuf::from);
        Paths { data, cache, session }
    }

    pub fn settings(&self) -> PathBuf {
        self.data.join("settings.json")
    }

    /// The readings of Japanese words, of the version that `romaji` can open.
    pub fn dictionary(&self) -> PathBuf {
        self.cache.with_file_name("ipadic-7.4.3")
    }

    /// The covers of downloaded songs.
    pub fn covers(&self) -> PathBuf {
        self.cache.with_file_name("covers")
    }

    /// What was heard, month by month, for the recaps.
    pub fn plays(&self) -> PathBuf {
        self.data.join("plays")
    }

    pub fn themes(&self) -> PathBuf {
        self.data.join("themes")
    }

    pub fn state(&self) -> PathBuf {
        self.data.join("state.json")
    }
}

fn beside(p: &Path, suffix: &str) -> PathBuf {
    let mut name = p.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    p.with_file_name(name)
}

/// Reads a file; one that does not read is put aside as `*.bad`, and the defaults are used.
pub fn read_json<T: DeserializeOwned + Default>(p: &Path) -> T {
    let Ok(bytes) = fs::read(p) else { return T::default() };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        log::line(&format!("{} did not read; kept as .bad", p.display()));
        let _ = fs::rename(p, beside(p, ".bad"));
        T::default()
    })
}

pub fn write_json<T: Serialize>(p: &Path, v: &T) -> Result<()> {
    write(p, &serde_json::to_vec(v).map_err(std::io::Error::other)?)
}

/// Writes beside the file, then swaps it in: a crash leaves the old or the new one, whole.
pub fn write(p: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = p.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = beside(p, ".tmp");
    let mut f = File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, p)?;
    Ok(())
}

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
pub enum Shows {
    #[default]
    Both,
    YouTube,
    Spotify,
}

impl Shows {
    /// Whether a song, from Spotify or not, is to be shown.
    pub fn has(self, spotify: bool) -> bool {
        self == Self::Both || (self == Self::Spotify) == spotify
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub quality: Quality,
    pub equalizer: crate::equalizer::Equalizer,
    pub cache_dir: Option<PathBuf>,
    pub cache_limit_mb: u32,
    pub proxy: String,
    pub close_to_tray: bool,
    /// Whose music Home and Library show.
    pub shows: Shows,
    /// Similar songs follow when the queue ends.
    pub endless: bool,
    /// One song goes over into the next, on the beat where it can.
    pub blend: bool,
    pub transitions: crate::blend::Options,
    /// Loud songs are turned down to the loudness of the others.
    pub even_volume: bool,
    /// What is not music in a song's video is left out.
    pub skip: bool,
    /// On a phone, downloads wait for a network that costs nothing.
    pub wifi_only: bool,
    /// Others see it, so only when asked for.
    pub discord: bool,
    /// The short status on Discord names the app instead of the song.
    pub discord_names_app: bool,
    /// Japanese lyrics in Latin letters, too.
    pub romaji: bool,
    /// Ask GitHub for a newer version, when the app is opened and once a day.
    pub look_for_updates: bool,
    /// Plays are written down on this device, for the recap of each month.
    pub recap: bool,
    /// Apple is asked which genre the artists of a recap are.
    pub genres: bool,
    /// Songs of the month play behind its recap.
    pub recap_music: bool,
    /// The month whose recap was offered last, as `plays::Month::key`.
    pub recap_offered: String,
    /// What friends call the user in a room; empty until they said it.
    pub room_name: String,
    /// The name of a file in `themes`; empty for the look that is built in.
    pub theme: String,
    /// Where the floating lyrics lie on the desktop, and how large: left, top, width, height in pixels.
    pub floating: Option<[i32; 4]>,
    /// By how many ms the lyrics of a track come later than written, for those that somebody set right.
    pub lyrics_shift: BTreeMap<String, i32>,
}

impl Settings {
    /// Moves a track's lyrics; 0 puts them back.
    pub fn shift_lyrics(&mut self, id: &str, by_ms: i32) {
        const MOST_MS: i32 = 60_000;
        let was = self.lyrics_shift.remove(id).unwrap_or(0);
        let now = if by_ms == 0 { 0 } else { (was + by_ms).clamp(-MOST_MS, MOST_MS) };
        if now != 0 {
            self.lyrics_shift.insert(id.into(), now);
        }
    }
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            quality: Quality::Best,
            equalizer: Default::default(),
            cache_dir: None,
            cache_limit_mb: 2048,
            proxy: String::new(),
            close_to_tray: true,
            shows: Shows::Both,
            endless: true,
            blend: false,
            transitions: Default::default(),
            even_volume: true,
            skip: true,
            wifi_only: true,
            discord: false,
            discord_names_app: false,
            romaji: false,
            look_for_updates: true,
            recap: true,
            genres: true,
            recap_music: true,
            recap_offered: String::new(),
            room_name: String::new(),
            theme: String::new(),
            floating: None,
            lyrics_shift: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedState {
    pub queue: Queue,
    pub position_s: f64,
    pub volume: f32,
}

impl Default for SavedState {
    fn default() -> SavedState {
        SavedState { queue: Queue::default(), position_s: 0.0, volume: 0.8 }
    }
}

/// The folder typed for the cache; nothing typed means the usual one.
pub fn usable_folder(typed: &str) -> Result<Option<PathBuf>> {
    let typed = typed.trim().trim_matches('"');
    if typed.is_empty() {
        return Ok(None);
    }
    let folder = PathBuf::from(typed);
    if !folder.is_absolute() {
        return Err(Error::Refused("Type the whole path, such as D:\\Music\\Nadavoria".into()));
    }
    fs::create_dir_all(&folder)?;
    Ok(Some(folder))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_shown_is_of_the_chosen_side() {
        let both = |s: Shows| (s.has(false), s.has(true));
        assert_eq!(
            [Shows::Both, Shows::YouTube, Shows::Spotify].map(both),
            [(true, true), (true, false), (false, true)]
        );
    }

    #[test]
    fn typed_folders_are_made_or_refused() {
        let dir = tempfile::tempdir().unwrap();
        let new = dir.path().join("a").join("b");
        assert_eq!(usable_folder("  ").unwrap(), None);
        assert_eq!(usable_folder(&format!(" \"{}\" ", new.display())).unwrap(), Some(new.clone()));
        assert!(new.is_dir());
        assert!(usable_folder("music").is_err(), "not relative to who knows what");
        let file = dir.path().join("f");
        fs::write(&file, "x").unwrap();
        assert!(usable_folder(file.to_str().unwrap()).is_err());
    }

    #[test]
    fn corrupt_file_gives_default_and_is_kept() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("state.json");
        std::fs::write(&p, r#"{"volume":"#).unwrap();
        let s: SavedState = read_json(&p);
        assert_eq!(s.volume, 0.8);
        assert_eq!(std::fs::read_to_string(d.path().join("state.json.bad")).unwrap(), r#"{"volume":"#);
        assert!(!p.exists());
    }

    #[test]
    fn unknown_and_missing_fields_are_fine() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("s.json");
        std::fs::write(&p, r#"{"later":1,"proxy":"x"}"#).unwrap();
        let s: Settings = read_json(&p);
        assert_eq!((&*s.proxy, s.cache_limit_mb, s.close_to_tray), ("x", 2048, true));
        let s: Settings = read_json(&d.path().join("absent.json"));
        assert!(s.close_to_tray && s.wifi_only && !s.discord && !s.discord_names_app && !s.romaji);
        assert!(!d.path().join("absent.json.bad").exists());
    }

    #[test]
    fn lyrics_are_shifted_for_one_track() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("s.json");
        let mut s = Settings::default();
        s.shift_lyrics("a", 500);
        s.shift_lyrics("a", 500);
        s.shift_lyrics("b", -500);
        write_json(&p, &s).unwrap();
        let mut s: Settings = read_json(&p);
        assert_eq!((s.lyrics_shift["a"], s.lyrics_shift["b"], s.lyrics_shift.len()), (1000, -500, 2));
        s.shift_lyrics("a", 0);
        s.shift_lyrics("b", 500);
        assert!(s.lyrics_shift.is_empty(), "what is as written is not kept");
        s.shift_lyrics("a", 90_000);
        assert_eq!(s.lyrics_shift["a"], 60_000);
    }

    #[test]
    fn write_replaces_atomically() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("sub").join("s.json");
        write_json(&p, &1).unwrap();
        write_json(&p, &2).unwrap();
        assert_eq!(read_json::<i32>(&p), 2);
        assert_eq!(std::fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn paths_follow_the_environment() {
        let env = |k: &str| match k {
            "APPDATA" => Some("R".into()),
            "LOCALAPPDATA" => Some("L".into()),
            _ => None,
        };
        let p = Paths::from(env);
        assert_eq!((p.data, p.cache), (PathBuf::from("R/Nadavoria"), PathBuf::from("L/Nadavoria/cache")));
        assert_eq!(p.session, PathBuf::from("R/Nadavoria/session.json"));
        let p = Paths::from(|k| match k {
            "NADA_DATA" => Some("P".into()),
            "NADA_SESSION" => Some("S/x.json".into()),
            _ => None,
        });
        assert_eq!((p.data, p.cache, p.session), ("P".into(), "P/cache".into(), "S/x.json".into()));
    }
}
