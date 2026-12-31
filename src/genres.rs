//! Which genre an artist is, for the recap of a month. YouTube Music does not say, so Apple's search is asked, once
//! for each artist and only for those that a recap needs. It is asked for a song of theirs, and only the answer
//! that is the same song by the same artist counts: many artists share a name. Without one there is no genre.

use std::{collections::BTreeMap, path::PathBuf, sync::Mutex, time::Duration};

use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    innertube::unix_now,
    log, matching,
    model::Track,
    net::Http,
    plays::Song,
    recap::{Recap, artist_key},
    romaji::is_japanese,
    store::{read_json, write_json},
};

/// Apple allows about twenty questions a minute, so a recap that somebody waits for asks this many at once.
pub const AT_ONCE: usize = 15;
/// Between two of them.
const PACE: Duration = Duration::from_millis(250);
/// An artist without an answer is asked for again after this.
const AGAIN_S: u64 = 60 * 24 * 60 * 60;
/// Songs that are tried for one artist.
const TRIED: usize = 2;
const MAX_ANSWER: u64 = 1 << 20;
/// Names that say nothing.
const NONE: [&str; 3] = ["Music", "Worldwide", "Karaoke"];

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    /// Empty where nobody knows.
    genre: String,
    asked: u64,
}

pub struct Genres {
    file: PathBuf,
    origin: String,
    known: Mutex<BTreeMap<String, Known>>,
}

#[derive(Deserialize)]
struct Answer {
    results: Vec<Found>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Found {
    artist_name: String,
    track_name: String,
    primary_genre_name: String,
    track_time_millis: u32,
}

/// The genre of the answer that is this song.
fn pick(song: &Song, a: Answer) -> Option<String> {
    let want =
        Track { title: song.title.clone(), artist: song.artist.clone(), duration_s: song.duration, ..Track::default() };
    let fits = |f: &Found| {
        let got = Track {
            title: f.track_name.clone(),
            artist: f.artist_name.clone(),
            duration_s: f.track_time_millis / 1000,
            ..Track::default()
        };
        matching::same(&want, &got) && !f.primary_genre_name.is_empty()
    };
    let named = |f: &Found| !NONE.contains(&&*f.primary_genre_name);
    a.results.into_iter().find(|f| fits(f) && named(f)).map(|f| f.primary_genre_name)
}

fn encoded(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

impl Genres {
    pub fn open(file: PathBuf) -> Genres {
        Genres::at(file, "https://itunes.apple.com")
    }

    fn at(file: PathBuf, origin: &str) -> Genres {
        Genres { known: Mutex::new(read_json(&file)), file, origin: origin.into() }
    }

    pub fn of(&self, artist: &str) -> Option<String> {
        self.known.lock().unwrap().get(artist).map(|k| k.genre.clone()).filter(|g| !g.is_empty())
    }

    fn ask(&self, http: &Http, song: &Song) -> Result<Option<String>> {
        // Names in Japanese letters are in Japan's store only.
        let japanese = is_japanese([&*song.title, &*song.artist].into_iter());
        let country = if japanese { "JP" } else { "US" };
        let words = encoded(&format!("{} {}", song.artist, song.title));
        let url = format!(
            "{}/search?term={words}&media=music&entity=song&limit=10&country={country}&lang=en_us",
            self.origin
        );
        let (code, body) = http.get(&url, &[], MAX_ANSWER)?;
        if code != 200 {
            return Err(Error::Http(code));
        }
        let answer = serde_json::from_slice(&body).map_err(|_| Error::Parse("genres"))?;
        Ok(pick(song, answer))
    }

    /// Asks for the artists of a month that were heard the longest and are not known, `most` at a time.
    /// `true` when something new is known.
    pub fn learn(&self, http: &Http, r: &Recap, most: usize) -> bool {
        let old = |k: &Known| k.genre.is_empty() && unix_now().saturating_sub(k.asked) > AGAIN_S;
        let wanted: Vec<_> = {
            let known = self.known.lock().unwrap();
            let unknown = |key: &String| known.get(key).is_none_or(old);
            let artists = r.artists.iter().map(|t| (artist_key(&r.songs[t.cover]), t));
            artists.filter(|(key, _)| unknown(key)).take(most).collect()
        };
        let mut new = false;
        for (key, t) in wanted {
            // The songs that were heard the longest are the likeliest to be known.
            let mut songs: Vec<(u32, usize)> = t.own.iter().map(|&s| (r.heard(s), s)).collect();
            songs.sort_by(|a, b| b.cmp(a));
            let mut genre = None;
            for (_, s) in songs.into_iter().take(TRIED) {
                match self.ask(http, &r.songs[s]) {
                    Ok(g) => genre = g,
                    Err(e) => {
                        // Without a network, or asked too often: another time.
                        log::line(&format!("no genres: {e}"));
                        self.keep(new);
                        return new;
                    }
                }
                std::thread::sleep(PACE);
                if genre.is_some() {
                    break;
                }
            }
            new |= genre.is_some();
            let known = Known { genre: genre.unwrap_or_default(), asked: unix_now() };
            self.known.lock().unwrap().insert(key, known);
        }
        self.keep(true);
        new
    }

    fn keep(&self, changed: bool) {
        if changed && let Err(e) = write_json(&self.file, &*self.known.lock().unwrap()) {
            log::line(&format!("genres not kept: {e}"));
        }
    }

    /// Deletes what is known, since it tells who was heard.
    pub fn forget(&self) {
        let mut known = self.known.lock().unwrap();
        known.clear();
        let _ = std::fs::remove_file(&self.file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        plays::{Heard, Month, Play},
        recap::Earlier,
        testserver::{Resp, TestServer},
    };

    fn song(title: &str, artist: &str) -> Song {
        Song { id: title.into(), title: title.into(), artist: artist.into(), duration: 200, ..Song::default() }
    }

    fn answer(all: &[(&str, &str, &str)]) -> serde_json::Value {
        let one = |(artist, title, genre): &(&str, &str, &str)| serde_json::json!({"artistName": artist, "trackName": title, "primaryGenreName": genre, "trackTimeMillis": 201_000});
        serde_json::json!({"resultCount": all.len(), "results": all.iter().map(one).collect::<Vec<_>>()})
    }

    #[test]
    fn only_the_same_song_by_the_same_artist_counts() {
        let pick =
            |all: &[(&str, &str, &str)]| pick(&song("Diri", "Tulus"), serde_json::from_value(answer(all)).unwrap());
        // Two artists have this name, and one of them plays metal.
        assert_eq!(pick(&[("Tulus", "Evil 1999", "Metal"), ("Tulus", "Diri", "Indo Pop")]), Some("Indo Pop".into()));
        assert_eq!(pick(&[("Karaoke Freaks", "Diri", "Karaoke"), ("Tulus", "Diri (Live)", "Rock")]), None);
        assert_eq!(pick(&[("Tulus", "Diri", "Music")]), None);
        assert_eq!(pick(&[]), None);
    }

    #[test]
    fn each_artist_is_asked_for_once_and_forgotten_when_wanted() {
        let s = TestServer::start(|r| {
            Resp::json(&if r.path.contains("Tulus") {
                answer(&[("Tulus", "Diri", "Indo Pop")])
            } else {
                answer(&[("Somebody else", "Lagu", "Rock")])
            })
        });
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("genres.json");
        let genres = Genres::at(file.clone(), &s.base);
        let http = Http::new(None).unwrap();
        let play = |song, at| Play { song, at, offset: 0, heard: 200 };
        let h = Heard {
            songs: vec![song("Diri", "Tulus"), song("Lagu", "Little known")],
            plays: vec![play(0, 1), play(1, 2)],
        };
        let month = Month { year: 1970, month: 1 };
        let r = Recap::of(month, h, &Earlier::default(), None, |k| genres.of(k)).unwrap();
        assert!(genres.learn(&http, &r, AT_ONCE));
        assert!(!genres.learn(&http, &r, AT_ONCE));
        assert_eq!(s.count("/search"), 2, "once for each");
        assert_eq!((genres.of("tulus"), genres.of("little known")), (Some("Indo Pop".into()), None));
        assert_eq!(Genres::at(file.clone(), &s.base).of("tulus"), Some("Indo Pop".into()));
        genres.forget();
        assert!(genres.of("tulus").is_none() && !file.exists());
    }
}
