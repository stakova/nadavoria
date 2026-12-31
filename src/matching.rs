//! Which song on YouTube Music is the one that Spotify means. The version, an artist and the length
//! have to agree: a song that is missing is better than a wrong one.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    path::PathBuf,
    sync::Mutex,
};

use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    log,
    model::{SPOTIFY_TRACK, Track},
    store::{read_json, write_json},
};

/// Seconds between the same song on both. Fades and gaps differ.
const NEAR: u32 = 15;
/// For titles that are only alike.
const CLOSE: u32 = 5;
/// For titles that cannot be compared, since they are in other scripts.
const SAME: u32 = 2;

/// Words that say it is another recording, and one for those that mean the same.
const VERSIONS: [(&str, &str); 29] = [
    ("live", "live"),
    ("concert", "live"),
    ("remix", "remix"),
    ("mix", "remix"),
    ("rmx", "remix"),
    ("bootleg", "remix"),
    ("acoustic", "acoustic"),
    ("unplugged", "acoustic"),
    ("instrumental", "instrumental"),
    ("karaoke", "karaoke"),
    ("tribute", "karaoke"),
    ("originally", "karaoke"),
    ("cover", "cover"),
    ("demo", "demo"),
    ("outtake", "demo"),
    ("rehearsal", "demo"),
    ("sped", "fast"),
    ("nightcore", "fast"),
    ("slowed", "slow"),
    ("reverb", "slow"),
    ("piano", "piano"),
    ("orchestral", "orchestral"),
    ("rerecorded", "again"),
    ("extended", "extended"),
    ("acapella", "voice"),
    ("cappella", "voice"),
    ("reprise", "reprise"),
    ("lullaby", "lullaby"),
    ("8d", "8d"),
];
/// Words in brackets that say nothing about the recording.
const NOISE: [&str; 26] = [
    "official",
    "audio",
    "video",
    "music",
    "lyrics",
    "lyric",
    "visualizer",
    "visualiser",
    "mono",
    "stereo",
    "deluxe",
    "edition",
    "remaster",
    "remastered",
    "version",
    "original",
    "single",
    "album",
    "radio",
    "edit",
    "explicit",
    "clean",
    "hd",
    "hq",
    "bonus",
    "track",
];

fn mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}')
}

/// The words of a text: small letters without accents. Scripts that write no spaces stay in one piece.
fn words(s: &str) -> Vec<String> {
    use unicode_normalization::UnicodeNormalization;
    let plain: String = s.nfkd().filter(|c| !mark(*c) && !matches!(c, '\'' | '’' | '‘' | '`')).collect();
    let plain = plain.to_lowercase().replace("re-recorded", "rerecorded").replace("a cappella", "acappella");
    plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(Into::into).collect()
}

/// What a title says.
#[derive(Debug, PartialEq)]
struct Title {
    base: Vec<String>,
    /// What else is in brackets and may belong to the name: "Get It On".
    more: Vec<String>,
    versions: BTreeSet<String>,
}

fn title(s: &str) -> Title {
    let (mut base, mut extras, mut depth, mut extra) = (String::new(), vec![], 0, String::new());
    for c in s.chars() {
        match c {
            '(' | '[' | '（' | '【' => depth += 1,
            ')' | ']' | '）' | '】' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    extras.push(std::mem::take(&mut extra));
                }
            }
            _ if depth > 0 => extra.push(c),
            _ => base.push(c),
        }
    }
    extras.push(extra);
    if let Some((name, tail)) = base.split_once(" - ") {
        extras.extend(tail.split(" - ").map(Into::into));
        base = name.into();
    }
    // Without brackets, too: "Song feat. Somebody".
    let mut main = words(&base);
    if let Some(i) = main.iter().skip(1).position(|w| matches!(&**w, "feat" | "ft" | "featuring")) {
        main.truncate(i + 1);
    }
    let mut t = Title { base: main, more: vec![], versions: BTreeSet::new() };
    for e in extras {
        let w = words(&e);
        let Some(first) = w.first() else { continue };
        if matches!(&**first, "feat" | "ft" | "featuring" | "with" | "from" | "prod") {
            continue;
        }
        let known: Vec<&str> = VERSIONS.iter().filter(|(k, _)| w.iter().any(|x| x == k)).map(|(_, v)| *v).collect();
        let named = |x: &&String| !NOISE.contains(&&***x) && x.parse::<u32>().is_err();
        if !known.is_empty() {
            t.versions.extend(known.into_iter().map(String::from));
        } else if w.iter().any(|x| x == "version" || x == "edit") && w.iter().any(|x| named(&x)) {
            // "Taylor's Version", "Night Version".
            t.versions.insert(w.iter().filter(named).cloned().collect::<Vec<_>>().join(" "));
        } else if !w.iter().any(|x| NOISE.contains(&&**x)) {
            t.more.extend(w);
        }
    }
    t
}

/// The names in a credit, and the credit as a whole.
fn names(credit: &str) -> HashSet<String> {
    let name = |s: &str| {
        let w = words(s);
        let kept: String = w.iter().filter(|w| !matches!(&***w, "the" | "and")).map(|w| &**w).collect();
        if kept.is_empty() { w.concat() } else { kept }
    };
    let split = credit.to_lowercase().replace(" feat. ", ",").replace(" ft. ", ",").replace(" featuring ", ",");
    let mut all: HashSet<String> = split.split([',', '&', ';', '、']).map(name).collect();
    all.insert(name(credit));
    all.remove("");
    all
}

/// Of a script that writes without spaces, or in letters that are not Latin.
fn foreign(s: &str) -> bool {
    s.chars().any(|c| c.is_alphabetic() && c > '\u{24f}' && !('\u{1e00}'..='\u{1eff}').contains(&c))
}

/// How well a song fits, more is better; `None` for another one.
fn judge(want: &Track, got: &Track) -> Option<u32> {
    let (a, b) = (title(&want.title), title(&got.title));
    if a.versions != b.versions || names(&want.artist).is_disjoint(&names(&got.artist)) {
        return None;
    }
    let gap = (want.duration_s > 0 && got.duration_s > 0).then(|| want.duration_s.abs_diff(got.duration_s));
    let whole = |t: &Title| [&t.base[..], &t.more].concat().concat();
    let same = a.base.concat() == b.base.concat() || whole(&a) == whole(&b);
    let (x, y): (HashSet<_>, HashSet<_>) = (a.base.iter().collect(), b.base.iter().collect());
    let alike = 10 * x.intersection(&y).count() >= 4 * (x.len() + y.len());
    match gap {
        Some(g) if same && g <= NEAR => Some(1000 - g),
        // Lengths are not known everywhere.
        None if same => Some(900),
        Some(g) if alike && g <= CLOSE => Some(500 - g),
        Some(g) if foreign(&want.title) != foreign(&got.title) && g <= SAME => Some(100 - g),
        _ => None,
    }
}

/// Whether both are the same recording by the same artist.
pub fn same(a: &Track, b: &Track) -> bool {
    judge(a, b).is_some()
}

/// A video's title without the artist, whom many have in it: `X - Song (Official Video)`, or the other way round.
pub fn bare(video: &Track) -> String {
    let who = names(&video.artist);
    let is_artist = |part: &str| !names(part.split(['(', '[', '|']).next().unwrap_or_default()).is_disjoint(&who);
    let parts: Vec<&str> = video.title.split(" - ").filter(|p| !is_artist(p)).collect();
    if parts.is_empty() { video.title.clone() } else { parts.join(" - ") }
}

/// The song that a music video is of. The video may be longer: a scene before it, or words after it.
pub fn song_of(video: &Track, all: &[Track]) -> Option<Track> {
    // The length is what differs, so nothing but the same name will do.
    let same = Track { duration_s: 0, title: bare(video), ..video.clone() };
    let fits = |t: &&Track| {
        t.duration_s >= 60
            && t.video_id != video.video_id
            && judge(&same, t).is_some()
            && (video.duration_s == 0 || (t.duration_s - NEAR..t.duration_s * 3).contains(&video.duration_s))
    };
    all.iter().find(fits).cloned()
}

/// The song that fits best, the first of those that fit as well.
fn best<'a>(want: &Track, all: &'a [Track], refused: &[String]) -> Option<(u32, &'a Track)> {
    let fits = all.iter().filter(|t| !refused.contains(&t.video_id)).filter_map(|t| Some((judge(want, t)?, t)));
    fits.fold(None, |best, f| if best.is_none_or(|b: (u32, _)| f.0 > b.0) { Some(f) } else { best })
}

/// Good enough to ask no further: the same name, at most five seconds apart.
const SURE: u32 = 1000 - CLOSE;

/// Looks for a song. YouTube Music leaves the original out of some answers, so it is asked up to three times.
fn look(want: &Track, refused: &[String], search: &mut dyn FnMut(&str) -> Result<Vec<Track>>) -> Result<Option<Track>> {
    let name = want.title.split(" - ").next().unwrap_or_default();
    let who = want.artist.split(", ").next().unwrap_or_default();
    let mut all = vec![];
    for q in [format!("{name} {who}"), format!("{who} {name}"), format!("{name} {who}")] {
        match search(q.trim()) {
            Ok(t) => all.extend(t),
            Err(e) => {
                log::line(&format!("search for a song from Spotify: {e:?}"));
                // Asking on would keep YouTube refusing for longer.
                return match best(want, &all, refused) {
                    Some((_, t)) => Ok(Some(t.clone())),
                    None if e.retryable() => Err(e),
                    None => Err(Error::Refused("YouTube Music refuses to search right now. Try again later.".into())),
                };
            }
        }
        if best(want, &all, refused).is_some_and(|(s, _)| s >= SURE) {
            break;
        }
    }
    Ok(best(want, &all, refused).map(|(_, t)| t.clone()))
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Match {
    video_id: String,
    duration_s: u32,
    /// Those that somebody said are the wrong song.
    refused: Vec<String>,
}

type Search = Box<dyn Fn(&str) -> Result<Vec<Track>> + Send + Sync>;

/// Finds songs, and remembers which it found.
pub struct Matcher {
    known: Mutex<BTreeMap<String, Match>>,
    file: PathBuf,
    search: Search,
}

impl Matcher {
    pub fn open(file: PathBuf, search: Search) -> Matcher {
        Matcher { known: Mutex::new(read_json(&file)), file, search }
    }

    /// The song as it can be played, when that is known without asking.
    pub fn known(&self, t: &Track) -> Option<Track> {
        if !t.unmatched() {
            return Some(t.clone());
        }
        let known = self.known.lock().unwrap();
        let m = known.get(&t.spotify).filter(|m| !m.video_id.is_empty())?;
        let duration_s = if m.duration_s > 0 { m.duration_s } else { t.duration_s };
        Some(Track { video_id: m.video_id.clone(), duration_s, ..t.clone() })
    }

    /// The video of a song of Spotify's, by its address there.
    pub fn known_id(&self, uri: &str) -> Option<String> {
        if !uri.starts_with(SPOTIFY_TRACK) {
            return None;
        }
        self.known.lock().unwrap().get(uri).map(|m| m.video_id.clone()).filter(|id| !id.is_empty())
    }

    /// The song as it can be played: with the words and the picture that Spotify gives it.
    pub fn find(&self, t: &Track) -> Result<Track> {
        if let Some(t) = self.known(t) {
            return Ok(t);
        }
        let refused = self.known.lock().unwrap().get(&t.spotify).map(|m| m.refused.clone()).unwrap_or_default();
        let found = look(t, &refused, &mut |q| (self.search)(q))?;
        let Some(f) = found else {
            return Err(Error::Unplayable("YouTube Music does not have this song".into()));
        };
        let m = Match { video_id: f.video_id, duration_s: f.duration_s, refused };
        self.keep(&t.spotify, m);
        self.known(t).ok_or(Error::Parse("a match that was not kept"))
    }

    /// Finds another song in place of the one that was found; that one stays when there is none.
    pub fn another(&self, t: &Track) -> Result<Track> {
        let was = self.known.lock().unwrap().get(&t.spotify).cloned().unwrap_or_default();
        let mut m = was.clone();
        if !m.video_id.is_empty() {
            m.refused.push(std::mem::take(&mut m.video_id));
        }
        self.known.lock().unwrap().insert(t.spotify.clone(), m);
        let again = Track { video_id: t.spotify.clone(), ..t.clone() };
        self.find(&again).inspect_err(|_| self.keep(&t.spotify, was))
    }

    fn keep(&self, id: &str, m: Match) {
        let mut known = self.known.lock().unwrap();
        known.insert(id.into(), m);
        if let Err(e) = write_json(&self.file, &*known) {
            log::line(&format!("the songs that were found are not kept: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    };

    fn t(title: &str, artist: &str, duration_s: u32) -> Track {
        Track { video_id: title.into(), title: title.into(), artist: artist.into(), duration_s, ..Track::default() }
    }

    #[test]
    fn other_recordings_are_refused() {
        for (want, got) in [
            (t("Love Story", "Taylor Swift", 235), t("Love Story (Taylor's Version)", "Taylor Swift", 236)),
            (t("Bohemian Rhapsody", "Queen", 355), t("Bohemian Rhapsody", "Queen Tribute Band", 355)),
            (t("Blinding Lights", "The Weeknd", 200), t("Blinding Lights (Remix)", "The Weeknd & ROSALÍA", 200)),
            (t("Hello", "Adele", 295), t("Hello (Live at the Royal Albert Hall)", "Adele", 295)),
            (t("Hello", "Adele", 295), t("Hello (Karaoke Version)", "Adele", 295)),
            (t("Hello", "Adele", 295), t("Hello Goodbye", "Adele", 295)),
            (t("Snooze", "SZA", 202), t("Snooze (Acoustic)", "SZA, Justin Bieber", 202)),
            (t("Espresso", "Sabrina Carpenter", 175), t("Espresso (Sped Up)", "Sabrina Carpenter", 175)),
            (t("Espresso", "Sabrina Carpenter", 175), t("Espresso (Instrumental)", "Sabrina Carpenter", 175)),
            (
                t("Hungry Like the Wolf", "Duran Duran", 221),
                t("Hungry Like the Wolf (Night Version)", "Duran Duran", 221),
            ),
            (
                t("Total Eclipse", "Bonnie Tyler", 267),
                t("Total Eclipse (Re-Recorded / Remastered)", "Bonnie Tyler", 267),
            ),
            (t("Somebody To Love", "Queen", 296), t("I Was Born To Love You", "Queen", 296)),
            (t("Smoke on the Water", "Deep Purple", 342), t("Smoke on the Water", "Deep Purple", 581)),
        ] {
            assert_eq!(judge(&want, &got), None, "{} is not {}", got.title, want.title);
        }
    }

    #[test]
    fn the_same_recording_is_taken_under_another_name() {
        for (want, got) in [
            (t("Come Together - Remastered 2009", "The Beatles", 259), t("Come Together", "The Beatles", 260)),
            (
                t("Peaches (feat. Daniel Caesar)", "Justin Bieber, Daniel Caesar", 198),
                t("Peaches", "Justin Bieber", 198),
            ),
            (t("夜に駆ける", "YOASOBI", 261), t("Racing into the Night", "YOASOBI", 261)),
            (t("Highway to Hell", "AC/DC", 208), t("Highway To Hell", "ACDC", 209)),
            (t("Could You Be Loved", "Bob Marley & The Wailers", 237), t("Could You Be Loved", "Bob Marley", 237)),
            (t("Déjà Vu", "Beyoncé", 240), t("Deja Vu (Official Audio)", "Beyonce", 241)),
            (
                t("Holding Out - From \"Footloose\" Soundtrack", "Bonnie Tyler", 348),
                t("Holding Out", "Bonnie Tyler", 348),
            ),
            (t("Dance (After Dark)", "X", 200), t("Dance After Dark", "X", 200)),
            (t("Wild (Live)", "X", 200), t("Wild - Live at Home", "X", 201)),
            (t("Lilin Kecil", "Monica", 0), t("Lilin Kecil", "Monica", 201)),
        ] {
            assert!(judge(&want, &got).is_some(), "{} is {}", got.title, want.title);
        }
        let want = t("Dance (After Dark)", "X", 200);
        assert_eq!(judge(&want, &t("Dance", "Y", 200)), None);
        let all = [t("a", "X", 210), t("a", "X", 200), t("A", "X", 200)];
        assert_eq!(best(&t("a", "X", 201), &all, &[]).unwrap().1, &all[1], "the nearest, and of those the first");
    }

    #[test]
    fn a_longer_video_has_its_song() {
        let video = t("Menari-nari", "Raim Laode", 389);
        let song = t("Menari-Nari", "Raim Laode", 272);
        let live = t("Menari-nari (Live)", "Raim Laode", 300);
        let cover = t("Menari-nari", "Somebody", 272);
        assert_eq!(song_of(&video, &[live.clone(), cover, song.clone()]), Some(song.clone()));
        assert_eq!(song_of(&video, &[live]), None);
        let video = |long| Track { duration_s: long, video_id: "v".into(), ..t("Menari-nari", "Raim laode", 0) };
        assert_eq!(song_of(&video(0), std::slice::from_ref(&song)), Some(song.clone()));
        assert_eq!(song_of(&video(260), std::slice::from_ref(&song)), Some(song.clone()));
        let mangu = t("MANGU", "Fourtwnty Featuring Charita Utami", 263);
        assert!(song_of(&t("MANGU ", "Fourtwnty", 270), &[mangu]).is_some());
        assert_eq!(song_of(&video(200), std::slice::from_ref(&song)), None);
        assert_eq!(song_of(&video(3600), std::slice::from_ref(&song)), None, "a concert, or the song over and over");
        for title in ["Raim Laode - Menari-nari (Official Music Video)", "Menari-nari - Raim Laode [Official Video]"] {
            let video = Track { title: title.into(), ..video(389) };
            assert!(!bare(&video).contains("Raim"), "{title}");
            assert_eq!(song_of(&video, std::slice::from_ref(&song)), Some(song.clone()), "{title}");
        }
        assert_eq!(bare(&t("Raim Laode", "Raim Laode", 1)), "Raim Laode");
    }

    #[test]
    fn asks_again_when_the_original_was_left_out() {
        let want = t("Like a Prayer", "Madonna", 341);
        let mut asked = vec![];
        let found = look(&want, &[], &mut |q| {
            asked.push(q.to_string());
            Ok(if asked.len() == 2 {
                vec![t("Like a Prayer", "Madonna", 341)]
            } else {
                vec![t("Angel", "Madonna", 237)]
            })
        });
        assert_eq!(found.unwrap().unwrap().duration_s, 341);
        assert_eq!(asked, ["Like a Prayer Madonna", "Madonna Like a Prayer"]);
        assert!(look(&want, &[], &mut |_| Ok(vec![])).unwrap().is_none());
        assert!(
            matches!(look(&want, &[], &mut |_| Err(Error::Http(503))), Err(Error::Http(503))),
            "not the same as none"
        );
    }

    #[test]
    fn remembers_what_was_found_and_what_was_wrong() {
        let d = tempfile::tempdir().unwrap();
        let asked = Arc::new(AtomicUsize::new(0));
        let open = || {
            let asked = asked.clone();
            let search = move |_: &str| {
                asked.fetch_add(1, Relaxed);
                let one = |id: &str, s| Track { video_id: id.into(), ..t("Song", "X", s) };
                Ok(vec![one("first", 200), one("second", 203)])
            };
            Matcher::open(d.path().join("matches.json"), Box::new(search))
        };
        let uri = "spotify:track:1".to_string();
        let song =
            Track { video_id: uri.clone(), spotify: uri, thumb: "theirs".into(), ..t("Song - Remaster", "X", 200) };
        let m = open();
        assert!(m.known(&song).is_none());
        let found = m.find(&song).unwrap();
        assert_eq!((&*found.video_id, &*found.title, &*found.thumb), ("first", "Song - Remaster", "theirs"));
        assert_eq!(open().find(&song).unwrap().video_id, "first", "after a restart, too");
        assert_eq!(asked.load(Relaxed), 1);
        assert_eq!(m.another(&found).unwrap().video_id, "second");
        assert!(m.another(&found).is_err());
        assert_eq!(open().find(&song).unwrap().video_id, "second", "none is worse than the last");
        let theirs = t("Any", "Y", 1);
        assert_eq!(m.find(&theirs).unwrap(), theirs, "one of YouTube's is what it is");
    }

    #[test]
    fn a_refused_search_is_not_repeated_and_not_taken_for_a_missing_song() {
        let d = tempfile::tempdir().unwrap();
        let asked = Arc::new(AtomicUsize::new(0));
        let n = asked.clone();
        // The first answer lacks the song, the second is refused.
        let search = move |_: &str| if n.fetch_add(1, Relaxed) == 0 { Ok(vec![]) } else { Err(Error::Http(403)) };
        let m = Matcher::open(d.path().join("m.json"), Box::new(search));
        let e = m.find(&Track { spotify: "spotify:track:1".into(), ..t("spotify:track:1", "Adele", 295) }).unwrap_err();
        assert!(e.retryable(), "{e:?}");
        assert_eq!(asked.load(Relaxed), 2);
    }
}
