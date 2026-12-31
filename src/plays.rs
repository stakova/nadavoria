//! What was heard on this device, for the recap of a month. It stays here: nothing of it is sent anywhere.
//!
//! A file for each month, which only grows: a line tells a song once, and a short one each play of it. A play is
//! written when it counts and again when it ends, so a crash costs the end of one song at most.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

use serde::{Deserialize, Serialize};

use crate::{innertube::unix_now, log, model::Track, os, tone::Tone};

/// A file longer than any month of listening is not one of ours.
const MAX_FILE: u64 = 32 << 20;

/// A month of the calendar.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Month {
    pub year: i64,
    /// 1 to 12.
    pub month: u32,
}

const NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEK: [&str; 7] = ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"];

/// Days since 1970 of a date, after Howard Hinnant.
fn days_from(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let of_era = y.rem_euclid(400);
    let of_year = (153 * i64::from((month + 9) % 12) + 2) / 5 + i64::from(day) - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// The date of a day since 1970.
fn date(days: i64) -> (Month, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z.rem_euclid(146_097);
    let y = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * y + y / 4 - y / 100);
    let m = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * m + 2) / 5 + 1) as u32;
    let month = if m < 10 { m + 3 } else { m - 9 } as u32;
    (Month { year: y + era * 400 + i64::from(month <= 2), month }, day)
}

impl Month {
    pub fn next(self) -> Month {
        if self.month == 12 { Month { year: self.year + 1, month: 1 } } else { Month { month: self.month + 1, ..self } }
    }

    pub fn previous(self) -> Month {
        if self.month == 1 { Month { year: self.year - 1, month: 12 } } else { Month { month: self.month - 1, ..self } }
    }

    pub fn days(self) -> u32 {
        let next = self.next();
        (days_from(next.year, next.month, 1) - days_from(self.year, self.month, 1)) as u32
    }

    pub fn name(self) -> &'static str {
        NAMES[(self.month as usize - 1) % 12]
    }

    /// "Saturday 14 December".
    pub fn day(self, day: u32) -> String {
        let week = WEEK[days_from(self.year, self.month, day).rem_euclid(7) as usize];
        format!("{week} {day} {}", self.name())
    }

    /// "2026-12", as its file is called.
    pub fn key(self) -> String {
        format!("{:04}-{:02}", self.year, self.month)
    }

    pub fn parse(key: &str) -> Option<Month> {
        let (year, month) = key.split_once('-')?;
        let m = Month { year: year.parse().ok()?, month: month.parse().ok()? };
        ((1..=12).contains(&m.month) && m.key() == key).then_some(m)
    }
}

/// When something was, on the clock of where it was.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Moment {
    pub month: Month,
    /// From 1.
    pub day: u32,
    /// Minutes since midnight.
    pub minute: u32,
}

/// `offset` is how many minutes the clock was ahead of UTC.
pub fn moment(at: u64, offset: i32) -> Moment {
    let local = at as i64 + i64::from(offset) * 60;
    let (month, day) = date(local.div_euclid(86_400));
    Moment { month, day, minute: (local.rem_euclid(86_400) / 60) as u32 }
}

/// The time here and now.
pub fn now() -> Moment {
    moment(unix_now(), os::utc_offset())
}

/// A song as it is written down.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub artist: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    pub album: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_id: Option<String>,
    pub thumb: String,
    pub duration: u32,
    /// The colour of its cover, as hue and strength, where that is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<(f32, f32)>,
}

impl Song {
    fn of(t: &Track) -> Song {
        Song {
            id: t.video_id.clone(),
            title: t.title.clone(),
            artist: t.artist.clone(),
            artist_id: t.artist_id.clone(),
            album: t.album.clone(),
            album_id: t.album_id.clone(),
            thumb: t.thumb.clone(),
            duration: t.duration_s,
            tone: None,
        }
    }

    /// To be played.
    pub fn track(&self) -> Track {
        Track {
            video_id: self.id.clone(),
            title: self.title.clone(),
            artist: self.artist.clone(),
            artist_id: self.artist_id.clone(),
            album: self.album.clone(),
            album_id: self.album_id.clone(),
            thumb: self.thumb.clone(),
            duration_s: self.duration,
            ..Track::default()
        }
    }

    pub fn tone(&self) -> Option<Tone> {
        self.tone.map(|(hue, strength)| Tone { hue, strength })
    }
}

/// A line of the file.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Line {
    Play {
        play: String,
        /// Unix seconds of its begin.
        at: u64,
        offset: i32,
        /// Seconds heard.
        heard: u32,
    },
    Song(Song),
}

/// One play that counted.
#[derive(Clone, PartialEq, Debug)]
pub struct Play {
    /// Of `Heard::songs`.
    pub song: usize,
    pub at: u64,
    pub offset: i32,
    pub heard: u32,
}

/// What a month's file says.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Heard {
    pub songs: Vec<Song>,
    /// The earliest first.
    pub plays: Vec<Play>,
}

/// Reads all lines that can be read: of a torn one nothing is lost but itself.
fn read(file: &str) -> Heard {
    let mut out = Heard::default();
    let mut songs: HashMap<String, usize> = HashMap::new();
    let mut plays: HashMap<(usize, u64), usize> = HashMap::new();
    for line in file.lines() {
        match serde_json::from_str(line) {
            Ok(Line::Song(s)) if !s.id.is_empty() => match songs.get(&s.id) {
                Some(&i) => out.songs[i] = s,
                None => {
                    songs.insert(s.id.clone(), out.songs.len());
                    out.songs.push(s);
                }
            },
            Ok(Line::Play { play, at, offset, heard }) => {
                let Some(&song) = songs.get(&play) else { continue };
                match plays.get(&(song, at)) {
                    // Told again: it went on.
                    Some(&i) => out.plays[i].heard = out.plays[i].heard.max(heard),
                    None => {
                        plays.insert((song, at), out.plays.len());
                        out.plays.push(Play { song, at, offset, heard });
                    }
                }
            }
            _ => {}
        }
    }
    out.plays.sort_by_key(|p| p.at);
    out
}

/// Tells the colour of a song's cover.
pub type Colour = Box<dyn Fn(&str) -> Option<Tone> + Send + Sync>;

pub struct Plays {
    folder: PathBuf,
    on: AtomicBool,
    colour: Colour,
    written: Mutex<Written>,
}

#[derive(Default)]
struct Written {
    /// The month that `songs` are of.
    month: Option<Month>,
    /// Those that its file tells of.
    songs: HashSet<String>,
    /// All was deleted then: what began before is not written any more.
    since: u64,
}

fn append(path: &Path, lines: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = OpenOptions::new().create(true).read(true).append(true).open(path)?;
    // After a line that a crash tore, on a new one.
    let mut last = *b"\n";
    if f.seek(SeekFrom::End(0))? > 0 {
        f.seek(SeekFrom::End(-1))?;
        f.read_exact(&mut last)?;
    }
    let start = if last == *b"\n" { "" } else { "\n" };
    f.write_all(format!("{start}{lines}").as_bytes())?;
    f.sync_data()
}

fn json(line: &Line) -> String {
    serde_json::to_string(line).unwrap_or_default() + "\n"
}

impl Plays {
    pub fn open(folder: PathBuf, on: bool, colour: Colour) -> Plays {
        Plays { folder, on: on.into(), colour, written: Mutex::default() }
    }

    /// Whether plays are written down from now on.
    pub fn set_on(&self, on: bool) {
        self.on.store(on, Relaxed);
    }

    fn file(&self, m: Month) -> PathBuf {
        self.folder.join(m.key() + ".jsonl")
    }

    /// Writes down that a play which began at `at` was heard for so long. Told again, the longer one counts.
    /// It may ask for the cover, so not on a thread that somebody waits for.
    pub fn add(&self, t: &Track, at: u64, offset: i32, heard: f64) {
        if !self.on.load(Relaxed) || t.video_id.is_empty() {
            return;
        }
        let month = moment(at, offset).month;
        let mut song = Song::of(t);
        let new = {
            let mut w = self.written.lock().unwrap();
            if at <= w.since {
                return;
            }
            if w.month != Some(month) {
                w.songs = self.read(month).songs.into_iter().map(|s| s.id).collect();
                w.month = Some(month);
            }
            let new = !w.songs.contains(&song.id);
            let mut lines = if new { json(&Line::Song(song.clone())) } else { String::new() };
            lines += &json(&Line::Play { play: song.id.clone(), at, offset, heard: heard.round() as u32 });
            if let Err(e) = append(&self.file(month), &lines) {
                return log::line(&format!("play not written down: {e}"));
            }
            w.songs.insert(song.id.clone());
            new
        };
        if !new {
            return;
        }
        // The colour may take a while to come, and the play is safe already.
        if let Some(tone) = (self.colour)(&t.thumb) {
            song.tone = Some((tone.hue, tone.strength));
            let w = self.written.lock().unwrap();
            if at > w.since
                && let Err(e) = append(&self.file(month), &json(&Line::Song(song)))
            {
                log::line(&format!("a cover's colour not written down: {e}"));
            }
        }
    }

    /// The months that have a file, the earliest first.
    pub fn months(&self) -> Vec<Month> {
        let all = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let month = |f: fs::DirEntry| Month::parse(f.file_name().to_str()?.strip_suffix(".jsonl")?);
        all.filter_map(month).collect::<BTreeSet<_>>().into_iter().collect()
    }

    pub fn read(&self, m: Month) -> Heard {
        let mut bytes = vec![];
        if let Ok(f) = File::open(self.file(m)) {
            let _ = f.take(MAX_FILE).read_to_end(&mut bytes);
        }
        read(&String::from_utf8_lossy(&bytes))
    }

    /// Deletes all of it, for good. What plays now is not written down any more.
    pub fn forget(&self) -> std::io::Result<()> {
        let mut w = self.written.lock().unwrap();
        *w = Written { since: unix_now(), ..Written::default() };
        match fs::remove_dir_all(&self.folder) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 December 2026, 00:00 UTC.
    const DECEMBER: u64 = 1_796_083_200;

    fn open(d: &tempfile::TempDir) -> Plays {
        Plays::open(d.path().join("plays"), true, Box::new(|_| Some(Tone { hue: 1.0, strength: 0.5 })))
    }

    fn t(id: &str) -> Track {
        Track { video_id: id.into(), title: format!("title {id}"), artist: "A".into(), ..Track::default() }
    }

    const M: fn(i64, u32) -> Month = |year, month| Month { year, month };

    #[test]
    fn dates_are_those_of_the_calendar() {
        assert_eq!(moment(0, 0), Moment { month: M(1970, 1), day: 1, minute: 0 });
        assert_eq!(moment(DECEMBER, 0), Moment { month: M(2026, 12), day: 1, minute: 0 });
        assert_eq!(moment(DECEMBER - 1, 0), Moment { month: M(2026, 11), day: 30, minute: 1439 });
        for days in (0..60_000).step_by(13) {
            let (m, day) = date(days);
            assert_eq!(days_from(m.year, m.month, day), days);
        }
        assert_eq!([M(2024, 2), M(2026, 2), M(2100, 2), M(2026, 12)].map(Month::days), [29, 28, 28, 31]);
        assert_eq!((M(2026, 12).next(), M(2027, 1).previous()), (M(2027, 1), M(2026, 12)));
        assert_eq!(M(2026, 12).day(31), "Thursday 31 December");
        assert_eq!(Month::parse("2026-02"), Some(M(2026, 2)));
        assert_eq!(["2026-13", "2026-2", "x", "2026-00"].map(Month::parse), [None; 4]);
    }

    #[test]
    fn a_play_belongs_to_the_month_on_the_clock_of_its_place() {
        let d = tempfile::tempdir().unwrap();
        let p = open(&d);
        // 17:30 UTC on 30 November is 00:30 on 1 December in Jakarta, and still November in New York.
        p.add(&t("a"), DECEMBER - 23_400, 420, 100.0);
        p.add(&t("a"), DECEMBER - 23_400, -300, 100.0);
        assert_eq!(p.months(), [M(2026, 11), M(2026, 12)]);
        assert_eq!(moment(DECEMBER - 23_400, 420).minute, 30);
    }

    #[test]
    fn a_play_told_again_goes_on_and_a_song_is_written_once() {
        let d = tempfile::tempdir().unwrap();
        let p = open(&d);
        for heard in [30.0, 215.4, 200.0] {
            p.add(&t("a"), DECEMBER + 5, 0, heard);
        }
        p.add(&t("a"), DECEMBER + 900, 0, 30.0);
        // Another start of the app.
        let p = open(&d);
        p.add(&t("a"), DECEMBER + 1800, 0, 30.0);
        let h = p.read(M(2026, 12));
        assert_eq!(h.plays.iter().map(|p| p.heard).collect::<Vec<_>>(), [215, 30, 30]);
        assert_eq!((h.songs.len(), h.songs[0].tone), (1, Some((1.0, 0.5))));
        let file = fs::read_to_string(p.file(M(2026, 12))).unwrap();
        assert_eq!(file.lines().filter(|l| l.contains("title a")).count(), 2, "without its colour, then with it");
        assert!(file.lines().filter(|l| l.contains("play")).all(|l| l.len() < 80), "plays are short");
    }

    #[test]
    fn a_torn_line_costs_only_itself() {
        let d = tempfile::tempdir().unwrap();
        let p = open(&d);
        p.add(&t("a"), DECEMBER + 5, 0, 30.0);
        let mut f = OpenOptions::new().append(true).open(p.file(M(2026, 12))).unwrap();
        f.write_all(br#"{"play":"a","at":17"#).unwrap();
        drop(f);
        p.add(&t("a"), DECEMBER + 99, 0, 44.0);
        assert_eq!(p.read(M(2026, 12)).plays.iter().map(|p| p.heard).collect::<Vec<_>>(), [30, 44]);
    }

    #[test]
    fn switched_off_or_deleted_nothing_is_written() {
        let d = tempfile::tempdir().unwrap();
        let p = open(&d);
        p.set_on(false);
        p.add(&t("a"), DECEMBER, 0, 30.0);
        assert!(p.months().is_empty());
        p.set_on(true);
        let began = unix_now();
        p.add(&t("a"), began, 0, 30.0);
        assert_eq!(p.months().len(), 1);
        p.forget().unwrap();
        p.add(&t("a"), began, 0, 200.0);
        assert!(p.months().is_empty(), "what played while it was deleted");
        p.add(&t("a"), unix_now() + 1, 0, 30.0);
        assert_eq!(p.months().len(), 1);
        p.forget().unwrap();
        p.forget().unwrap();
    }
}
